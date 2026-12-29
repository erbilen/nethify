<p align="center"><img src="assets/nethify_logo_512.png" width="96" alt="Nethify"></p>

# Nethify

[English](README.md) · [Türkçe](README_TR.md)

Nethify, Rust ile yazılmış bir Windows Spotify istemcisidir. Kendi oynatıcısını ve Apple Music temasını içerir.

[Windows x64 için indir](https://github.com/erbilen/nethify/releases/latest) · Kurmak için **Setup** veya **Kurulum** yazan dosyayı, taşınabilir kullanım için diğer EXE dosyasını seç.

![Nethify ana sayfası](docs/screenshots/tr/ana-sayfa.jpg)

![Yeat sanatçı sayfası](docs/screenshots/tr/sanatci.jpg)

Discord’da Nethify adıyla etkinlik paylaşmak için Nethify Discord uygulamasının ID değerini derleme veya çalışma ortamında `NETHIFY_DISCORD_CLIENT_ID` olarak ayarla. Spotify bağlantısı kendi etkinlik ayarlarını kullanır.

## Profil ve takip listeleri

Profil resmine tıkla ve **Profil** seçeneğini aç. Ayarlar’daki hesap kartı da aynı sayfaya gider. Profil başlığındaki takipçi veya takip edilen sayısına tıklayıp listeyi açabilir, listedeki kişilerin profillerine gidebilirsin. Spotify’ın gizlediği profiller ve listeler gösterilemez.

Profilin üç nokta menüsünde **Profil bağlantısını kopyala** herkese açık Spotify adresini, **Profil bağlantısını kopyala (Nethify)** ise doğrudan uygulamayı açan `nethify://user/…` adresini kopyalar. İkisini de Nethify’ın arama kutusuna yapıştırabilirsin. Windows’ta bağlantı kaydı için bu özelliği içeren kurulum sürümünü kullan ve güncellemeden sonra bir kez çalıştır. Taşınabilir EXE tek başına bağlantı kaydı oluşturmaz.

### Discord’dan gelen web bağlantıları

Discord varsayılan tarayıcına bir `https://open.spotify.com/user/…` adresi gönderiyorsa isteğe bağlı [Nethify Profile Links uzantısını](browser/profile-links) kullanabilirsin.

1. Chrome’da `chrome://extensions` veya Edge’de `edge://extensions` sayfasını aç.
2. Geliştirici modunu aç ve **Paketlenmemiş öğe yükle** ile `manifest.json` içeren `browser/profile-links` klasörünü seç. ZIP indirdiysen önce dosyaları bir klasöre çıkar.
3. Bir profil bağlantısına tıkla. Tarayıcı izin isterse Nethify’ı açmayı onayla. Otomatik açılmazsa **Profili Nethify’da aç** düğmesini kullan.

Uzantı yalnızca tarayıcıda açılan Spotify kullanıcı profillerini yönlendirir. Şarkı, albüm ve çalma listesi bağlantılarını değiştirmez. Discord doğrudan Spotify uygulamasını çağırıyorsa veya tarayıcın uzantı kurulumuna izin vermiyorsa profil bağlantısını Nethify’ın arama kutusuna yapıştır.

## Müzik ve listeler

- **Görünüm → Dynamic Island boyutu** ile hem küçük kapsülü hem açık kartı büyütebilirsin. %100 önceki boyutu korur. Biraz büyütmek için %110 seç.

- **Görünüm → Ambilight** ile pencerenin kenarlarını çalan şarkının kapak rengiyle aydınlat. Hareketi azalt seçeneği açıkken renk beklemeden değişir.
- **Görünüm → Dynamic Island** altında **Geçici** veya **Sürekli** modunu seç. Geçici kart şarkı değişince açılır. Sürekli modda küçük kapsülün üzerine gelerek kartı genişlet. İlerleme çubuğuna tıklayarak veya sürükleyerek şarkıda istediğin yere geç. İki mod da yalnızca masaüstünde, Nethify’da ve Chrome, Discord, VS Code gibi desteklenen uygulamalarda görünür. Windows bildirimleri engellediğinde kart gizlenir.
- **Görünüm → Dynamic Island tarzı** ile Cam, Gece, Kapak, Piksel veya Neon görünümünü seç. **Piksel hayvanlar** adanın yanına kedi, köpek ya da ikisini koyar; cinslerini ve renklerini ayrı ayrı seçebilirsin.
- **Görünüm → Ortam ekranı** müzik çalarken bilgisayar boşta kalınca saati, kapağı ve sözleri tam ekran gösterir. Bekleme süresi 1-60 dakikadır, istersen süresiz açık kalır. **Canlı duvar kağıdı** kapağı ve sözleri masaüstünün arka planında gösterir (Windows).
- **Ayarlar → Oyun profilleri** seçtiğin oyunla birlikte bir çalma listesi, ses seviyesi ve ekolayzer başlatır. Oyun kapanınca ses ve ekolayzer eski hâline döner (Windows).
- **Ayarlar → OBS ile yayın** çalan şarkıyı yayınında gösterir. Verilen adresi OBS’e Tarayıcı kaynağı olarak ekle.
- Profilinde siyah banner’ın sağ üstündeki kaleme veya **… → Profili düzenle** seçeneğine tıkla. Fotoğraf ve banner değişiklikleri hemen kaydedilir, yalnızca bu cihazda görünür. Yerel fotoğrafı kaldırınca Spotify fotoğrafın geri gelir. Banner için geniş bir görsel (yaklaşık 4:1) seç.

- Kitaplıkta bir liste menüsünden **Listeleri karıştır** seçeneğini aç. En az iki liste seç. Üç pay seçeneğinin ağırlıkları 1, 2 ve 4. Sıraya en fazla 500 farklı şarkı eklenir.
- Ayarlarda **Başka ses gelince müziği kıs** seçeneğini aç ve uygulamaları seç. Ses bitince müzik önceki düzeyine döner.
- Kendi listende aramayı temizle, **Özel sıralama** seç ve bir ya da birkaç şarkıyı sürükle.
- Ortak listelerde **Ekleyen** sütununa bak. Dar pencerede kişinin simgesine tıkla.
- Görünüm bölümünden altı uygulama simgesinden birini seç.

![Temalar](docs/screenshots/tr/temalar.jpg)

## Güncelleme ve derleme

Windows sürümü oturum açıldıktan sonra başlangıçta ve her 15 dakikada bir [GitHub sürümlerini](https://github.com/erbilen/nethify/releases) kontrol eder. Zorunlu güncelleme otomatik indirilir. SHA-256 doğrulamasından sonra güncelleme ve yeniden başlatma düğmesine bas. Kontrol başarısız olursa dinlemeye devam edebilirsin. Ayarlar aynı bilgisayardaki kurulumlarla ortak olan `%LOCALAPPDATA%\nethify` klasöründedir.

![Zorunlu güncelleme ve Apple Music profil rozeti (önizleme)](docs/screenshots/zorunlu-guncelleme.png)

Kararlı Rust MSVC araç zinciri ve Visual Studio C++ Build Tools ile derle.

```powershell
cargo test --locked -p nethify
cargo build --release --locked -p nethify
./scripts/package-windows.ps1
```

Taşınabilir uygulama ve kurulum dosyası `dist/windows` klasörüne yazılır. `ana` dalına gönderilen her başarılı derleme yeni bir Windows sürümü yayımlar. [Yayın iş akışını incele](.github/workflows/release.yml).

[MIT lisansı](LICENSE) · [Üçüncü taraf oynatma kaynakları, CC BY-NC-SA 4.0](crates/nethify-core/src/playplay/data/NOTICE.md) · [Okunuş verileri](crates/nethify-core/src/readings/data/NOTICE.md)
