# Looking up CDs with a CDDB server

[日本語](cddb-ja.md)

By default, Music Take-Out looks up CD song titles and covers only on
[MusicBrainz](https://musicbrainz.org) and the
[Cover Art Archive](https://coverartarchive.org).

If you import CDs that are not on MusicBrainz, you can configure the URL of a
CDDB (freedb) compatible server (`cddb.cgi`) as a fallback. No CDDB server is
configured by default.

## How it works

- Music Take-Out queries your configured CDDB server only when MusicBrainz has
  no exact Disc ID match for the CD (or when **Look up titles on MusicBrainz**
  is turned off).
- A CDDB server provides the album title, artist, track titles, year and
  genre. It does not provide cover art.
- A CDDB disc ID is short, so different CDs can share one. Check the track
  titles before you import. Titles from a CDDB server are never applied to
  songs already in your library without your confirmation, and in continuous
  import the CD is marked **Needs review**.
- Responses encoded in UTF-8 (protocol level 6) as well as legacy encodings
  such as Shift_JIS are detected and decoded automatically.

## Things to note

- Music Take-Out connects directly to the server URL you specify, which is
  operated by a third party or volunteers. Check the terms and guidelines of
  the server you choose.
- It sends only the CD's CDDB disc ID, track count, track start frame offsets,
  total disc length in seconds, and an anonymous client greeting
  (`anonymous localhost MusicTakeOut` with the app version). No email address
  or personal information is sent, though as with any web request the server
  sees your IP address.
- Connections to `http://` URLs are not encrypted.
- Volunteer-run servers may occasionally be unavailable due to maintenance or
  network conditions.

## Examples of public CDDB servers

The following public servers accept `cddb.cgi` requests (they are independent
services, not operated or guaranteed by Music Take-Out or Capitata):

- **gnudb** (public archive continuing the former freedb.org database)
  ```text
  http://gnudb.gnudb.org:80/~cddb/cddb.cgi
  ```
- **freedb Nihongo** (volunteer-run server focused on Japanese releases)
  ```text
  http://freedbtest.dyndns.org:80/~cddb/cddb.cgi
  ```

## Setup

1. Copy the `cddb.cgi` URL (`http://` or `https://`) of the CDDB server you
   want to use.
2. In Music Take-Out, open **Settings** › **CD import** › **CDDB server** (or
   click **Use a CDDB server…** on the CD import screen when a CD is not
   found).
3. Paste the URL and click **Save**.

To stop using the server, clear the URL field and save (or click **Off** in
Settings).
