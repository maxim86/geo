# geo

[![CI](https://github.com/maxim86/geo/actions/workflows/ci.yml/badge.svg)](https://github.com/maxim86/geo/actions/workflows/ci.yml)

Spoof the GPS location of iPhones and Android phones connected to a Mac, from one command.

```bash
geo devices                                # list connected phones
geo set "Golden Gate Bridge"               # move every phone to an address
geo set 37.795,-122.394 -d sputnik         # coordinates, one phone (name/UDID/serial prefix)
geo clear                                  # back to the real location
geo ui                                     # map in the browser
```

Without `-d`, every connected phone is moved. Addresses are looked up with OpenStreetMap Nominatim.

## UI mode

`geo ui` starts a local web server on `127.0.0.1:8686` and opens a map in the browser: search an address or click
the map, tick the phones, press **Move here** or **Clear**. Use `--port` to change the port and `--no-open` to not
open the browser. The server only answers requests from this Mac.

## Install

```bash
brew install maxim86/tap/geo
```

Or download the latest `geo-vX.Y.Z-macos-universal.tar.gz` from
[Releases](https://github.com/maxim86/geo/releases) (runs on Apple Silicon and Intel, macOS 11+):

```bash
tar -xzf geo-*-macos-universal.tar.gz
xattr -d com.apple.quarantine geo   # the binary is not notarized
mv geo /usr/local/bin/
```

Or build from source with Rust 1.85+:

```bash
cargo install --git https://github.com/maxim86/geo
```

## Device requirements

| Platform | Needs on the Mac | Needs on the phone |
| --- | --- | --- |
| iOS 17+ | Xcode 15 or newer | Paired with Xcode (trust this computer), Developer Mode on |
| Android | `adb` ([platform-tools](https://developer.android.com/tools/releases/platform-tools) or `brew install android-platform-tools`) | USB debugging on, the [Appium Settings](https://github.com/appium/io.appium.settings/releases) helper app |

- **iOS** uses `xcrun devicectl device simulate location`. The spoofed location stays until `geo clear`
  (or a reboot of the phone).
- **Android** only accepts fake locations from an app chosen as the mock location provider. Install the helper once
  with `adb install -g settings_apk-debug.apk`; `geo` makes it the mock location app on every run.

If the tools for a platform are missing, `geo` warns and skips that platform.

## Development

```bash
cargo build              # debug build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt
```

CI ([ci.yml](.github/workflows/ci.yml)) runs fmt, clippy and tests on every push and pull request.

## Releasing

Versions follow [SemVer](https://semver.org). To publish a release:

1. Bump `version` in `Cargo.toml` and run `cargo build` to update `Cargo.lock`.
2. Commit, then tag and push:
   ```bash
   git tag v0.2.0 && git push origin main v0.2.0
   ```

[release.yml](.github/workflows/release.yml) checks that the tag matches `Cargo.toml`, builds a universal
(arm64 + x86_64) binary, attaches it with a SHA-256 checksum to a GitHub Release with generated notes, and updates
the formula in [maxim86/homebrew-tap](https://github.com/maxim86/homebrew-tap) (needs the `TAP_DEPLOY_KEY`
secret, a deploy key with write access to the tap).

## License

[MIT](LICENSE)
