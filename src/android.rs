//! Android through `adb` and the Appium Settings app, which acts as the mock location provider.
//!
//! Android only accepts fake locations from the app selected as "mock location app", so a helper app has to be
//! installed on the phone once: https://github.com/appium/io.appium.settings/releases

use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::{Device, Platform};

const HELPER: &str = "io.appium.settings";
const SERVICE: &str = "io.appium.settings/.LocationService";

fn adb_path() -> PathBuf {
    let sdk_adb = |root: PathBuf| root.join("platform-tools/adb");
    let candidates = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .iter()
        .filter_map(|var| std::env::var_os(var).map(PathBuf::from).map(sdk_adb))
        .chain(std::env::var_os("HOME").map(|home| sdk_adb(PathBuf::from(home).join("Library/Android/sdk"))))
        .chain([
            PathBuf::from("/opt/homebrew/bin/adb"),
            PathBuf::from("/usr/local/bin/adb"),
        ]);
    for candidate in candidates {
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("adb") // Hope it is on PATH.
}

fn adb(serial: Option<&str>, args: &[&str]) -> Result<String> {
    let mut command = Command::new(adb_path());
    if let Some(serial) = serial {
        command.args(["-s", serial]);
    }
    let output = command
        .args(args)
        .output()
        .context("could not run adb (install Android platform-tools: `brew install android-platform-tools`)")?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("adb: {}", stderr.trim());
    }
    Ok(stdout)
}

fn shell(serial: &str, command: &str) -> Result<String> {
    adb(Some(serial), &["shell", command])
}

fn property(serial: &str, name: &str) -> String {
    shell(serial, &format!("getprop {name}"))
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}

/// Phones attached over USB or Wi-Fi with USB debugging authorized.
pub fn devices() -> Result<Vec<Device>> {
    let output = adb(None, &["devices"])?;
    Ok(output
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?;
            if parts.next()? != "device" {
                return None; // "unauthorized" or "offline"
            }
            let model = property(serial, "ro.product.model");
            Some(Device {
                platform: Platform::Android,
                id: serial.to_string(),
                name: if model.is_empty() { serial.to_string() } else { model },
                os_version: property(serial, "ro.build.version.release"),
            })
        })
        .collect())
}

fn ensure_helper(serial: &str) -> Result<()> {
    if !shell(serial, &format!("pm path {HELPER}"))?.contains("package:") {
        bail!(
            "the helper app {HELPER} is not installed. Download settings_apk-debug.apk from \
             https://github.com/appium/io.appium.settings/releases and run `adb -s {serial} install -g <apk>`"
        );
    }
    // Make it the mock location app and let it read the location. Harmless if already granted.
    shell(serial, &format!("appops set {HELPER} android:mock_location allow"))?;
    for permission in ["ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION"] {
        let _ = shell(serial, &format!("pm grant {HELPER} android.permission.{permission}"));
    }
    Ok(())
}

pub fn set(serial: &str, lat: f64, lng: f64) -> Result<()> {
    ensure_helper(serial)?;
    let output = shell(
        serial,
        &format!("am start-foreground-service --user 0 -n {SERVICE} --es latitude {lat:.8} --es longitude {lng:.8}"),
    )?;
    if output.contains("Error") {
        bail!("{}", output.trim());
    }
    Ok(())
}

pub fn clear(serial: &str) -> Result<()> {
    shell(serial, &format!("am stopservice -n {SERVICE}"))?;
    Ok(())
}
