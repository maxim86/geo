//! iOS 17+ through Xcode's `devicectl`, which handles the CoreDevice tunnel and the DeveloperDiskImage.

use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::{Device, Platform};

fn devicectl(args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("xcrun")
        .arg("devicectl")
        .args(args)
        .args(["--quiet", "--timeout", "30"])
        .output()
        .context("could not run xcrun (install Xcode 15 or newer)")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr.lines().find(|l| !l.trim().is_empty()).unwrap_or("unknown error");
        bail!("devicectl: {}", message.trim());
    }
    Ok(output.stdout)
}

/// Paired physical iPhones and iPads known to CoreDevice.
pub fn devices() -> Result<Vec<Device>> {
    let output = devicectl(&["list", "devices", "--json-output", "-"])?;
    let json: Value = serde_json::from_slice(&output).context("unexpected devicectl output")?;
    let devices = json["result"]["devices"].as_array().cloned().unwrap_or_default();

    Ok(devices
        .iter()
        .filter(|d| {
            let hardware = &d["hardwareProperties"];
            hardware["reality"] == "physical"
                && hardware["platform"] == "iOS"
                && d["connectionProperties"]["pairingState"] == "paired"
        })
        .filter_map(|d| {
            Some(Device {
                platform: Platform::Ios,
                id: d["hardwareProperties"]["udid"].as_str()?.to_string(),
                name: d["deviceProperties"]["name"].as_str().unwrap_or("iPhone").to_string(),
                os_version: d["deviceProperties"]["osVersionNumber"]
                    .as_str()
                    .unwrap_or("?")
                    .to_string(),
            })
        })
        .collect())
}

pub fn set(udid: &str, lat: f64, lng: f64) -> Result<()> {
    // `=` keeps negative values from being parsed as options.
    let lat = format!("--latitude={lat:.8}");
    let lng = format!("--longitude={lng:.8}");
    devicectl(&[
        "device",
        "simulate",
        "location",
        "coordinate",
        "--device",
        udid,
        &lat,
        &lng,
    ])?;
    Ok(())
}

pub fn clear(udid: &str) -> Result<()> {
    devicectl(&["device", "simulate", "location", "clear", "--device", udid])?;
    Ok(())
}
