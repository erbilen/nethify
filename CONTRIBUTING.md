# Contributing to Nethify

[English](#english) · [Türkçe](#türkçe)

## English

Found a bug or have an idea? Open an [issue](https://github.com/erbilen/nethify/issues). To change the code, send a pull request.

You need Windows and Rust 1.90 or newer.

```sh
cargo build --release -p nethify
cargo test -p nethify
```

The tests need no Spotify account, network or sound card.

| Folder | Contents |
| --- | --- |
| `crates/nethify` | The app: window, pages, settings, Soloist, setup and updates |
| `crates/nethify-player` | Queue and playback |
| `crates/nethify-audio` | Decoding, output and effects for local files |
| `crates/nethify-core` | Sign-in and Spotify requests |
| `crates/nethify-proto` | Spotify message definitions |
| `vendor/rust-glass` | UI library |
| `themes` | Color themes |

- Add a test for a bug you fix.
- New text in the app needs a translation in every file of `crates/nethify/src/i18n`.
- Never put your Soloist key, tokens or account name into an issue, a log or the code.
- Downloading songs, and getting around ads, Premium or copy protection, will not be accepted.

## Türkçe

Hata mı buldun, fikrin mi var? Bir [issue](https://github.com/erbilen/nethify/issues) aç. Kodu değiştirmek için pull request gönder.

Windows ve Rust 1.90 ya da yenisi gerekir. Derleme ve test komutları yukarıdakilerle aynıdır. Testler Spotify hesabı, internet ya da ses kartı istemez.

- Düzelttiğin hata için bir test ekle.
- Uygulamaya eklediğin yazının `crates/nethify/src/i18n` içindeki her dosyada çevirisi olmalı.
- Soloist anahtarını, giriş bilgilerini ya da hesap adını issue'ya, kayda ya da koda yazma.
- Şarkı indiren, reklamı, Premium engelini ya da şarkı korumasını aşan değişiklikler kabul edilmez.
