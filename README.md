<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/header-dark.png">
    <img src="docs/images/header-light.png" alt="Music Take-Out" width="600">
  </picture>
</p>

<p align="center">
  A music player for Windows that transfers your PC's music library<br>
  to almost any device, from music players and SD cards to Android phones.
</p>

<p align="center">
  <a href="README_JP.md">日本語</a> ·
  <a href="#install">Install</a> ·
  <a href="#build">Build</a> ·
  <a href="https://capitata.dev">capitata.dev</a>
</p>

<p align="center">
  <img src="docs/images/hero.png" alt="The Music Take-Out home screen on a PC, with the sync summary of the connected music player, M0 Pro, in the panel on the right. Next to it, an Android phone shows MTO Link Retro." width="800"><br>
  <sub>A connected music player and its sync summary.</sub>
</p>

Connect a device to your PC and sync the songs in your library to it.
Music Take-Out organizes the folders and converts formats for each device
automatically. Everything stays on your PC, and no account is needed.

## Features

### Automatic transfer to music players and phones alike

Music Take-Out syncs the songs in your library to the devices you connect
to your PC. It supports these devices and connections:

- **Music players, SD cards and USB drives** connect as USB storage.
- **Android phones and music players with MTP support** connect over MTP
  when you choose **File transfer** in the device's USB setting.
- **Android phones with MTO Link installed** connect over Android Open
  Accessory, with the USB setting left at **Charging only**.

When you connect a device, you can see which songs the sync will add and
remove, and how much space will be left. For each device, choose to sync
**Albums you drag in** or **All albums**. From the second sync on, only the
songs added or changed since the previous sync are transferred. You can
also choose what happens when the device is connected: **Do nothing**,
**Show sync summary** or **Sync automatically**. When you close the window,
Music Take-Out keeps running in the notification area, so connecting a device
is all it takes to sync. It can also open when Windows starts. You can turn
both off in the settings.

Albums on a USB-connected device that aren't on this PC, including ones you
copied there yourself, are listed in the device area. You can import them into
your library; the songs on the device stay where they are and are synced from
then on.

Devices connected as USB storage can be ejected safely right from the sync
result or its notification with **Eject**.

Once a device is set up, Music Take-Out recognizes it as the same device
automatically, even if its drive letter or USB port changes.

<p align="center">
  <img src="docs/images/syncing.png" alt="The device panel during a sync" width="720"><br>
  <sub>Syncing</sub>
</p>

### Converted to a format your device can play

When Music Take-Out transfers songs from your library to a device, it
automatically converts the songs the device cannot play. Set the formats
each device plays and the audio quality: **Original**, **Convert all to
FLAC**, **MP3 320 kbps** or **Opus 160 kbps**.

With **Original**, only the songs the device cannot play are converted, and
the rest are transferred as they are. For example, ALAC songs are converted
to FLAC, and for a music player without DSD support, DSD songs are
converted to 24-bit / 176.4 kHz FLAC. Lossy songs are never converted to
another lossy format. Converted files are kept on the PC and reused in the
next sync.

<p align="center">
  <img src="docs/images/register.png" alt="Setting up a new device" width="720"><br>
  <sub>Set up new device</sub>
</p>

### Tidy folders and tags that display correctly

Music Take-Out saves the songs it transfers in folders on the device, as
`Album Artist/Album/01 Title.flac`. For albums with more than one disc, the
file name starts with the disc number, as in `1-01 Title.flac`.

It reads the tags of the songs in your library correctly, including tags
written in Shift_JIS and the tags Music Center writes to WAV files. The
songs on the device get UTF-8 tags, so titles and artist names display
correctly on the device too.

### Songs you added another way stay as they are

Music Take-Out keeps a record on the device of the songs it transferred,
and overwrites or deletes only those songs. Songs saved to the device by
other apps or by hand are never changed or deleted by a sync. The songs in
your library on the PC are never changed either, even when they are
transferred or converted.

### Android phones sync even in Charging only mode

<img src="docs/images/phone.png" alt="MTO Link Retro on an Android phone, showing the number of songs and the last sync" width="180" align="right">

Install the companion app MTO Link on your Android phone, and a sync starts
as soon as you connect it to your PC, with the USB setting left at
**Charging only**. MTO Link communicates with the PC over USB using Android
Open Accessory. Before the sync starts, you can choose **Sync now** or
**Skip this time** on either the phone or the PC.

The first time you connect, enter the six-digit number shown on the PC into
MTO Link to pair the PC and the phone. After that, MTO Link communicates
only with the paired PC. MTO Link never connects to the internet.

MTO Link supports Android 11 and later, and MTO Link Retro supports
Android 5.0 to 10. To get it, see [Install](#mto-link). A phone without
MTO Link can also sync over MTP: choose **File transfer** in its USB
setting.

<br clear="right">

### Playback and CD import on the PC

Music Take-Out is also a music player for the library on your PC. Play
songs by album, artist, playlist or auto playlist. Audio is output through
WASAPI in shared or exclusive mode, with upsampling support. The media
keys on your keyboard work too, and the song that's playing appears with
its cover in the Windows media controls. Next time you open the app, you can
pick up where you left off. Home shows **Recently played**, **Most played**
and artist mixes built from what you listen to.

Import CDs into your library as FLAC. Song titles and covers are fetched
from MusicBrainz and the Cover Art Archive automatically. If no titles are
found, copy a track list from a web page and paste it into **Paste titles**
to apply them all at once (numbers and lengths are removed for you), or
configure an optional [CDDB-compatible server](docs/cddb.md).

Drag songs or folders from File Explorer to copy them into your library.
Songs and albums you no longer need go to the Recycle Bin with **Delete…**
in the right-click menu.

<table>
  <tr>
    <td width="50%"><img src="docs/images/album.png" alt="An album page"></td>
    <td width="50%"><img src="docs/images/cd.png" alt="Importing a CD"></td>
  </tr>
  <tr>
    <td><sub>Album</sub></td>
    <td><sub>Import CD</sub></td>
  </tr>
</table>

## Privacy

Music Take-Out requires no account and does not send usage data. By default,
it connects to the internet only to retrieve song titles and covers from
MusicBrainz and the Cover Art Archive (plus any [CDDB server](docs/cddb.md)
you choose to configure). When you import a CD, it sends the CD's disc ID and
table of contents, which do not identify you. When it looks up an album, it
sends the album title and artist. The data Music Take-Out stores, and where,
is described in [the privacy notice](PRIVACY.md).

## Install

### Music Take-Out

Download `Music.Take-Out_0.1.4_x64-setup.exe` from
[Releases](https://github.com/Capitata-dev/MTO/releases/latest) and run it.

- Supported OS: Windows 11.
- Installation requires administrator rights.
- FFmpeg (LGPL build), used for conversion, is installed at the same time.

The installer is not code-signed, so Windows SmartScreen may show a warning
the first time you run it.

### MTO Link

Connect your phone to the PC, choose **Install MTO Link…** in Music Take-Out and
select your Android version to show a QR code. Scan it with your phone's
camera to download the app. You can also download it from
[Releases](https://github.com/Capitata-dev/MTO/releases/latest).

| Android | App | File |
| --- | --- | --- |
| 11 and later | MTO Link | `MTO-Link.apk` |
| 5.0 to 10 | MTO Link Retro | `MTO-Link-Retro.apk` |

<p align="center">
  <img src="docs/images/link-pick.png" alt="Choosing the Android version of the phone" width="49%">
  <img src="docs/images/link-qr.png" alt="The QR code for MTO Link, with the steps" width="49%"><br>
  <sub>Install MTO Link</sub>
</p>

## Build

You need Windows 11, the stable Rust toolchain for MSVC, the Visual Studio
Build Tools with the C++ workload and its CMake tools, and Node.js. Clone
with the submodules (`git clone --recurse-submodules`).

```powershell
cd apps\mto-app\ui
npm ci
npm run build
cd ..\..\..
.\scripts\fetch-ffmpeg.ps1
cargo build
.\scripts\verify.ps1
```

`fetch-ffmpeg.ps1` downloads a pinned LGPL build of FFmpeg into `ffmpeg\`.
Music Take-Out builds without it, but conversion is then unavailable.
`verify.ps1` builds, runs the tests and checks [the rules](CONTRIBUTING.md#rules).

To run the app during development, run `.\ui\node_modules\.bin\tauri.cmd dev`
in `apps\mto-app`.

To build the installer, run these commands after `fetch-ffmpeg.ps1`. It is
written to `target\setup\`.

```powershell
cargo build --release --bin winusb-swap --manifest-path third_party\winusb-swap\Cargo.toml
.\scripts\build-setup.ps1
```

To build MTO Link, run `.\gradlew.bat :app:assembleStandardDebug` in
`apps\mto-android`; for MTO Link Retro, run `assembleRetroDebug`. Both need
JDK 17 and the Android SDK.

| Path | Contents |
| --- | --- |
| `crates/mto-core` | Layout, library scanning, device markers, format decisions, conversion, sync, settings and CD import. No Windows-specific code. |
| `crates/mto-device` | Device access on Windows: drives, MTP through Windows Portable Devices, AOA communication with MTO Link, Phone Link and CD reading. |
| `crates/mto-cli` | The `mto` command. |
| `apps/mto-app` | The Music Take-Out app. Tauri and React. |
| `apps/mto-setup` | The installer and uninstaller. Rust, with the screens drawn by WebView2. |
| `apps/mto-android` | MTO Link and MTO Link Retro. Kotlin. |
| `third_party/aoa-link`, `third_party/winusb-swap` | Submodules. [aoa-link](https://github.com/Capitata-dev/aoa-link): AOA communication between a PC and a phone. [winusb-swap](https://github.com/Capitata-dev/winusb-swap): temporary WinUSB driver assignment on Windows. |
| `tools/e2e` | End-to-end tests of the app. |
| `scripts` | Scripts that check the code, download FFmpeg and generate the third-party inventory. |

## Contributing

We welcome bug reports, ideas and pull requests. See
[Contributing](CONTRIBUTING.md).

## License

The source code is published under the
[Functional Source License 1.1](LICENSE.md) (FSL-1.1-ALv2). It may be used,
modified and redistributed for any purpose other than a competing
commercial product. Two years after its publication date, each release
automatically becomes licensed under the Apache License 2.0. The binding
terms are in the English documents, [Licensing](LICENSING.md) and
[third-party notices](THIRD_PARTY_NOTICES.md).

Music Take-Out is made by [Capitata](https://capitata.dev) and
[its contributors](CONTRIBUTORS.md).

<p align="center">
  <a href="https://capitata.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/images/capitata-dark.png">
      <img src="docs/images/capitata-light.png" alt="Capitata" width="160">
    </picture>
  </a>
</p>
