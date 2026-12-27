# Privacy

Music Take-Out works on your PC. It has no account, no telemetry and no update
check. The network is used only to look up song titles and covers on
MusicBrainz and the Cover Art Archive, in the cases described below.

## Looking up a CD

When you import a CD (`mto cd info`, `mto cd rip`), Music Take-Out asks
MusicBrainz (https://musicbrainz.org) for the CD's song titles, and the Cover
Art Archive (https://coverartarchive.org) for its cover. It sends:

- to MusicBrainz, the CD's disc ID and table of contents: the number of
  tracks and where each starts on the disc. This describes the pressing of
  the CD, not you, and is the same for everyone who has that CD;
- to the Cover Art Archive, the ID of the release that MusicBrainz found;
- to both, the name `MusicTakeOut`, its version and the address of this
  repository, which their rules ask every program to send.

Like any website, both services see your IP address. Their privacy terms are
at https://metabrainz.org/privacy. `--no-lookup` imports without looking
anything up; the songs are then named by track number.

If you set a CDDB server URL in Settings (none is set by default), Music
Take-Out also queries that server when MusicBrainz has no exact match for a
CD. It sends the CD's CDDB disc ID, track offsets, total length in seconds,
the User-Agent above and the greeting `anonymous localhost MusicTakeOut` with
its version. A server reached over `http://` uses an unencrypted connection,
and is governed by its operator's own terms.

## Searching by album title

In these cases Music Take-Out searches MusicBrainz by words, and asks the
Cover Art Archive for the covers of the releases it finds:

- **Songs added to the library.** When songs appear in your library folder
  that lack a title, album or cover, Music Take-Out searches with their album
  title (or the folder's name) and artist, and compares the number and length
  of the songs. Songs imported from a CD without titles are looked up again by
  a disc ID made from the length of their files. This is the setting "Look up
  new songs", which is on at first; turn it off and nothing is sent for them.
- **"Look up on MusicBrainz"** in an album's info, and **"Search…"** for a CD
  that was not found. Music Take-Out searches with the words in the search
  box. Nothing is sent for these until you use them.

It sends those words, the release IDs and the name, version and address
described above; nothing else about your files.

## What Music Take-Out keeps, and where

| Location | What is in it |
| --- | --- |
| `%LOCALAPPDATA%\MusicTakeOut\cache\transcode` | Songs converted for your players, so that they are not converted again. Each file is named by a hash of the original's path, size, date and the conversion; it holds the converted audio, its tags and its cover. Deleting the folder is safe: what is needed is converted again. |
| `.mto\device.json` on each player | A random ID for that player's storage, so that Music Take-Out recognizes it on any PC. Nothing about you or the PC. |
| `.mto\manifest.json` on each player | The songs Music Take-Out put on that player: where each is on the player, the path of the original inside your library folder (not the full path on your PC), its size and date, and how it was converted. It is how Music Take-Out knows which files it may replace, and that it must leave the rest alone. |
| `%LOCALAPPDATA%\MusicTakeOut\manifests` | A copy of each player's `.mto\manifest.json`, named by the player's ID. A phone shown through Windows Phone Link does not let the PC read `.mto`, so a sync over Phone Link uses this copy, and the next USB sync writes it back to the phone. |
| `.mto\.nomedia` on each player | An empty file that asks Android's media scanner to skip the `.mto` folder. |
| `%LOCALAPPDATA%\MusicTakeOut\settings.json` | Your settings: the library folder, your players and their settings, and for phones with MTO Link, their USB serial numbers and pairing keys, and a random ID for this PC. |
| Other files in `%LOCALAPPDATA%\MusicTakeOut` | Your playlists, an index of your library so that it opens quickly, and album covers, as found in your songs or chosen by you. |

## MTO Link

MTO Link has no network permission: it cannot reach the internet. It talks
only to the PC at the other end of the USB cable, and only after the two have
checked each other with the key made when you paired them. On the phone it
keeps:

- the pairing key for each PC, with the PC's random ID;
- the name of the PC it last synced with, a summary of that sync (when, how
  many songs and which albums), and your settings;
- the player marker and record that would be in `.mto` on other players
  (`.mto\device.json` and `.mto\manifest.json`, above), in the app's own
  storage, where no other app can read them;
- the songs, in `Music/`, where any music app can play them.

Uninstalling MTO Link removes everything above except the songs. Android
asks before MTO Link replaces or deletes a song that another app put on the
phone.

Music Take-Out reads your library folder and the players you point it to. It
writes only to the music folder you choose on a player, to `.mto` on that
player, to the cache and the copies above, and to your library folder when
you import a CD or drop songs on the window (new files), or when you change
an album's info, rename or move songs, or delete them (to the Recycle Bin).
It changes the songs in your library only when you do one of these, and asks
first before anything that cannot be undone.

Anyone who has the player can read `.mto\manifest.json`, which lists the
songs Music Take-Out put there and the folder names they came from in your
library. Treat it like the songs on the player.

Over Phone Link, Music Take-Out cannot delete files on the phone. A file it
replaces is moved to the phone's recycle bin (`Recycle bin - Connected
device`), which the phone empties after 30 days. Windows also keeps a copy of
every file sent over Phone Link under `%USERPROFILE%\CrossDevice`.

## Your controls

- `--dry-run` shows what a sync would do and writes nothing.
- Deleting `.mto` on a player makes Music Take-Out treat it as a new player.
  Without the record, it will no longer replace the songs it put there; it
  leaves them alone, like songs copied by hand.
- Deleting `%LOCALAPPDATA%\MusicTakeOut` removes everything Music Take-Out
  keeps on the PC.
- Uninstalling Music Take-Out deletes what it keeps in
  `%LOCALAPPDATA%\MusicTakeOut`, and leaves other files you put there and your
  songs. Unless you clear the option, the uninstaller first copies your
  settings, playlists, the record of your songs and albums (`identity.json`),
  the copies of the players' records and the covers you chose to
  `Documents\Music Take-Out`. The copied settings include your phones' pairing
  keys.

## Other software

FFmpeg, which Music Take-Out runs to convert audio, runs on your PC and reads
only the song being converted. Windows, and the Windows Portable Devices
service that talks to MTP devices, have their own privacy terms.
