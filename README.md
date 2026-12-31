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
- Volume control and keyboard media keys (play/pause, next, previous, stop).
- Now playing bar with album art, title, artist and album.
- Reads basic tags: title, artist, album, track number, year, duration and
  cover art.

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

## License

MIT. See [LICENSE](LICENSE).
