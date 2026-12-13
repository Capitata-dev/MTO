# Contributing to Music Take-Out

[日本語](CONTRIBUTING_JP.md)

## Reports and ideas

Issues are welcome. Each kind has its own form:

- **Player problem**: a phone or player that is not found, or that gets
  songs it cannot play or in the wrong place. Give its name and how it
  connects.
- **Bug**: anything else Music Take-Out did wrong.
- **Feature request**: something you would like Music Take-Out to do.

Issues are public. Remove anything private before you submit, such as song
lists you do not want to share. Report security problems privately, as in
[Security](SECURITY.md).

## Pull requests

Pull requests are welcome.

1. For anything larger than a fix, open an Issue first, so that we can agree
   on the change before you write it.
2. One topic per pull request.
3. Sign the [Contributor License Agreement](CLA.md): the CLA check asks for
   it on your first pull request.
4. `scripts\verify.ps1` passes, and new behaviour has a test.
5. A change that writes to players says which players it was tried on, and
   how they connect (MTP, USB storage or MTO Link).
6. The window and messages are in English and Japanese; follow the wording of
   the existing text.

Issues and pull request discussion may be in English or Japanese.

## Building and checking

See [Build](README.md#build). Run `scripts\verify.ps1` before every commit:
it checks formatting and lints, builds Music Take-Out, runs the tests and
checks the rules below.

## Rules

- **Never touch files Music Take-Out did not put there.** It overwrites,
  moves or deletes a file on a player only when `.mto/manifest.json` says
  Music Take-Out put it there. When unsure, skip the file and say so.
- **The library is read-only.** Nothing changes the user's original songs.
- **Write only where asked.** Only to the music folder chosen on a player,
  `.mto` on that player, and Music Take-Out's own folders on the PC; never to
  an internal drive.
- **No network** unless the user turned an online feature on.
- **No GPL code.** Dependencies are under licenses that allow commercial use
  and that FSL code may combine with (MIT, Apache 2.0, BSD and the like; LGPL
  only for a separate program, such as FFmpeg). Each is listed in
  `THIRD_PARTY_NOTICES.md`.
- **Usable as downloaded.** No component or service that needs a sign-up, a
  token or prior permission to use.
- **Lossy stays lossy once.** A lossy song is not converted to another lossy
  format when the player can play it.

## Code of Conduct

See [Code of Conduct](CODE_OF_CONDUCT.md).

## License

The source code is under the
[Functional Source License 1.1](LICENSE.md) (FSL-1.1-ALv2). See
[Licensing](LICENSING.md).
