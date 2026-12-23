# Third-Party Notices

Music Take-Out includes or builds with the following third-party components.
This file says what each is used for; it does not replace the original license
texts. The installer puts those in `THIRD_PARTY_LICENSES.txt` next to the
program (`scripts\license-texts.ps1` collects them from each component's source),
and MTO Link carries its own in `assets/licenses/`. The complete lists, with
every version, are generated from the lock files:

- [third_party/crates.md](third_party/crates.md): every Rust crate
- [third_party/npm.md](third_party/npm.md): every npm package bundled into the window

`scripts\verify.ps1` checks that those lists are up to date and that no
component is under the GPL.

## Tauri

The window is built with Tauri 2 (Copyright The Tauri Programme within The
Commons Conservancy, MIT License or Apache License 2.0), with its dialog
plugin, and the libraries it uses: wry, tao, serde, tokio and others, under
the MIT License or the Apache License 2.0.

The HTML and CSS parsing that Tauri uses includes cssparser, selectors,
dtoa-short and option-ext, under the Mozilla Public License 2.0. They are used
unmodified; their source is at the addresses in `third_party/crates.md`.

## Microsoft WebView2

The window is drawn by the Microsoft Edge WebView2 Runtime, a Windows
prerequisite that Windows 11 already has. Music Take-Out does not bundle it;
Tauri's `webview2-com` bindings are under the MIT License.

## The installer: brotli, sha2, winreg

The installer (apps/mto-setup) unpacks the app with brotli (Copyright Dropbox,
Inc., BSD-3-Clause and MIT License), checks it with sha2 (MIT License or Apache
License 2.0) and registers it with winreg (MIT License). It draws its screens
with wry and tao, as the window does.

## The windows crate

Music Take-Out talks to drives and to MTP devices (Windows Portable Devices)
through Microsoft's `windows` crate (Copyright Microsoft Corporation, MIT
License or Apache License 2.0).

## aoa-link, winusb-swap and nusb

Music Take-Out talks to MTO Link through aoa-link, and winusb-swap lends the
phone Windows' own WinUSB driver while they talk. Both are made by Capitata,
under the Apache License 2.0, and are in `third_party/` as submodules. aoa-link
reaches USB through nusb (MIT License or Apache License 2.0).

## lofty, walkdir, serde_json, uuid

lofty (tags and audio properties), walkdir (walking the library folder),
serde_json (the `.mto` files and the settings) and uuid (player IDs), each
under the MIT License or the Apache License 2.0, or the Unlicense or the MIT
License (walkdir).

## encoding_rs and chardetng

Tags written in older encodings (such as Shift_JIS) are read with encoding_rs
(Copyright Mozilla Foundation and contributors, MIT License or Apache License
2.0, with data under the BSD 3-Clause License) and chardetng, which guesses the
encoding (Copyright Mozilla Foundation, MIT License or Apache License 2.0).

## image

Album covers are read and shrunk with the image crate (Copyright The image-rs
Developers, MIT License or Apache License 2.0) and the JPEG, PNG and WebP
decoders it uses (zune-jpeg, png, image-webp and others under the MIT License,
the Apache License 2.0 or the zlib License).

## libFLAC

CDs are saved as FLAC with libFLAC (Copyright Josh Coalson and the Xiph.Org
Foundation, BSD 3-Clause License), built from source through the
`libflac-sys` crate (BSD 3-Clause License). Only the library is built; the
FLAC command-line programs, which are under the GPL, are not.

## Playback: cpal, ringbuf and rubato

Songs are played through cpal (Copyright the cpal contributors, Apache
License 2.0), which sends the sound to Windows' default output, and ringbuf
(Copyright Alexey Gerasev, MIT License or Apache License 2.0). The songs are
decoded by FFmpeg, run as a separate program as described below, at their own
sample rate. When it differs from the output's, rubato (Copyright Henrik
Enquist, MIT License or Apache License 2.0) converts it, with RustFFT and
realfft (MIT License or Apache License 2.0).

## CD lookups: ureq, native-tls, sha1, base64

The CD's song titles and cover are looked up over HTTPS with ureq (MIT
License or Apache License 2.0), using Windows' own TLS through native-tls
(MIT License or Apache License 2.0). The disc ID is computed with sha1 and
base64 (MIT License or Apache License 2.0).

The song titles come from MusicBrainz (https://musicbrainz.org), whose core
data is in the public domain (CC0). Covers come from the Cover Art Archive
(https://coverartarchive.org); each cover belongs to its rights holder, and
Music Take-Out saves it only into the user's own library.

## React, fonts and icons

The window's page bundles React and React DOM (Copyright Meta Platforms, Inc.
and affiliates, MIT License) and `@tauri-apps/api` and
`@tauri-apps/plugin-dialog` (MIT License or Apache License 2.0). Vite,
TypeScript and the Tauri CLI are used only to build it and are not shipped.

The page uses the M PLUS 1 font (Copyright The M+ FONTS Project Authors, SIL
Open Font License 1.1) and, for the name in the top bar, the Poiret One font
(Copyright 2011 The Poiret One Project Authors, SIL Open Font License 1.1). Both are packaged by
Fontsource (`@fontsource/m-plus-1`, `@fontsource/poiret-one`).

Its icons are shapes from Material Symbols Sharp (Copyright Google LLC, Apache
License 2.0, https://fonts.google.com/icons), kept in
`apps/mto-app/ui/src/symbols.ts`.

## MTO Link (the phone app)

The phone app (`apps/mto-android`) bundles the M PLUS 1 variable font
(`MPLUS1[wght].ttf`, Copyright 2021 The M+ FONTS Project Authors) and the Poiret One
font (`PoiretOne-Regular.ttf`, Copyright 2011 The Poiret One Project Authors), both
under the SIL Open Font License 1.1 and taken from github.com/google/fonts. Their
license texts ship with the app in `assets/licenses/`.

Its icons are shapes from Material Symbols Sharp (Copyright Google LLC, Apache
License 2.0), kept as vector drawables in `app/src/main/res/drawable/`. It talks to
the PC with aoa-link (`third_party/aoa-link`, Apache License 2.0).

The app includes the Kotlin standard library and the JetBrains annotations
(Copyright JetBrains s.r.o. and Kotlin Programming Language contributors, Apache
License 2.0).

## FFmpeg

Music Take-Out converts audio by running FFmpeg (https://ffmpeg.org) as a
separate program. FFmpeg is not part of this repository and Music Take-Out
does not link to it. Only LGPL builds are used: FFmpeg built without
`--enable-gpl` and `--enable-nonfree`, under the GNU Lesser General Public
License 3.0 or later (they are built with `--enable-version3`), such as the
`win64-lgpl` builds from https://github.com/BtbN/FFmpeg-Builds. These include the LAME MP3 encoder
(LGPL) and libopus (BSD).

Music Take-Out ships with FFmpeg 9.1, the build that
`scripts\fetch-ffmpeg.ps1` names and checks, in `ffmpeg\` next to the
program. With it come FFmpeg's license (`LICENSE.txt`, the LGPL 3.0), the GPL 3.0
that the LGPL 3.0 refers to (`GPL-3.0.txt`), the licenses of the libraries inside
that build (`LIBRARIES.txt`, collected by `scripts/ffmpeg-licenses.py` from the
sources it was built from), and `SOURCE.txt`, which says where the exact FFmpeg source and the build scripts can be had. You may
replace `ffmpeg.exe` with your own build.
