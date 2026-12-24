<p align="center">
  <img src="assets/branding/dhakaflix-logo.png" alt="DhakaFlix logo" width="128" height="128">
</p>

<h1 align="center">DhakaFlix</h1>

<p align="center">
  Desktop client for the DhakaFlix BDIX library, written in Rust.<br>
  Browse films, series and anime, then play them in a player powered by VLC.
</p>

<p align="center">
  <a href="https://github.com/nexverse404/DhakaFlix/blob/main/LICENSE">
    <img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-ff5b3d?style=flat-square" alt="GPL-3.0-or-later">
  </a>
  <a href="https://github.com/nexverse404/DhakaFlix">
    <img src="https://img.shields.io/badge/platform-Windows%20%2F%20Linux%20%2F%20macOS-0a0e0c?style=flat-square" alt="Windows, Linux and macOS">
  </a>
  <a href="https://github.com/nexverse404/DhakaFlix">
    <img src="https://img.shields.io/badge/rust-1.95%2B-d93c22?style=flat-square" alt="Rust 1.95 or newer">
  </a>
  <a href="https://github.com/nexverse404/DhakaFlix">
    <img src="https://img.shields.io/badge/playback-LibVLC%203.0.24-1f0b06?style=flat-square" alt="LibVLC 3.0.24">
  </a>
</p>

<p align="center">
  <a href="https://nexverse404.github.io/DhakaFlix">Showcase site</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/nexverse404/DhakaFlix">GitHub</a>
  &nbsp;·&nbsp;
  <a href="https://nexverse404.github.io/DhakaFlix#donate">Support the project</a>
</p>

---

## Preview

Screenshots from a running build.

<p align="center">
  <img src="docs/screenshots/01-home.png" alt="DhakaFlix home screen" width="860">
</p>
<p align="center"><em>Home: featured title, continue watching row, server status.</em></p>

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/02-anime.png" alt="Anime category" width="420">
      <br><em>Anime category with poster grid and sort controls.</em>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/04-title.png" alt="Series page" width="420">
      <br><em>Series page with seasons and episodes.</em>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/05-player.png" alt="Player" width="420">
      <br><em>Player with seek bar, audio and subtitle controls.</em>
    </td>
    <td align="center" width="50%">
      <img src="assets/branding/dhakaflix-logo.png" alt="DhakaFlix logo" width="180">
      <br><em>Brand mark.</em>
    </td>
  </tr>
</table>

## What it does

DhakaFlix reads the DhakaFlix BDIX servers and turns their HTTP directory
listings into a browsable library. It ships with a snapshot of four known
servers, then discovers and refreshes more on its own. There is no account,
no cloud and no bundled video. Just plain HTTP on the BDIX subnet.

- **Server discovery.** Probes `172.16.50.1` to `172.16.50.254` in the
  background, remembers every answering DhakaFlix server in `servers.json`,
  and includes new ones in search, covers and refresh.
- **Library.** Bundled snapshot plus live scans of every discovered server.
  Covers are found per folder and loaded lazily over HTTP with a compressed
  disk cache capped at 128 MB.
- **Live refresh.** Crawls every known server's HTTP directory listings in
  parallel, rebuilds each server's titles and caches the result on disk.
- **Filename parsing.** Extracts quality, source, video and audio codecs,
  channels, languages, HDR, 3D, audio flags, seasons and episodes from many
  release patterns, including `S01E02`, `S01E02E03`, `1x02`, `Season 1
  Episode 4`, `Episode 12`, `- 04v2`, `Eps. 01-03` and folder names with
  years or embedded tags.
- **Built-in player.** LibVLC handles H.264, H.265/HEVC, MPEG-4, AV1, VP9,
  MKV, MP4, AVI, WebM and the codecs inside them. VLC decodes every frame and
  hands it to DhakaFlix through memory video callbacks, inside the same
  window.
- **Tracks and subtitles.** Choose audio and subtitle tracks, toggle
  subtitles, control font, size, colour, outline, shadow, height, opaque box,
  ASS restyling and timing delay. Subtitle style changes apply live.
- **Resume and next episode.** Resume films and episodes, track the last
  played episode per series and auto-play the next one.
- **Episode picker for long series.** Season tabs, episode search by number
  or name, 80-episode pages. The player opens on the right season and page and
  has a Jump to playing button.
- **Search and browse.** Instant local search, plus a server-side search that
  asks every BDIX server for newly added folders. Category pages with filters
  and sorting, favorites and recently opened titles.
- **Slow link warnings.** A sliding health window over server requests shows
  slow, unstable or unreachable states. Playback shows buffering progress and
  advice.
- **Audio output.** Choose the system default output device or a specific
  device in Settings. The list comes from VLC.
- **Cache controls.** In Settings: find servers again, refresh from all
  servers, rebuild the catalog from the bundled tree plus saved scans, clear
  the cover cache or delete saved scans.
- **Diagnostics.** `dhakaflix --diagnostics` checks whether libvlc loads and
  whether each BDIX server answers, without opening a window or needing
  OpenGL.
- **Adaptive networking.** Link health picks scanner workers, parallel cover
  downloads, cover texture sizes and VLC's network cache.
- **Windows installer.** NSIS Modern UI wizard, per-user install, no admin
  rights. Bundles `dhakaflix.exe`, the VLC runtime and the licence files.

## Requirements

- Rust 1.95 or newer, edition 2024.
- LibVLC 3.x at runtime on Linux and macOS, or the VLC runtime on Windows.
  The Windows setup installer bundles the runtime. The build itself does not
  need VLC headers.
- Network access to the BDIX subnet `172.16.50.1` to `172.16.50.254`.

Install LibVLC:

- Debian or Ubuntu: `sudo apt install vlc`
- Fedora: `sudo dnf install vlc`
- Arch Linux: `sudo pacman -S vlc`
- macOS: install VLC in Applications, or `brew install --cask vlc`
- Windows: use the DhakaFlix setup installer, or place `libvlc.dll`,
  `libvlccore.dll` and the `plugins` folder next to `dhakaflix.exe`, or set
  `DHAKAFLIX_VLC_LIB` to the full path of `libvlc.dll`.

DhakaFlix loads the library at runtime in this order: `DHAKAFLIX_VLC_LIB`,
libraries next to the executable, then the platform loader search path. When a
`plugins` folder sits next to the library, its path is passed to VLC. If
libvlc is missing, the player screen shows install instructions instead of
crashing.

## Build and run

```sh
cargo build --release
cargo run --release
```

On Linux you need the usual desktop build dependencies for eframe and winit
and OpenGL, plus a C compiler.

Run the checks at the end of a change:

```sh
cargo clippy --all-targets -- -D warnings
cargo test
```

Diagnostics:

```sh
cargo run --release -- --diagnostics
```

Exit code is 0 when libvlc loads and at least one server answers, 1 when
libvlc is missing and 2 when no server is reachable. On Windows the release
binary is a GUI app, so run the command from a terminal.

### Windows build and installer

Cross-build from Linux with the `x86_64-pc-windows-gnu` target, a
MinGW-w64 linker and NSIS 3. See `scripts/build-windows.sh`.

`DHAKAFLIX_VLC_DIR` is required and points to the extracted VLC 3.0.x win64
package, which must contain `libvlc.dll`, `libvlccore.dll` and `plugins/`.
`DHAKAFLIX_VLC_SHA256` can pin the expected `libvlc.dll` hash.

```sh
export MINGW_BIN=/path/to/mingw64/bin
export DHAKAFLIX_VLC_DIR=/path/to/vlc-3.0.24
scripts/build-windows.sh
```

The installer source is `installer/DhakaFlix.nsi`. The output is
`dist/windows/DhakaFlix-Setup-<version>-x64.exe`. It installs per user to
`%LOCALAPPDATA%\Programs\DhakaFlix`, copies the app, the VLC runtime, the
licence and notices, the font licence texts and the uninstaller, and adds
Start Menu and optional Desktop shortcuts. Silent install uses `/S`, and
`/D=folder` sets the install folder.

## Using DhakaFlix

The sidebar has Home, Search, Favorites, category pages, a library card with
link status and Refresh library, and Settings. There is no mirror picker. At
startup DhakaFlix probes `172.16.50.N`, remembers the answering servers and
adds new ones automatically. Every title stores the server that hosts its
category, and playback, covers and server search use that server.

Refresh library reads the directory listings of every known server over HTTP
with an adaptive number of workers split across the servers. A progress
dialog shows folders read and files found and can be cancelled. Each finished
server replaces its titles for the session and caches them in the data folder.

In Settings under Library and cache: Find servers probes the subnet again,
Refresh from servers crawls everything, Rebuild catalog reloads the bundled
tree plus saved scans, Clear cover cache empties the cover folder and Delete
saved scans resets the library to the bundled tree.

Search shows local results from the cached catalogue immediately. After a
short pause, DhakaFlix also sends the server's own search request to every
known server and lists additional folders under From the server. Clicking a
new folder fetches its listing once, adds it to the library and opens it. Raw
media file results are never played directly, only their parent folder is
used.

Cover cache stores images as compressed JPEG at about 80 percent quality,
downscaled to poster and backdrop size, under a 128 MB disk cap. The oldest
files are removed first. The cache can be cleared in Settings.

### Player shortcuts

| Key | Action |
| --- | --- |
| `Space` / `K` | Play or pause |
| `Left` / `J`, `Right` / `L` | Seek back / forward 10 s (`Shift` for 30 s) |
| `Up` / `Down` | Volume up / down |
| `M` | Mute |
| `S` | Cycle subtitles (off, first, ... , off) |
| `A` | Cycle audio tracks |
| `N` | Next episode |
| `F` / `F11` | Toggle fullscreen |
| `Esc` | Close panel, leave fullscreen, back to library |

Moving the pointer shows the top title bar and bottom controls: seek bar,
play or pause, plus and minus 10 seconds, next episode, mute and volume,
speed, audio, subtitles, episodes and fullscreen.

## Where data is stored

DhakaFlix keeps its files in a per-user data folder.

- Linux: `$XDG_DATA_HOME/dhakaflix` or `~/.local/share/dhakaflix`
- macOS: `~/Library/Application Support/DhakaFlix`
- Windows: `%APPDATA%\DhakaFlix`
- Override for testing or portable setups: `DHAKAFLIX_DATA_DIR=/path`

Contents: `settings.json` (preferences, favorites, progress), `servers.json`
(discovered server numbers), `server_N.json` (last successful live refresh),
`covers/` (compressed cover cache, capped at 128 MB) and `fonts/` (bundled
Manrope for libass).

## Project layout

```
assets/                 bundled snapshot, fonts and font licences
docs/                   showcase site for GitHub Pages
installer/DhakaFlix.nsi  NSIS installer and uninstaller script
src/main.rs             entry point and window setup
src/app.rs              application state, navigation, playback orchestration
src/theme.rs            palette, typography and egui style
src/icons.rs            vector icon set drawn with egui's painter
src/widgets.rs          custom controls, seek bar, poster fallback artwork
src/filename.rs         filename and folder parsing
src/catalog/            snapshot tree, directory index parser, organizer, model
src/net.rs              HTTP client, timeouts, size caps and link health
src/covers.rs           asynchronous cover downloads, resizing and cache
src/scanner.rs          parallel live server crawl
src/servers.rs          background discovery on 172.16.50.1-254
src/player/             dynamic LibVLC FFI, memory video surface, tracks
src/ui/                 Home, Browse and Search, Detail, Player, Settings
```

The bundled snapshot lives at `assets/catalog/dhakaflix_tree.txt.gz` and is
compiled into the binary. Server links in the catalogue are plain `http://`
addresses.

## Player design

The player does not shell out to `vlc` and does not open an external window.
It loads LibVLC dynamically and uses:

- `libvlc_new`, `libvlc_media_new_location` and media options for the stream
  URL, network cache, user agent, hardware decoding, language preferences and
  subtitle look;
- `libvlc_media_player_play`, `set_pause`, `set_time`, `set_rate`, volume and
  audio-device calls for the transport controls;
- `libvlc_video_set_callbacks` and `libvlc_video_set_format_callbacks` to
  receive every decoded frame as I420 planes. Two buffers swap in the display
  callback, then the newest planes are uploaded into three single-channel GL
  textures and drawn by an egui_glow paint callback with a small YUV to RGB
  shader. The shader uses BT.709 for HD content and BT.601 otherwise, with
  limited range. No CPU colour conversion or per-frame texture re-upload
  happens;
- track descriptions and media tracks for the audio and subtitle menus, plus
  `libvlc_media_get_stats` for lost-frame counts. State is polled once per
  interface frame, so widgets never call VLC.

VLC decodes with its own modules and plugins, including its FFmpeg-based
H.265/HEVC decoder, and falls back to software decoding when the GPU cannot
decode a codec. Hardware decoding uses `avcodec-hw=any` when the setting is on
and `none` when it is off. The network cache follows the link health profile.
The video surface keeps one set of textures for the whole session.

Subtitle font, colour, outline and box options are read by VLC when a file
opens, so changing them during playback reloads the stream at the same
position. Subtitle delay applies live. VLC's text renderer has no vertical
position option, so the position slider is saved but does not move subtitles.

## Notice

DhakaFlix is an unofficial frontend. It is not affiliated with the DhakaFlix
BDIX server at `172.16.50.0/24`. It does not host media files. It works only
on the BDIX private network. It is frontend software only and is not a target
for DMCA takedown of hosted files.

## Licence

DhakaFlix is free software. You can redistribute it and modify it under the
terms of the GNU General Public License, version 3 or later. See `LICENSE`
for the full text.

Third-party components and their licences are listed in
`THIRD_PARTY_NOTICES.md`. The Windows installer copies it as
`THIRD_PARTY_NOTICES.txt`, copies the VLC licence as `VLC-COPYING.txt` and
includes the font licence texts in `licenses\`.

This program is distributed in the hope that it will be useful, but without
any warranty, without even the implied warranty of merchantability or fitness
for a particular purpose.

Third-party components keep their own licences.

- VLC / LibVLC, FFmpeg and freetype are loaded at runtime, not linked at
  build time. See their licences (VLC and LibVLC: GPL-2.0-or-later or
  LGPL-2.1-or-later; FFmpeg: LGPL or GPL depending on build; freetype: FTL
  or GPL).
- egui, eframe, epaint and egui_glow: MIT or Apache-2.0.
- Bricolage Grotesque and Manrope: SIL Open Font License 1.1. Licence texts
  are in `assets/licenses/`.
- Other Rust crates: see `Cargo.lock` and each crate's licence.

## Credits

DhakaFlix is designed and built by
[nexverse404](https://github.com/nexverse404). The interface and engineering
direction follow the project's design, egui and Rust skill guides in
`.skills/`. The player integrates VLC through the documented LibVLC 3.0 C
API and its memory video callbacks.

On first open the app shows a credits dialog with links to the GitHub
repository and the donation page. The same links are in Settings under
Credits. The donation page at
`https://nexverse404.github.io/DhakaFlix#donate` is shown only when USDT,
USDC, BTC, LTC and ETH addresses are set in `docs/donate.js`.

## Support

If DhakaFlix saves you time, you can support development through the donation
page above. The page stays hidden until wallet addresses are configured, so
it never shows an empty or broken donate screen.
