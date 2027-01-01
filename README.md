# LiteTune

A free, open source music player for Windows. LiteTune plays music files from
your own folders. It needs no account and no internet connection. It is built
to run well on old and low end PCs: small download, low memory use, simple
interface, dark theme.

## What it does

- Add one or more music folders and scan them for `mp3`, `flac`, `wav`, `ogg`
  and `m4a` files.
- Browse your library by tracks, albums and artists. Search and sort.
- Play music with play, pause, next, previous, seek, shuffle and repeat
  (off, all, one).
- Queue with "Play next" and "Add to queue".
- Create, rename, delete and edit playlists.
- Import playlists from Spotify export files (see below).
- Autoplay: keep playing after the queue ends (see below).
- Search YouTube Music and stream the audio directly in the app (see below).
  No login and no account. yt-dlp is optional as a fallback.
- Volume control and keyboard media keys (play/pause, next, previous, stop).
- Now playing bar with album art, title, artist and album.
- Reads basic tags: title, artist, album, genre, track number, year, duration
  and cover art.

## Import from Spotify

LiteTune can read a Spotify library export file and turn it into playlists.
It does **not** log in to Spotify, does **not** use API keys, does **not**
make network calls and does **not** stream music. The file you pick is the
only source.

How to use it:

1. Get a file from one of these sources:
   - **Exportify**: export a Spotify playlist as CSV. The file name becomes
     the playlist name.
   - **Spotify data request**: download your data from Spotify and use
     `Playlist1.json` (one playlist per entry inside the file) or a
     `StreamingHistory_music_*.json` file.
2. Open the **Playlists** tab and click **Import from Spotify**.
3. Pick the CSV or JSON file.

LiteTune reads track name, artist and album from the file. It matches each
row to a local track by fuzzy title and artist (ignores case, punctuation and
tags like "(feat. ...)" or "- Remastered"). Matches go into a new playlist
named after the Spotify playlist (or after the file name).

Rows that do not match any local track go into the **Missing from Spotify
import** list. Click that button on the Playlists screen to view the list,
copy it, or clear it.

## Autoplay

Turn on **Autoplay** next to Shuffle and Repeat in the bottom bar. The setting
is saved with your other preferences.

When the queue ends, LiteTune adds more tracks that fit the last played track:

1. Same artist.
2. Same album.
3. Same genre.
4. The rest of the library, shuffled.

The last played track and the last 20 played tracks are skipped while other
tracks exist. Autoplay only compares tags (artist, album, genre). It does not
analyse audio, does not write tags and does not use the network.

Note: with Repeat set to All, the queue never ends, so Autoplay waits until
you turn Repeat off.

## Search YouTube Music

The **Search** tab finds songs on YouTube Music and plays the audio in
LiteTune. The online tracks use the same queue, volume, seek and
next/previous controls as local tracks. You can mix local and online tracks in
one queue.

LiteTune streams the audio directly from YouTube Music along the same path the
YouTube Music web app uses. It asks for a song list (songs only, no album
uploads or long mixes), then asks for a direct audio stream and plays it over
HTTP. Playback starts in about a second, and seeking works because LiteTune
asks the audio server for the new byte range. No login, no cookies and no
account are used.

This feature is **unofficial**: it is not connected to YouTube or Google, and
it can stop working when YouTube changes. LiteTune does not download video,
only audio.

**yt-dlp is optional.** It is a free tool that can also search YouTube and
download audio. LiteTune uses it only as a fallback: as a search fallback when
the direct YouTube Music search fails, and as a download fallback when the
direct audio stream fails. If the fallback download works, the audio file is
saved in `%LOCALAPPDATA%\LiteTune\cache`. The folder is kept under 500 MB; the
oldest files are deleted first.

Optional setup for the fallback:

1. Download `yt-dlp.exe` from https://github.com/yt-dlp/yt-dlp/releases
2. Put it next to `litetune.exe`, or set the path in **Search** >
   **yt-dlp settings**.
3. LiteTune looks for yt-dlp in this order: the path in settings, then next to
   `litetune.exe`, then on `PATH`.

Note: newer yt-dlp versions want a JavaScript runtime such as Deno for some
YouTube formats. LiteTune asks yt-dlp for clients that give direct audio
without a JavaScript runtime, so Deno is not needed. If yt-dlp still fails,
LiteTune shows the full yt-dlp error text.

How to use it:

1. Open the **Search** tab.
2. Type a song or artist and press **Search** (or click Search).
3. Double-click a result to play it, or click **Add to queue**.

If a search or a play fails, LiteTune shows one plain line and the full error
text in the Search tab. The message stays there until you click it away or
start another search. The app keeps running. The last 20 played tracks rule
and autoplay only apply to local tracks: autoplay does not start after an
online track.

## Screenshots

_Screenshots will be added here._

## Download

Get `litetune-windows-x64.zip` from the [Releases](../../releases) page. Unzip
it and run `litetune.exe`. No installer is needed.

Requires Windows 10 or newer, 64-bit.

## Build

Install [Rust](https://rustup.rs) (stable), then:

```
cargo build --release --target x86_64-pc-windows-msvc
```

The exe is at `target\x86_64-pc-windows-msvc\release\litetune.exe`.

To run the tests of the core logic:

```
cargo test -p litetune-core
```

The GitHub Actions workflow `.github/workflows/build.yml` builds the Windows
zip on every push and attaches it to a release when you push a tag like
`v0.1.0`.

## Run

Double-click `litetune.exe`. Click "Add folder" and choose a folder with music.
LiteTune saves its library data in `%APPDATA%\LiteTune\library.json`.

## Tech

- Rust with `eframe`/`egui` for the interface (no web view).
- `rodio` and `symphonia` for audio decoding and playback.
- `lofty` for reading tags and cover art.
- `global-hotkey` for media keys.
- `minreq` (small HTTP client, Windows TLS through `native-tls`) for direct
  YouTube Music search and audio streaming with HTTP Range requests.
- `yt-dlp` (external program, not bundled, optional) as a search and download
  fallback.

## License

MIT. See [LICENSE](LICENSE).
