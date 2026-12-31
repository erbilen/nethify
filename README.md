<p align="center"><img src="assets/nethify_logo_512.png" width="112" alt="Nethify"></p>
<h1 align="center">Nethify</h1>
<p align="center">A fast Spotify client for Windows, written in Rust, with its own player.</p>
<p align="center">
  <a href="https://github.com/erbilen/nethify/releases/latest"><b>Download for Windows x64</b></a> ·
  <a href="#features">Features</a> ·
  <a href="#build-it-yourself">Build</a> ·
  <a href="README_TR.md">Türkçe</a>
</p>

<img src="docs/screenshots/sanatci.jpg" alt="Yeat's artist page in Nethify">

## Live wallpaper

The cover and the lyrics of the song move behind your desktop icons at 60, 90, 120 or unlimited frames per second. Show the cover, the lyrics, a turning record or only light, let it move with the beat, add a clock and pick the monitor. Turn it on in **Themes → Appearance → Live wallpaper**.

<img src="docs/screenshots/duvar-kagidi.webp" width="100%" alt="Live wallpaper with the cover and lyrics of Diseasë">

<details>
<summary><b>▶ Watch with sound</b></summary>
<br>

https://github.com/user-attachments/assets/465129a2-dd7d-42f6-8ab9-d14e27b7b792

</details>

## Lyrics in full screen

Lyrics fill word by word as they are sung. Press <kbd>L</kbd> for the panel and <kbd>F11</kbd> for the full screen.

<img src="docs/screenshots/sozler.jpg" alt="Lyrics in full screen">

## Themes

Three looks: **Spotify**, **Liquid Glass** and **Apple Music**. Add one of 15 color themes or make your own, or let the window take its colors from the music.

<img src="docs/screenshots/temalar.jpg" alt="Gallery of themes">

## Your library

| Home | Playlist |
| --- | --- |
| <img src="docs/screenshots/ana-sayfa.jpg" alt="Home"> | <img src="docs/screenshots/calma-listesi.jpg" alt="A playlist"> |

## Features

**Sound**
- Streams in Ogg Vorbis and lossless FLAC, up to 24-bit/44.1 kHz if your account has it. Plays local files too.
- Equalizer with 6 or 12 bands, 22 presets and effects such as Lo-Fi, Reverb and Underwater.
- Change the key and the tempo of one song or of all songs.
- Lower the music while chosen apps play sound (Windows).

**Playlists**
- **Mix** lets the songs of a playlist flow into each other on the beat.
- The playlist mixer joins two or more lists into a queue of up to 500 different songs.
- Drag songs into your own order, and see who added what on shared lists.

**On your desktop**
- Ambient screen: the clock, the cover and the lyrics when the computer is idle.
- Dynamic Island: a small card at the top of the screen when the song changes, in five styles, with a pixel cat or dog if you like.
- Ambilight: the edges of the window glow in the colors of the cover.
- Mini player, seven app icons and shortcuts that work in other windows.

**More**
- Spotify Connect (beta), to move playback between your devices.
- Spotify DJ for Premium accounts that have it.
- Discord status, as Nethify or as Spotify.
- Game profiles: a playlist, a volume and an equalizer that start with your game (Windows).
- OBS overlay: add the address from **Settings** as a Browser source.
- 39 languages.

**Required updates**
- Looks for a new release at startup and every 15 minutes.
- Downloads the update by itself and shows the progress in the app.
- Checks the file with SHA-256 before it can be installed.
- **Update & Restart** installs it and opens Nethify again.
- If the check for updates fails, you can keep listening.

## Install

Get the [latest release](https://github.com/erbilen/nethify/releases/latest). Choose the **Setup** file to install, or the other EXE for portable use. Then sign in with your Spotify account.

Settings are in `%LOCALAPPDATA%\nethify`.

<details>
<summary><b>Open Spotify profile links in Nethify</b></summary>

Paste a profile link into the search field, or use a `nethify://user/…` link from a profile's menu. To send `open.spotify.com/user/…` links from your browser to Nethify, load the [Nethify Profile Links extension](browser/profile-links): open `chrome://extensions` or `edge://extensions`, turn on developer mode, choose **Load unpacked** and pick the folder `browser/profile-links`.

</details>

## Build it yourself

Use stable Rust with the MSVC toolchain and Visual Studio C++ Build Tools.

```powershell
cargo test --locked -p nethify
cargo build --release --locked -p nethify
./scripts/package-windows.ps1
```

The portable and setup files are in `dist/windows`. For a Discord status under the name Nethify, set `NETHIFY_DISCORD_CLIENT_ID` to the ID of your Discord application at build time or runtime. Each successful push to `ana` publishes a new Windows release, see the [workflow](.github/workflows/release.yml).

See [CONTRIBUTING.md](CONTRIBUTING.md) to help, and [themes/AGENTS.md](themes/AGENTS.md) to make a theme.

## License

[MIT](LICENSE) · [Third-party playback resources, CC BY-NC-SA 4.0](crates/nethify-core/src/playplay/data/NOTICE.md) · [Reading data](crates/nethify-core/src/readings/data/NOTICE.md)

Nethify is not made or endorsed by Spotify. The music, covers and lyrics in the pictures and videos belong to their owners.
