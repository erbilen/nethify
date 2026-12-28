<p align="center">
  <img src="assets/nethify_logo_512.png" width="104" alt="Nethify logosu">
</p>

<h1 align="center">Nethify</h1>

<p align="center">
  <a href="README.md">English</a>
  &nbsp;·&nbsp;
  <strong>Türkçe</strong>
</p>

<p align="center">
  <strong>Rust ile yazılmış, Windows için Spotify istemcisi. Şarkıları Spotify'ın resmî çalıcısı Soloist çalar.</strong>
</p>

<p align="center">
  <a href="https://github.com/erbilen/nethify/releases/latest"><img src="https://img.shields.io/badge/s%C3%BCr%C3%BCm-1.1.0-F01A2D?style=flat-square" alt="Sürüm 1.1.0"></a>
  <img src="https://img.shields.io/badge/platform-Windows-5A67D8?style=flat-square" alt="Platform: Windows">
  <img src="https://img.shields.io/badge/Rust-2021-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021">
  <a href="LICENSE"><img src="https://img.shields.io/badge/lisans-MIT-2EA44F?style=flat-square" alt="MIT lisansı"></a>
</p>

<p align="center">
  <a href="#indir"><strong>İndir</strong></a>
  &nbsp;·&nbsp;
  <a href="#özellikler">Özellikler</a>
  &nbsp;·&nbsp;
  <a href="#soloist-anahtarı">Soloist anahtarı</a>
  &nbsp;·&nbsp;
  <a href="#yapımcılar">Yapımcılar</a>
</p>

<p align="center">
  <img src="docs/screenshots/tr/ana-sayfa.jpg" alt="Nethify ana sayfası" width="100%">
</p>

Nethify'ın Spotify AB ile ilgisi yoktur. Spotify Premium ve kendi Soloist anahtarın gerekir.
Şarkı indirmez, reklam ya da Premium engelini aşmaz.

## Ekran görüntüleri

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/tr/sanatci.jpg" alt="Sanatçı sayfası">
      <br>
      <sub><b>Sanatçı sayfaları</b>: popüler şarkılar, albümler ve single'lar</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/tr/temalar.jpg" alt="Temalar sayfası">
      <br>
      <sub><b>Temalar</b>: üç görünüm ve renk temaları</sub>
    </td>
  </tr>
</table>

<a name="indir"></a>

## İndir

<table align="center">
  <tr>
    <td align="center" valign="top" width="50%">
      <br>
      <img src="docs/downloads/windows.svg" width="60" alt=""><br>
      <strong>Kurulum</strong><br>
      <sub>Windows x64 · <code>Nethify-…-Kurulum.exe</code></sub><br><br>
      <a href="https://github.com/erbilen/nethify/releases/latest"><img src="docs/downloads/indir.svg" width="154" alt="Kurulum dosyasını indir"></a>
      <br><br>
      <sub>Bilgisayara kurar, kısayol ekler</sub>
    </td>
    <td align="center" valign="top" width="50%">
      <br>
      <img src="docs/downloads/windows.svg" width="60" alt=""><br>
      <strong>Kurulumsuz</strong><br>
      <sub>Windows x64 · <code>Nethify.exe</code></sub><br><br>
      <a href="https://github.com/erbilen/nethify/releases/latest/download/Nethify.exe"><img src="docs/downloads/indir.svg" width="154" alt="Kurulumsuz sürümü indir"></a>
      <br><br>
      <sub>Yazılabilen bir klasöre koyup aç</sub>
    </td>
  </tr>
</table>

## Özellikler

- Kendi listelerinde şarkıları sürükleyerek sıralama
- Ortak listelerde şarkıyı kimin eklediğini görme
- Birkaç listeyi paylara göre karıştırıp çalma
- Takip ettiğin kişilerin ne dinlediğini gösteren yan panel
- Başka bir programdan ses gelince müziği kısma
- Görev çubuğundaki önizlemeden şarkı beğenme
- Üç görünüm: Spotify, Liquid Glass ve Apple Music. Üstüne renk temaları ve arka plan resmi
- Şarkı sözleri, mini oynatıcı, uyku zamanlayıcısı ve yerel dosyalar
- İmzası denetlenen güncellemeler

## Soloist anahtarı

Spotify her dinleyiciden kendi anahtarını ister. Nethify ilk açılışta bunu bir kez, adım adım yaptırır:

1. Spotify hesabınla giriş yap. Bu sırada Soloist, Spotify'ın adresinden iner.
2. **Anahtar al**'a bas, [Spotify'ın sayfasında](https://developer.spotify.com/dashboard/soloist) bir anahtar oluşturup kopyala.
3. Anahtarı Nethify'a yapıştırıp **Bitir**'e bas.
4. Aynı ağdaki telefonunda ya da bilgisayarında Spotify'ı aç, bir şey çal ve cihaz listesinden **Nethify**'ı seç.
   Windows, Soloist'in ağı kullanmasına izin verilsin mi diye sorarsa izin ver, yoksa Spotify onu göremez.

Sonrasında Spotify uygulaması gerekmez, güncellemeler de anahtarı korur. Ayarlar'dan değiştirebilirsin.
Anahtar sana özeldir ve bilgisayarında kalır, kimseyle paylaşma.

## Bilinen sınırlar

- Ekolayzer ve ton ayarı Spotify şarkılarını etkilemez, yalnız yerel dosyalarda çalışır.
- Her Soloist sürümü 90 gün çalışır. Süresi dolunca Nethify yenisini indirir.

## Kaynaktan derleme

Rust 1.90 ya da yenisi gerekir.

```sh
cargo build --release -p nethify
```

Çıkan dosya: `target/release/Nethify.exe`.

## Yapımcılar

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

## Lisans

[MIT](LICENSE). Soloist bu lisansın dışındadır, Spotify'ın kendi programıdır.

Spotify, Spotify AB'nin markasıdır.
