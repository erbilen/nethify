<p align="center">
  <img src="assets/nethify_logo_512.png" width="104" alt="Nethify logo">
</p>

<h1 align="center">Nethify</h1>

<p align="center">
  <strong>English</strong>
  &nbsp;·&nbsp;
  <a href="README_TR.md">Türkçe</a>
</p>

<p align="center">
  <strong>A Spotify client for Windows, written in Rust. Songs are played by Soloist, Spotify's official player.</strong>
</p>

<p align="center">
  <a href="https://github.com/erbilen/nethify/releases/latest"><img src="https://img.shields.io/badge/release-1.0.1-F01A2D?style=flat-square" alt="Release 1.0.1"></a>
  <img src="https://img.shields.io/badge/platform-Windows-5A67D8?style=flat-square" alt="Platform: Windows">
  <img src="https://img.shields.io/badge/Rust-2021-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2EA44F?style=flat-square" alt="MIT license"></a>
</p>

<p align="center">
  <a href="#download"><strong>Download</strong></a>
  &nbsp;·&nbsp;
  <a href="#features">Features</a>
  &nbsp;·&nbsp;
  <a href="#soloist-key">Soloist key</a>
  &nbsp;·&nbsp;
  <a href="#creators">Creators</a>
</p>

<p align="center">
  <img src="docs/screenshots/ana-sayfa.jpg" alt="Nethify home page" width="100%">
</p>

Nethify is not affiliated with Spotify AB. You need Spotify Premium and a Soloist key of your own.
It does not download songs or get around ads or Premium limits.

## Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/sanatci.jpg" alt="Artist page">
      <br>
      <sub><b>Artist pages</b>: popular songs, albums and singles</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/temalar.jpg" alt="Themes page">
      <br>
      <sub><b>Themes</b>: three looks and color themes</sub>
    </td>
  </tr>
</table>

## Download

<table align="center">
  <tr>
    <td align="center" valign="top" width="50%">
      <br>
      <img src="docs/downloads/windows.svg" width="60" alt=""><br>
      <strong>Setup</strong><br>
      <sub>Windows x64 · <code>Nethify-…-Kurulum.exe</code></sub><br><br>
      <a href="https://github.com/erbilen/nethify/releases/latest"><img src="docs/downloads/download-red.svg" width="154" alt="Download the installer"></a>
      <br><br>
      <sub>Installs the app and adds a shortcut</sub>
    </td>
    <td align="center" valign="top" width="50%">
      <br>
      <img src="docs/downloads/windows.svg" width="60" alt=""><br>
      <strong>Portable</strong><br>
      <sub>Windows x64 · <code>Nethify.exe</code></sub><br><br>
      <a href="https://github.com/erbilen/nethify/releases/latest/download/Nethify.exe"><img src="docs/downloads/download-red.svg" width="154" alt="Download the portable version"></a>
      <br><br>
      <sub>Put it in a writable folder and open it</sub>
    </td>
  </tr>
</table>

## Features

- Sort the songs of your own playlists by dragging them
- See who added each song to a shared playlist
- Mix several playlists into one queue, each with its own share
- A side panel with what the people you follow are listening to
- Lower the music while another program makes sound
- Like the song from the taskbar preview
- Three looks: Spotify, Liquid Glass and Apple Music, with color themes and a background picture on top
- Lyrics, a mini player, a sleep timer and local files
- Updates with a checked signature

## Soloist key

1. Open Nethify and sign in with your Spotify account. If Soloist is missing, it is downloaded from Spotify.
2. Create a key on the Soloist API Key page of [Spotify for Developers](https://developer.spotify.com/dashboard)
   ([Spotify's guide](https://developer.spotify.com/documentation/soloist/concepts/authentication)).
3. Close Nethify, run this command in PowerShell and paste the key when asked:

   ```powershell
   & "$env:LOCALAPPDATA\nethify\soloist\program\soloist.exe" setup-api-key --data-dir "$env:LOCALAPPDATA\nethify\soloist\veri"
   ```

4. Open Nethify again.

The key is yours alone. Do not share it.

## Limitations

- The equalizer and pitch do not affect Spotify songs, only local files.
- Each version of Soloist works for 90 days. Nethify downloads a new one when it expires.

## Building from source

You need Rust 1.90 or newer.

```sh
cargo build --release -p nethify
```

The result is `target/release/Nethify.exe`.

## Creators

<table align="center">
  <tr>
    <td align="center" width="50%">
      <a href="https://github.com/erbilen"><img src="https://github.com/erbilen.png?size=160" width="80" alt=""><br><strong>erbilen</strong></a>
    </td>
    <td align="center" width="50%">
      <a href="https://github.com/reawendev"><img src="https://github.com/reawendev.png?size=160" width="80" alt=""><br><strong>reawendev</strong></a>
    </td>
  </tr>
</table>

## License

[MIT](LICENSE). Soloist is not covered by it, it is Spotify's own program.

Spotify is a trademark of Spotify AB.
