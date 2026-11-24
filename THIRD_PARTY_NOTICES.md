# Third-Party Notices

Music Take-Out builds with the following third-party components. This file
is an inventory, not a replacement for the original license texts, which
come with each component's source. `scripts\verify.ps1` checks that every
dependency is listed here and that none of them is under the GPL.

## Rust crates

Each crate is used under the license shown (where it offers a choice, under
the MIT License or the Apache License 2.0). The versions are those in
`Cargo.lock`.

| Crate | Version | License | Used for |
| --- | --- | --- | --- |
| lofty | 0.25.5 | MIT OR Apache-2.0 | Reading tags and audio properties |
| lofty_attr | 0.13.0 | MIT OR Apache-2.0 | Part of lofty (build time) |
| ogg_pager | 0.8.0 | MIT OR Apache-2.0 | Part of lofty (Ogg files) |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | Used by lofty |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | Used by flate2 |
| zlib-rs | 0.6.8 | Zlib | Used by flate2 |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | Used by miniz_oxide |
| simd-adler32 | 0.3.10 | MIT | Used by miniz_oxide |
| crc32fast | 1.5.5 | MIT OR Apache-2.0 | Used by flate2 |
| byteorder | 1.5.0 | Unlicense OR MIT | Used by lofty |
| data-encoding | 2.11.1 | MIT | Used by lofty |
| log | 0.4.35 | MIT OR Apache-2.0 | Used by lofty |
| paste | 1.0.15 | MIT OR Apache-2.0 | Used by lofty (build time) |
| walkdir | 2.5.1 | Unlicense OR MIT | Walking the library folder |
| same-file | 1.0.6 | Unlicense OR MIT | Used by walkdir |
| winapi-util | 0.1.11 | Unlicense OR MIT | Used by walkdir |
| serde | 1.0.229 | MIT OR Apache-2.0 | Reading and writing `.mto` files |
| serde_core | 1.0.229 | MIT OR Apache-2.0 | Part of serde |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 | Part of serde (build time) |
| serde_json | 1.0.154 | MIT OR Apache-2.0 | JSON for `.mto` files |
| itoa | 1.0.19 | MIT OR Apache-2.0 | Used by serde_json |
| memchr | 2.8.3 | Unlicense OR MIT | Used by serde_json |
| zmij | 1.0.23 | MIT | Used by serde_json |
| uuid | 1.29.3 | Apache-2.0 OR MIT | Player IDs |
| getrandom | 0.4.3 | MIT OR Apache-2.0 | Used by uuid |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | Used by several crates |
| libc | 0.2.191 | MIT OR Apache-2.0 | Used by getrandom on other platforms |
| r-efi | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | Used by getrandom on UEFI only; used under MIT |
| windows | 0.62.2 | MIT OR Apache-2.0 | Windows Portable Devices (MTP), drives |
| windows-core | 0.62.2 | MIT OR Apache-2.0 | Part of windows |
| windows-collections | 0.3.2 | MIT OR Apache-2.0 | Part of windows |
| windows-future | 0.3.2 | MIT OR Apache-2.0 | Part of windows |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 | Part of windows (build time) |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 | Part of windows (build time) |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | Part of windows |
| windows-numerics | 0.3.1 | MIT OR Apache-2.0 | Part of windows |
| windows-result | 0.4.1 | MIT OR Apache-2.0 | Part of windows |
| windows-strings | 0.5.1 | MIT OR Apache-2.0 | Part of windows |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | Used by walkdir and others |
| windows-threading | 0.2.1 | MIT OR Apache-2.0 | Part of windows |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | Build time only |
| quote | 1.0.47 | MIT OR Apache-2.0 | Build time only |
| syn | 2.0.119, 3.0.10 | MIT OR Apache-2.0 | Build time only |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | Build time only |
| rustversion | 1.0.23 | MIT OR Apache-2.0 | Build time only |
| wasm-bindgen | 0.2.130 | MIT OR Apache-2.0 | Used by getrandom on WebAssembly only |
| wasm-bindgen-macro | 0.2.130 | MIT OR Apache-2.0 | WebAssembly only (build time) |
| wasm-bindgen-macro-support | 0.2.130 | MIT OR Apache-2.0 | WebAssembly only (build time) |
| wasm-bindgen-shared | 0.2.130 | MIT OR Apache-2.0 | WebAssembly only |
| js-sys | 0.3.107 | MIT OR Apache-2.0 | WebAssembly only |
| bumpalo | 3.20.4 | MIT OR Apache-2.0 | WebAssembly only (build time) |
| futures-core | 0.3.34 | MIT OR Apache-2.0 | WebAssembly only |
| futures-task | 0.3.34 | MIT OR Apache-2.0 | WebAssembly only |
| futures-util | 0.3.34 | MIT OR Apache-2.0 | WebAssembly only |
| pin-project-lite | 0.2.18 | Apache-2.0 OR MIT | WebAssembly only |
| slab | 0.4.12 | MIT | WebAssembly only |

Crates marked "WebAssembly only", "UEFI only" or "other platforms" are in
`Cargo.lock` because a dependency can use them elsewhere; the Windows build
does not include them.

## FFmpeg

Music Take-Out converts audio by running FFmpeg (https://ffmpeg.org) as a
separate program. FFmpeg is not part of this repository and Music Take-Out
does not link to it. Only LGPL builds are used: FFmpeg built without
`--enable-gpl` and `--enable-nonfree`, under the GNU Lesser General Public
License 2.1 or later, such as the `win64-lgpl` builds from
https://github.com/BtbN/FFmpeg-Builds. These include the LAME MP3 encoder
(LGPL) and libopus (BSD). When a build of Music Take-Out includes FFmpeg, it
includes FFmpeg's license texts and says where FFmpeg's source can be had.
