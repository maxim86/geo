//! `geo ui`: a small web server on 127.0.0.1 that serves a map page and a JSON API.
//!
//! The server only accepts requests whose Host is this machine's loopback address (against DNS rebinding) and
//! state-changing requests only with a custom header (so other websites cannot trigger them cross-origin).

use std::io::Read;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::{Device, all_devices, geocode};

const INDEX: &str = include_str!("ui.html");
// The map library ships inside the binary, so the page loads nothing from CDNs.
const MAPLIBRE_JS: &[u8] = include_bytes!("../vendor/maplibre-gl/maplibre-gl.js");
const MAPLIBRE_CSS: &[u8] = include_bytes!("../vendor/maplibre-gl/maplibre-gl.css");
const CSRF_HEADER: &str = "X-Geo";

struct State {
    port: u16,
    /// Devices from the last refresh, so moving does not have to rediscover them.
    devices: Mutex<Vec<Device>>,
}

#[derive(Deserialize)]
struct SetBody {
    lat: f64,
    lng: f64,
    ids: Vec<String>,
}

#[derive(Deserialize)]
struct ClearBody {
    ids: Vec<String>,
}

#[derive(Serialize)]
struct DeviceResult {
    id: String,
    ok: bool,
    error: Option<String>,
}

pub fn serve(port: u16, open_browser: bool) -> Result<()> {
    let server = Server::http(("127.0.0.1", port)).map_err(|e| anyhow!("could not listen on port {port}: {e}"))?;
    let url = format!("http://127.0.0.1:{port}");
    println!("geo UI on {url} (Ctrl-C to stop)");
    if open_browser {
        let _ = Command::new("open").arg(&url).status();
    }

    let state = Arc::new(State {
        port,
        devices: Mutex::new(Vec::new()),
    });
    for request in server.incoming_requests() {
        let state = Arc::clone(&state);
        // Device commands take a second or more; keep the page responsive meanwhile.
        thread::spawn(move || handle(&state, request));
    }
    Ok(())
}

fn handle(state: &State, mut request: Request) {
    let response = route(state, &mut request)
        .unwrap_or_else(|error| json(400, &serde_json::json!({ "error": format!("{error:#}") })));
    let _ = request.respond(response);
}

type HttpResponse = Response<std::io::Cursor<Vec<u8>>>;

fn route(state: &State, request: &mut Request) -> Result<HttpResponse> {
    if !host_allowed(request, state.port) {
        return Ok(text(403, "forbidden"));
    }
    let url = request.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let method = request.method().clone();

    if method != Method::Get && header(request, CSRF_HEADER).is_none() {
        return Ok(text(403, "missing header"));
    }

    match (method, path) {
        (Method::Get, "/") => {
            Ok(Response::from_data(INDEX.as_bytes().to_vec()).with_header(content_type("text/html; charset=utf-8")))
        }
        (Method::Get, "/vendor/maplibre-gl.js") => {
            Ok(Response::from_data(MAPLIBRE_JS.to_vec()).with_header(content_type("text/javascript")))
        }
        (Method::Get, "/vendor/maplibre-gl.css") => {
            Ok(Response::from_data(MAPLIBRE_CSS.to_vec()).with_header(content_type("text/css")))
        }
        (Method::Get, "/api/devices") => {
            let devices = all_devices();
            *state.devices.lock().unwrap() = devices.clone();
            Ok(json(200, &devices))
        }
        (Method::Get, "/api/search") => {
            let q = query_param(query, "q").unwrap_or_default();
            if q.trim().is_empty() {
                return Ok(json(200, &Vec::<geocode::Place>::new()));
            }
            Ok(json(200, &geocode::search(&q, 6)?))
        }
        (Method::Post, "/api/set") => {
            let body: SetBody = read_json(request)?;
            if !(-90.0..=90.0).contains(&body.lat) || !(-180.0..=180.0).contains(&body.lng) {
                return Err(anyhow!("coordinates out of range"));
            }
            Ok(json(200, &run(state, &body.ids, |d| d.set(body.lat, body.lng))))
        }
        (Method::Post, "/api/clear") => {
            let body: ClearBody = read_json(request)?;
            Ok(json(200, &run(state, &body.ids, Device::clear)))
        }
        _ => Ok(text(404, "not found")),
    }
}

/// Run `action` on the devices with the given ids, in parallel.
fn run(state: &State, ids: &[String], action: impl Fn(&Device) -> Result<()> + Sync) -> Vec<DeviceResult> {
    let known = state.devices.lock().unwrap().clone();
    thread::scope(|scope| {
        let handles: Vec<_> = ids
            .iter()
            .map(|id| {
                let device = known.iter().find(|d| &d.id == id);
                let action = &action;
                scope.spawn(move || match device {
                    Some(device) => action(device).map_err(|e| format!("{e:#}")),
                    None => Err("device not found, refresh the list".to_string()),
                })
            })
            .collect();
        ids.iter()
            .zip(handles)
            .map(|(id, handle)| {
                let result = handle.join().unwrap_or_else(|_| Err("crashed".to_string()));
                DeviceResult {
                    id: id.clone(),
                    ok: result.is_ok(),
                    error: result.err(),
                }
            })
            .collect()
    })
}

fn host_allowed(request: &Request, port: u16) -> bool {
    let allowed = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    header(request, "Host").is_some_and(|host| allowed.contains(&host))
}

fn header(request: &Request, name: &'static str) -> Option<String> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str().to_string())
}

fn read_json<T: for<'de> Deserialize<'de>>(request: &mut Request) -> Result<T> {
    let mut body = String::new();
    request
        .as_reader()
        .take(64 * 1024)
        .read_to_string(&mut body)
        .context("could not read request")?;
    serde_json::from_str(&body).context("invalid request body")
}

fn query_param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| percent_decode(value))
    })
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match u8::from_str_radix(input.get(i + 1..i + 3).unwrap_or(""), 16) {
                Ok(byte) => {
                    out.push(byte);
                    i += 2;
                }
                Err(_) => out.push(b'%'),
            },
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn content_type(value: &str) -> Header {
    Header::from_bytes("Content-Type", value).expect("valid header")
}

fn json<T: Serialize>(status: u16, value: &T) -> HttpResponse {
    let body = serde_json::to_vec(value).unwrap_or_default();
    Response::from_data(body)
        .with_status_code(status)
        .with_header(content_type("application/json"))
}

fn text(status: u16, body: &str) -> HttpResponse {
    Response::from_data(body.as_bytes().to_vec())
        .with_status_code(status)
        .with_header(content_type("text/plain; charset=utf-8"))
}

#[cfg(test)]
mod tests {
    use super::{percent_decode, query_param};

    #[test]
    fn decodes_query() {
        assert_eq!(percent_decode("Ferry+Building%2C%20SF"), "Ferry Building, SF");
        assert_eq!(percent_decode("%D0%9C%D0%BE%D1%81%D0%BA%D0%B2%D0%B0"), "Москва");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(query_param("a=1&q=hi+there", "q").as_deref(), Some("hi there"));
    }
}
