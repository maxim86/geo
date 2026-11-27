//! Turn user input into coordinates: either "lat,lng" or an address looked up with OpenStreetMap Nominatim.

use anyhow::{Context, Result, bail};
use serde::Deserialize;

#[derive(serde::Serialize)]
pub struct Place {
    pub lat: f64,
    pub lng: f64,
    pub label: String,
}

/// Parse "37.795,-122.394", "37.795, -122.394" or "37.795 -122.394".
pub fn parse_coordinates(input: &str) -> Option<(f64, f64)> {
    let mut parts = input
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|p| !p.is_empty());
    let lat: f64 = parts.next()?.parse().ok()?;
    let lng: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
        return None;
    }
    Some((lat, lng))
}

#[derive(Deserialize)]
struct NominatimResult {
    lat: String,
    lon: String,
    display_name: String,
}

/// Up to `limit` places matching the address, best match first.
pub fn search(address: &str, limit: usize) -> Result<Vec<Place>> {
    let results: Vec<NominatimResult> = ureq::get("https://nominatim.openstreetmap.org/search")
        .query("q", address)
        .query("format", "json")
        .query("limit", limit.to_string())
        // Nominatim requires an identifying User-Agent.
        .header("User-Agent", concat!("geo-cli/", env!("CARGO_PKG_VERSION")))
        .call()
        .context("address lookup failed")?
        .body_mut()
        .read_json()
        .context("unexpected address lookup response")?;
    results
        .into_iter()
        .map(|r| {
            Ok(Place {
                lat: r.lat.parse().context("bad latitude from lookup")?,
                lng: r.lon.parse().context("bad longitude from lookup")?,
                label: r.display_name,
            })
        })
        .collect()
}

/// The best match for the address.
pub fn lookup(address: &str) -> Result<Place> {
    match search(address, 1)?.into_iter().next() {
        Some(place) => Ok(place),
        None => bail!("address not found: {address}"),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_coordinates;

    #[test]
    fn parses_coordinates() {
        assert_eq!(parse_coordinates("37.795,-122.394"), Some((37.795, -122.394)));
        assert_eq!(parse_coordinates("37.795, -122.394"), Some((37.795, -122.394)));
        assert_eq!(parse_coordinates("37.795 -122.394"), Some((37.795, -122.394)));
    }

    #[test]
    fn rejects_addresses_and_out_of_range() {
        assert_eq!(parse_coordinates("Ferry Building, San Francisco"), None);
        assert_eq!(parse_coordinates("95.0,10.0"), None);
        assert_eq!(parse_coordinates("1,2,3"), None);
    }
}
