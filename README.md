<h1 align="center">Music Take-Out</h1>

<p align="center">
  Take your PC's music library to any player.<br>
  Plug in an Android phone or a music player, and the songs it is missing go over USB,<br>
  in a format it can play. No server, no cloud, no account.
</p>

<p align="center">
  <a href="README_JP.md">日本語</a> ·
  <a href="#build">Build</a> ·
  <a href="#status">Status</a> ·
  <a href="https://capitata.dev">capitata.dev</a>
</p>

Music Take-Out (MTO) copies music from your PC to the players you plug in:
Android phones over MTP, and music players (DAPs), SD cards and USB drives
that show up as a drive. It sends only the songs that are missing, lays them
out by artist and album, and converts what a player cannot play. Your
library on the PC is never changed. Everything runs on your PC.

## What it does

- **Any player.** MTP (most Android phones) and USB storage (most DAPs, SD
  cards) are handled the same way. Each player is recognized by a small
  marker file it carries, not by its drive letter.
- **Only what is missing.** A second sync sends nothing. When a song changes
  on the PC, it is sent again.
- **Tidy folders.** `Album Artist/Album/01 Title.flac`; multi-disc albums as
  `1-01 Title.flac`; songs without tags under `Unknown Artist/Unknown Album`.
  See [the layout](docs/device-layout.md), [one device over several links](docs/device-connections.md).
- **Tags that read right.** Tags in older encodings (such as Shift_JIS) and
  in fields only some software uses (such as Music Center's WAV tags) are
  read correctly, and the copy sent to the player gets standard UTF-8 tags.
- **A format the player can play.** Each player has a list of what it plays
  and a preset (original, FLAC, MP3 320 kbps, Opus). ALAC becomes FLAC for
  Android, DSD becomes 24-bit / 176.4 kHz FLAC where DSD does not play, and
  32-bit becomes 24-bit. Lossy songs are never converted to another lossy
  format when the player can play them. Converted files are cached on the PC.
- **Careful with your files.** MTO only overwrites or deletes files it put on
  the player itself, as recorded on the player in `.mto/manifest.json`.
  Songs you copied by hand are left alone, and songs removed from the library
  are not deleted from the player.

## Status

A preview (0.1). The window plays your library (shared or exclusive WASAPI
output, with optional upsampling), keeps playlists and auto-updating
playlists, imports CDs, and syncs the players you plug in, holding the songs
for a player that is not connected until it is. It runs on Windows 11; the
core does not depend on Windows, so Linux and macOS can follow. The phone app
for the wireless and AOA routes is not designed yet.

| Tried on | Result |
| --- | --- |
| Pixel 7a (MTP) | Detect, write, read back, delete, sync and re-sync. About 30 MB/s writing. |
| A DAP as USB storage (exFAT, 256 GB) | The same, plus conversion with FFmpeg 9.0 (LGPL): ALAC to FLAC with the cover kept, 32-bit 352.8 kHz to 24-bit 176.4 kHz, switching to Opus and back. |

## Install

Download `Music Take-Out_0.1.0_x64-setup.exe` from
[Releases](https://github.com/Capitata-dev/MTO/releases). It installs for
all users, asks for administrator permission once (to set up USB for MTO Link,
the phone app), and includes the LGPL build of FFmpeg used for conversion. The installer is not signed yet, so
Windows SmartScreen may stop it the first time: choose **More info**, then
**Run anyway**. Uninstall it from Settings > Apps.

## Command-line tool

```powershell
.\target\debug\mto.exe devices
```

```powershell
.\target\debug\mto.exe sync D:\Music "mtp:Pixel 7a" --music-dir Music --dry-run
```

- The target is a drive (`F:`), `mtp:` followed by part of the device name,
  or `phonelink:` followed by part of the phone's name for a phone shown
  through Windows Phone Link (wireless).
- A phone is first synced over USB. `mto link "mtp:Pixel 7a" "phonelink:Pixel 7a"`
  then tells Music Take-Out that the Phone Link folder is the same phone, and
  later syncs can go over the air. Files it replaces there go to the phone's
  recycle bin. See [docs/device-connections.md](docs/device-connections.md).
- `--dry-run` shows the plan and writes nothing to the player.
- `--device android|dap|dap-dsd|mp3` sets what the player plays (MTP
  devices default to `android`, drives to `dap`), and
  `--preset original|flac|mp3|opus` how to convert.
- `--info-encoding utf-8|source|shift-jis|none` sets how the RIFF INFO tags
  of WAV files are written when their tags are rewritten (UTF-8 by default).
  Windows Explorer reads INFO in the PC's own encoding, so on Japanese Windows
  `shift-jis` or `source` shows Japanese correctly there. The ID3 tags that
  players read are UTF-8 either way.
- Conversion uses an **LGPL build of FFmpeg**, which comes with MTO in
  `ffmpeg\` next to the program. `scripts\fetch-ffmpeg.ps1` fetches it (see
  Build). Another FFmpeg can be used with `--ffmpeg` or the `MTO_FFMPEG`
  environment variable.
- MTO writes only to removable drives, never to internal ones.

## Privacy

MTO has no account and no telemetry. The only thing that uses the network is
looking up a CD's song titles and cover when you import it; it sends the
CD's disc ID, not anything about you. What it keeps is the conversion cache on
the PC and two small files on each player (with a copy of them on the PC).
See [the privacy notice](PRIVACY.md).

## Build

You need Windows 11, Rust (stable, with the MSVC toolchain), the Visual
Studio Build Tools with the C++ workload and its CMake tools (for libFLAC), and
Node.js for the window's page. `crates/mto-device` uses two of our own
libraries as git submodules in `third_party/`, so clone with
`git clone --recurse-submodules` (or run `git submodule update --init`).

```powershell
cd apps\mto-app\ui
npm ci
npm run build
cd ..\..\..
.\scripts\fetch-ffmpeg.ps1
cargo build
.\scripts\verify.ps1
```

`fetch-ffmpeg.ps1` downloads a pinned LGPL build of FFmpeg (about 180 MB,
checked against its SHA-256) into `ffmpeg\`, and `cargo build` copies it next
to the program. Without it everything still builds; only conversion needs it.

`verify.ps1` builds the window's page, checks formatting and lints, builds
everything, runs the tests and checks [the rules](CONTRIBUTING.md#rules).
To run the window while you work on it, with the page reloading as you edit:

```powershell
cd apps\mto-app
.\ui\node_modules\.bin\tauri.cmd dev
```

To build the installer (into `target\release\bundle\nsis\`), after
`fetch-ffmpeg.ps1`. The extra config adds FFmpeg and winusb-swap to the
installer. The installer is for all users (Program Files) and installs the
winusb-swap service once, so that MTO Link can connect over USB without asking
for administrator permission each time:

```powershell
cargo build --release --bin winusb-swap --manifest-path third_party\winusb-swap\Cargo.toml
cd apps\mto-app
.\ui\node_modules\.bin\tauri.cmd build --config tauri.installer.conf.json
```

| Path | Contents |
| --- | --- |
| `crates/mto-core` | Layout, library scanning, the player marker, format decisions, conversion, sync, and CD import (disc ID, MusicBrainz lookup, FLAC). No Windows code. |
| `crates/mto-device` | Windows devices: drives, MTP through Windows Portable Devices, AOA (USB link to the phone app), and reading CDs. |
| `crates/mto-cli` | The `mto` command (prototype). |
| `apps/mto-app` | The window: Tauri, with a React and Fluent UI page in `ui/`. |
| `apps/mto-android` | MTO Link, the phone app for the AOA route (Kotlin). Build with `.\gradlew.bat :app:assembleDebug` (JDK 17 and the Android SDK). MTO Link Retro, for Android 5.0 to 10, is built from the same code (`assembleRetroDebug`). |
| `third_party/aoa-link`, `third_party/winusb-swap` | Submodules: [aoa-link](https://github.com/Capitata-dev/aoa-link) (AOA link, PC and phone) and [winusb-swap](https://github.com/Capitata-dev/winusb-swap) (WinUSB for a moment, on Windows). |
| `docs` | Design notes: [registering players](docs/device-registration.md), [the layout](docs/device-layout.md), [the AOA route](docs/aoa-route.md). |
| `scripts` | `verify.ps1`, `fetch-ffmpeg.ps1`, and `third-party.ps1`, which writes the full list of third-party components to `third_party/`. |

## Contributing

Bug reports, ideas and pull requests are welcome. See
[Contributing](CONTRIBUTING.md).

## License

The source code is available under the
[Functional Source License 1.1](LICENSE.md) (FSL-1.1-ALv2): use it, change it
and share it for anything except a competing commercial product. Each release
becomes Apache 2.0 two years after it is published. The details are in
[Licensing](LICENSING.md) and [third-party notices](THIRD_PARTY_NOTICES.md).

Music Take-Out is made by [Capitata](https://capitata.dev) and
[its contributors](CONTRIBUTORS.md).
