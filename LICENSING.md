# Licensing

Music Take-Out is made by Capitata (https://capitata.dev). Different parts of
this repository come under different terms.

| Part | Terms | Where |
| --- | --- | --- |
| Source code, build scripts and documentation | Functional Source License 1.1, Apache 2.0 future license (FSL-1.1-ALv2) | `LICENSE.md` |
| Builds published by Capitata (the installer, MTO Link and MTO Link Retro) | The same terms as the source code; the third-party software in them keeps its own licenses | `LICENSE.md`, `THIRD_PARTY_NOTICES.md` |
| aoa-link and winusb-swap, the submodules in `third_party/` | Apache License 2.0 | `LICENSE` in each repository |
| Third-party software | The license of each | `THIRD_PARTY_NOTICES.md` |
| FFmpeg | Not part of this repository. Music Take-Out runs an LGPL build of FFmpeg (LGPL 3.0 or later) as a separate program; FFmpeg keeps its own license | `THIRD_PARTY_NOTICES.md` |
| Contributions from others | Their authors keep the copyright and license them to Capitata under the Contributor License Agreement; Capitata distributes them under the terms above | `CLA.md`, `CONTRIBUTORS.md` |

## The source code

The code is public so that people can read it, check what a program that
writes to their phones and players actually does, build it themselves and
learn from it. It is not open source yet: you may use, copy, change and share
it for anything except offering a competing commercial product or service.
Using it at work, studying it, and building your own copy for yourself are
all fine.

Each release becomes available under the Apache License 2.0 two years after
it is published. From then on, that release is ordinary open source.

The license covers no trademarks. The name Music Take-Out, its icons and logo,
and the Capitata name and logo identify our builds; please do not use them for
your own.

## Using Music Take-Out's code in your own program

Where the license allows you to use Music Take-Out's code, in part or in
whole:

- Keep the copyright notices, and include `LICENSE.md` (or a link to it) and
  the `NOTICE` file with your program.
- Credit Music Take-Out where your program credits the software it uses, such
  as its About screen or its third-party notices, for example: "Includes code
  from Music Take-Out by Capitata (https://github.com/Capitata-dev/MTO)".

Naming Music Take-Out this way is welcome and needs no permission. What needs
our permission is using the name Music Take-Out or the Music Take-Out or
Capitata logos as or in your program's name, icon or branding, or in a way
that suggests that we made or endorse it. Writing about Music Take-Out,
reviews, tutorials, screenshots and saying that something works with Music
Take-Out need no permission either. For anything else, ask us at
https://capitata.dev.

## Contributions

People who contribute to Music Take-Out keep the copyright in what they wrote
and license it to Capitata under the [Contributor License Agreement](CLA.md).
Capitata distributes it as part of Music Take-Out under the same terms as the
rest. Contributors are listed in `CONTRIBUTORS.md`.

## FFmpeg

Music Take-Out converts audio by running FFmpeg as a separate program. No
FFmpeg code is in this repository, and Music Take-Out does not link to it.
Only LGPL builds of FFmpeg are used and, when bundled, shipped; builds with
`--enable-gpl` or `--enable-nonfree` are not. When a build of Music Take-Out
includes FFmpeg, it includes the texts of the LGPL 3.0 and of the GPL 3.0, which
the LGPL 3.0 builds on, and says where FFmpeg's source can be had, as the LGPL
asks. That does not put FFmpeg or Music Take-Out under the GPL.
