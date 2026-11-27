//! `geo`: spoof the GPS location of connected iPhones and Android phones from a Mac.

mod android;
mod geocode;
mod ios;
mod ui;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about = "Spoof the location of connected iOS and Android devices")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List devices that can be spoofed.
    Devices,
    /// Move devices to an address or to "lat,lng".
    Set {
        /// Only this device (name, UDID or serial, case-insensitive prefix). Default: all devices.
        #[arg(short, long)]
        device: Option<String>,
        /// An address ("Ferry Building, San Francisco") or coordinates ("37.795,-122.394").
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        place: Vec<String>,
    },
    /// Stop spoofing and return devices to their real location.
    Clear {
        /// Only this device (name, UDID or serial, case-insensitive prefix). Default: all devices.
        #[arg(short, long)]
        device: Option<String>,
    },
    /// Open a map in the browser to pick locations and devices.
    Ui {
        /// Port for the local web server (only reachable from this Mac).
        #[arg(short, long, default_value_t = 8686)]
        port: u16,
        /// Do not open the browser automatically.
        #[arg(long)]
        no_open: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Ios,
    Android,
}

/// A connected phone.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Device {
    pub platform: Platform,
    /// UDID for iOS, adb serial for Android.
    pub id: String,
    pub name: String,
    pub os_version: String,
}

impl Device {
    pub fn set(&self, lat: f64, lng: f64) -> Result<()> {
        match self.platform {
            Platform::Ios => ios::set(&self.id, lat, lng),
            Platform::Android => android::set(&self.id, lat, lng),
        }
    }

    pub fn clear(&self) -> Result<()> {
        match self.platform {
            Platform::Ios => ios::clear(&self.id),
            Platform::Android => android::clear(&self.id),
        }
    }

    fn matches(&self, filter: &str) -> bool {
        let filter = filter.to_lowercase();
        self.id.to_lowercase().starts_with(&filter) || self.name.to_lowercase().starts_with(&filter)
    }

    fn label(&self) -> String {
        let platform = match self.platform {
            Platform::Ios => "iOS",
            Platform::Android => "Android",
        };
        format!("{} ({} {})", self.name, platform, self.os_version)
    }
}

/// All devices from both platforms. A platform whose tooling is missing is skipped with a warning.
pub fn all_devices() -> Vec<Device> {
    let mut devices = Vec::new();
    for (platform, result) in [("iOS", ios::devices()), ("Android", android::devices())] {
        match result {
            Ok(found) => devices.extend(found),
            Err(error) => eprintln!("warning: skipping {platform}: {error:#}"),
        }
    }
    devices
}

fn select_devices(filter: Option<&str>) -> Result<Vec<Device>> {
    let devices = all_devices();
    let selected: Vec<Device> = match filter {
        Some(filter) => devices.into_iter().filter(|d| d.matches(filter)).collect(),
        None => devices,
    };
    if selected.is_empty() {
        match filter {
            Some(filter) => bail!("no device matches \"{filter}\" (see `geo devices`)"),
            None => bail!("no devices connected"),
        }
    }
    Ok(selected)
}

/// Run `action` on every device and report each result. Fails if any device failed.
fn for_each(devices: &[Device], action: impl Fn(&Device) -> Result<()>) -> Result<()> {
    let mut failed = 0;
    for device in devices {
        match action(device) {
            Ok(()) => println!("✓ {}", device.label()),
            Err(error) => {
                failed += 1;
                eprintln!("✗ {}: {error:#}", device.label());
            }
        }
    }
    if failed > 0 {
        bail!("{failed} of {} device(s) failed", devices.len());
    }
    Ok(())
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Devices => {
            let devices = all_devices();
            if devices.is_empty() {
                println!("No devices connected.");
            }
            for device in devices {
                println!("{:<40} {}", device.label(), device.id);
            }
        }
        Command::Set { device, place } => {
            let place = place.join(" ");
            let (lat, lng) = match geocode::parse_coordinates(&place) {
                Some(coordinates) => coordinates,
                None => {
                    let found = geocode::lookup(&place)?;
                    println!("{}", found.label);
                    (found.lat, found.lng)
                }
            };
            println!("→ {lat:.6}, {lng:.6}");
            let devices = select_devices(device.as_deref())?;
            for_each(&devices, |d| d.set(lat, lng))?;
        }
        Command::Clear { device } => {
            let devices = select_devices(device.as_deref())?;
            for_each(&devices, Device::clear)?;
        }
        Command::Ui { port, no_open } => ui::serve(port, !no_open)?,
    }
    Ok(())
}
