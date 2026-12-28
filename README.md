<p align="center"><img src="assets/nethify_logo_512.png" width="96" alt="Nethify"></p>

# Nethify

[English](README.md) · [Türkçe](README_TR.md)

Nethify is a Windows Spotify client written in Rust. It includes its own player and the Apple Music theme.

[Download for Windows x64](https://github.com/erbilen/nethify/releases/latest) · Choose **Setup** or **Kurulum** to install, or the standalone EXE for portable use.

![Home in Nethify](docs/screenshots/ana-sayfa.jpg)

![Yeat artist page](docs/screenshots/sanatci.jpg)

To share activity under the Nethify name, set `NETHIFY_DISCORD_CLIENT_ID` to your Nethify Discord application ID at build time or runtime. Spotify integration uses its own activity settings.

## Listening and playlists

- Open a playlist menu in your library and choose the playlist mixer. Pick at least two lists. The three shares have weights of 1, 2 and 4. The queue holds up to 500 unique tracks.
- In settings, choose which Windows apps should lower the music volume. The volume returns when they go quiet.
- In your own playlists, clear the search field, select custom order and drag one or more tracks.
- Check **Added by** on shared playlists. In narrow windows, click the member icon.
- Choose from six app icons in Appearance.

![Themes](docs/screenshots/temalar.jpg)

## Updates and local builds

After sign-in, Windows checks [GitHub Releases](https://github.com/erbilen/nethify/releases) at startup and every 15 minutes. A required update downloads automatically. Select **Update & Restart** to apply it after SHA-256 verification. If the check fails, you can keep listening. Settings are shared with existing installations in `%LOCALAPPDATA%\nethify`.

![Required update and Apple Music profile badge (preview)](docs/screenshots/required-update.png)

Use stable Rust with the MSVC toolchain and Visual Studio C++ Build Tools.

```powershell
cargo test --locked -p nethify
cargo build --release --locked -p nethify
./scripts/package-windows.ps1
```

The portable and setup files are in `dist/windows`. Each successful push build on `ana` publishes a new Windows release. See the [workflow](.github/workflows/release.yml).

[MIT license](LICENSE) · [Third-party playback resources, CC BY-NC-SA 4.0](crates/nethify-core/src/playplay/data/NOTICE.md) · [Reading data](crates/nethify-core/src/readings/data/NOTICE.md)
