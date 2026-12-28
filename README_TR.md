<p align="center"><img src="assets/nethify_logo_512.png" width="96" alt="Nethify"></p>

# Nethify

[English](README.md) · [Türkçe](README_TR.md)

Nethify, Rust ile yazılmış bir Windows Spotify istemcisidir. Kendi oynatıcısını ve Apple Music temasını içerir.

[Windows x64 için indir](https://github.com/erbilen/nethify/releases/latest) · Kurmak için **Setup** veya **Kurulum** yazan dosyayı, taşınabilir kullanım için diğer EXE dosyasını seç.

![Nethify ana sayfası](docs/screenshots/tr/ana-sayfa.jpg)

![Yeat sanatçı sayfası](docs/screenshots/tr/sanatci.jpg)

Discord’da Nethify adıyla etkinlik paylaşmak için Nethify Discord uygulamasının ID değerini derleme veya çalışma ortamında `NETHIFY_DISCORD_CLIENT_ID` olarak ayarla. Spotify bağlantısı kendi etkinlik ayarlarını kullanır.

## Müzik ve listeler

- **Görünüm → Ambilight** ile pencerenin kenarlarını çalan şarkının kapak rengiyle aydınlat. Hareketi azalt seçeneği açıkken renk beklemeden değişir.
- **Görünüm → Dynamic Island** ile Windows’ta şarkı değişince ekranın üstünde şarkı ve sanatçı adını gör. Bildirim masaüstünde, Nethify’da ve Chrome, Discord, VS Code gibi tanınan uygulamalarda görünür. Tanınmayan pencerelerde ve Windows bildirimleri engellediğinde gösterilmez.
- Kendi profilinde **Profil banner’ı seç** ile bu cihazda kullanılacak bir görsel ekle. Geniş bir görsel (yaklaşık 4:1) seç. Nethify görseli ortadan kırpar ve Spotify’a yüklemez.

- Kitaplıkta bir liste menüsünden **Listeleri karıştır** seçeneğini aç. En az iki liste seç. Üç pay seçeneğinin ağırlıkları 1, 2 ve 4. Sıraya en fazla 500 farklı şarkı eklenir.
- Ayarlarda **Başka ses gelince müziği kıs** seçeneğini aç ve uygulamaları seç. Ses bitince müzik önceki düzeyine döner.
- Kendi listende aramayı temizle, **Özel sıralama** seç ve bir ya da birkaç şarkıyı sürükle.
- Ortak listelerde **Ekleyen** sütununa bak. Dar pencerede kişinin simgesine tıkla.
- Görünüm bölümünden altı uygulama simgesinden birini seç.

![Temalar](docs/screenshots/tr/temalar.jpg)

## Güncelleme ve derleme

Windows sürümü oturum açıldıktan sonra başlangıçta ve her 30 dakikada bir [GitHub sürümlerini](https://github.com/erbilen/nethify/releases) kontrol eder. Zorunlu güncelleme otomatik indirilir. SHA-256 doğrulamasından sonra güncelleme ve yeniden başlatma düğmesine bas. Kontrol başarısız olursa dinlemeye devam edebilirsin. Ayarlar aynı bilgisayardaki kurulumlarla ortak olan `%LOCALAPPDATA%\nethify` klasöründedir.

![Zorunlu güncelleme ve Apple Music profil rozeti (önizleme)](docs/screenshots/zorunlu-guncelleme.png)

Kararlı Rust MSVC araç zinciri ve Visual Studio C++ Build Tools ile derle.

```powershell
cargo test --locked -p nethify
cargo build --release --locked -p nethify
./scripts/package-windows.ps1
```

Taşınabilir uygulama ve kurulum dosyası `dist/windows` klasörüne yazılır. `ana` dalına gönderilen her başarılı derleme yeni bir Windows sürümü yayımlar. [Yayın iş akışını incele](.github/workflows/release.yml).

[MIT lisansı](LICENSE) · [Üçüncü taraf oynatma kaynakları, CC BY-NC-SA 4.0](crates/nethify-core/src/playplay/data/NOTICE.md) · [Okunuş verileri](crates/nethify-core/src/readings/data/NOTICE.md)
