<p align="center"><img src="assets/nethify_logo_512.png" width="112" alt="Nethify"></p>
<h1 align="center">Nethify</h1>
<p align="center">Rust ile yazılmış, kendi oynatıcısı olan hızlı bir Windows Spotify istemcisi.</p>
<p align="center">
  <a href="https://github.com/erbilen/nethify/releases/latest"><b>Windows x64 için indir</b></a> ·
  <a href="#özellikler">Özellikler</a> ·
  <a href="#kendin-derle">Derleme</a> ·
  <a href="README.md">English</a>
</p>

<img src="docs/screenshots/tr/sanatci.jpg" alt="Nethify’da Motive’in sanatçı sayfası">

## Canlı duvar kağıdı

Çalan şarkının kapağı ve sözleri, masaüstü simgelerinin arkasında saniyede 60, 90, 120 ya da sınırsız kareyle akar. Kapak, sözler, dönen plak ya da sade ışık olarak görünür, istersen ritimle hareket eder, saati gösterir ve seçtiğin monitörde durur. **Temalar → Görünüm → Canlı duvar kağıdı** ile aç.

<img src="docs/screenshots/tr/duvar-kagidi.webp" width="100%" alt="Akila’nın kapağı ve sözleriyle canlı duvar kağıdı">

<details>
<summary><b>▶ Sesli izle</b></summary>
<br>

https://github.com/user-attachments/assets/9fa86e5f-2971-425a-820e-955cd59012b5

</details>

## Tam ekran sözler

Sözler söylendikçe kelime kelime dolar. Panel için <kbd>L</kbd>, tam ekran için <kbd>F11</kbd> tuşuna bas.

<img src="docs/screenshots/tr/sozler.jpg" alt="Tam ekran sözler">

## Temalar

Üç görünüm var: **Spotify**, **Liquid Glass** ve **Apple Music**. 15 hazır renk temasından birini seç, kendininkini yap ya da pencere rengini müzikten alsın.

<img src="docs/screenshots/tr/temalar.jpg" alt="Tema galerisi">

## Kitaplığın

| Ana sayfa | Çalma listesi |
| --- | --- |
| <img src="docs/screenshots/tr/ana-sayfa.jpg" alt="Ana sayfa"> | <img src="docs/screenshots/tr/calma-listesi.jpg" alt="Çalma listesi"> |

## Özellikler

**Ses**
- Ogg Vorbis ve kayıpsız FLAC ile çalar; hesabın destekliyorsa 24 bit/44,1 kHz’e kadar çıkar. Yerel dosyaları da açar.
- 6 veya 12 bantlı ekolayzer, 22 hazır ayar ve Lo-Fi, Yankı, Su altı gibi efektler.
- Tek bir şarkının ya da tüm şarkıların tonunu ve temposunu değiştir.
- **Başka ses gelince müziği kıs**, seçtiğin uygulamalardan ses gelince müziği kısar, ses bitince eski düzeyine döndürür (Windows).

**Çalma listeleri**
- **Mix**, listedeki şarkıları ritme uygun şekilde birbirine bağlar.
- **Listeleri karıştır**, iki veya daha fazla listeden en fazla 500 farklı şarkılık bir sıra oluşturur.
- Kendi listende şarkıları sürükleyerek sırala, ortak listelerde şarkıyı kimin eklediğini gör.

**Masaüstünde**
- Ortam ekranı: bilgisayar boştayken saati, kapağı ve sözleri tam ekran gösterir.
- Dynamic Island: şarkı değişince ekranın üstünde açılan küçük kart. Beş tarzı var, istersen yanına piksel kedi veya köpek gelir.
- Ambilight: pencerenin kenarları kapağın renkleriyle parlar.
- Mini oynatıcı, yedi uygulama simgesi ve başka pencerelerde de çalışan kısayollar.

**Dahası**
- Spotify Connect (beta) ile çalmayı cihazların arasında taşı.
- Bu özelliğe sahip Premium hesaplarda Spotify DJ.
- Nethify ya da Spotify adıyla Discord durumu.
- Oyun profilleri: oyununla birlikte bir çalma listesi, ses düzeyi ve ekolayzer başlar (Windows).
- OBS ile yayın: **Ayarlar**’daki adresi OBS’e Tarayıcı kaynağı olarak ekle.
- Profil fotoğrafını ve banner’ını yalnızca bu cihazda görünecek şekilde değiştir.
- 39 dil.

**Zorunlu güncelleme**
- Açılışta ve her 15 dakikada bir yeni sürüm arar.
- Güncellemeyi kendisi indirir, ilerlemeyi uygulamada gösterir.
- Kurmadan önce dosyayı SHA-256 ile doğrular.
- **Güncelle ve yeniden başlat** düğmesi güncellemeyi kurup Nethify’ı yeniden açar.
- Güncelleme kontrolü başarısız olursa dinlemeye devam edebilirsin.

## Kurulum

[Son sürümü](https://github.com/erbilen/nethify/releases/latest) indir. Kurmak için **Setup** veya **Kurulum** yazan dosyayı, taşınabilir kullanım için diğer EXE’yi seç. Sonra Spotify hesabınla giriş yap.

Ayarlar `%LOCALAPPDATA%\nethify` klasöründedir.

<details>
<summary><b>Spotify profil bağlantılarını Nethify’da aç</b></summary>

Profilin üç nokta menüsünde **Profil bağlantısını kopyala** herkese açık Spotify adresini, **Profil bağlantısını kopyala (Nethify)** ise uygulamayı açan `nethify://user/…` adresini kopyalar. İkisini de Nethify’ın arama kutusuna yapıştırabilirsin. `nethify://` bağlantıları için kurulum sürümünü kullan; taşınabilir EXE bağlantı kaydı oluşturmaz.

Tarayıcıda açılan `open.spotify.com/user/…` adreslerini Nethify’a yönlendirmek için [Nethify Profile Links uzantısını](browser/profile-links) kur:

1. Chrome’da `chrome://extensions` veya Edge’de `edge://extensions` sayfasını aç.
2. Geliştirici modunu aç, **Paketlenmemiş öğe yükle** ile `browser/profile-links` klasörünü seç.
3. Bir profil bağlantısına tıkla ve tarayıcı sorarsa Nethify’ı açmayı onayla.

Uzantı yalnızca profil bağlantılarını yönlendirir; şarkı, albüm ve liste bağlantılarına dokunmaz.

</details>

## Kendin derle

Kararlı Rust MSVC araç zinciri ve Visual Studio C++ Build Tools gerekir.

```powershell
cargo test --locked -p nethify
cargo build --release --locked -p nethify
./scripts/package-windows.ps1
```

Taşınabilir uygulama ve kurulum dosyası `dist/windows` klasörüne yazılır. Discord’da Nethify adıyla görünmek için `NETHIFY_DISCORD_CLIENT_ID` değerini Discord uygulamanın ID’si yap (derlerken veya çalıştırırken). `ana` dalına gönderilen her başarılı derleme yeni bir Windows sürümü yayımlar, [iş akışına bak](.github/workflows/release.yml).

Katkı için [CONTRIBUTING.md](CONTRIBUTING.md), tema yapmak için [themes/AGENTS.md](themes/AGENTS.md) dosyasına bak.

## Lisans

[MIT](LICENSE) · [Üçüncü taraf oynatma kaynakları, CC BY-NC-SA 4.0](crates/nethify-core/src/playplay/data/NOTICE.md) · [Okunuş verileri](crates/nethify-core/src/readings/data/NOTICE.md)

Nethify, Spotify tarafından yapılmamış veya onaylanmamıştır. Görsellerdeki ve videolardaki müzik, kapak ve sözlerin hakları sahiplerine aittir.
