# Privacy

Music Take-Out works entirely on your PC. It does not use the network: it has
no account, no telemetry and no update check, and it sends nothing about you
or your music anywhere. Online features (looking up tags and cover art) are
planned; they will be off until you turn them on, and this notice will say
what they send before they ship.

## What Music Take-Out keeps, and where

| Location | What is in it |
| --- | --- |
| `%LOCALAPPDATA%\MusicTakeOut\cache\transcode` | Songs converted for your players, so that they are not converted again. Each file is named by a hash of the original's path, size, date and the conversion; it holds the converted audio, its tags and its cover. Deleting the folder is safe: what is needed is converted again. |
| `.mto\device.json` on each player | A random ID for that player's storage, so that Music Take-Out recognizes it on any PC. Nothing about you or the PC. |
| `.mto\manifest.json` on each player | The songs Music Take-Out put on that player: where each is on the player, the path of the original inside your library folder (not the full path on your PC), its size and date, and how it was converted. It is how Music Take-Out knows which files it may replace, and that it must leave the rest alone. |
| `.mto\.nomedia` on each player | An empty file that asks Android's media scanner to skip the `.mto` folder. |

Music Take-Out reads your library folder and the players you point it to. It
writes only to the music folder you choose on a player, to `.mto` on that
player, and to the cache above. It never changes the songs in your library.

Anyone who has the player can read `.mto\manifest.json`, which lists the
songs Music Take-Out put there and the folder names they came from in your
library. Treat it like the songs on the player.

## Your controls

- `--dry-run` shows what a sync would do and writes nothing.
- Deleting `.mto` on a player makes Music Take-Out treat it as a new player.
  Without the record, it will no longer replace the songs it put there; it
  leaves them alone, like songs copied by hand.
- Deleting `%LOCALAPPDATA%\MusicTakeOut` removes everything Music Take-Out
  keeps on the PC.

## Other software

FFmpeg, which Music Take-Out runs to convert audio, runs on your PC and reads
only the song being converted. Windows, and the Windows Portable Devices
service that talks to MTP devices, have their own privacy terms.
