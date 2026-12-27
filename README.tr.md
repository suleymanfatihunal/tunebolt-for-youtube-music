<div align="center">

<img src="docs/images/hero.webp" alt="TuneBolt: Windows için resmi olmayan YouTube Music masaüstü uygulaması" width="100%">

# TuneBolt for YouTube Music

**YouTube Music için hızlı ve resmi olmayan Windows masaüstü uygulaması. Rust ve Tauri ile yazıldı.**

### [⬇ Windows için indir](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest)

[English](README.md) | Türkçe

</div>

TuneBolt, YouTube Music'i kendi penceresinde açar. Alıştığın görünümü korur, şarkıları resmi YouTube Music oynatıcısıyla çalar ve tarayıcı sekmesinde olmayanları ekler: tepsi simgesi, mini oynatıcı, genel kısayollar, şarkı bildirimi ve uygulama içinden güncelleme.

- **Küçük.** Kurulum dosyası yaklaşık 5 MB, çünkü içinde tarayıcı taşımaz; Windows'la gelen WebView2'yi kullanır.
- **Hızlı.** 2020 model bir dizüstünde (Core i5-10300H) yaklaşık iki saniyede açılır, daha önce girdiğin sayfalar hemen gelir.
- **Gizliliğine saygılı.** Oturumu Google'ın kendi sayfasında açarsın. TuneBolt kendi reklamını, izlemesini ya da sunucusunu eklemez. Müzikle ilerleyen sözler için şarkının adını, sanatçısını ve süresini [LRCLIB](https://lrclib.net)'de arar; bunu Ayarlar'dan kapatabilirsin.

## Ekran görüntüleri

| Oynatıcı ve sıra | Oynatma listesi, açık tema |
| --- | --- |
| <img src="docs/images/player.webp" alt="Koyu temada YouTube Music oynatıcı sayfası ve şarkı sırası"> | <img src="docs/images/playlist-light.webp" alt="Açık temada YouTube Music oynatma listesi"> |

<sub>Görüntülerdeki şarkılar, sanatçılar ve kapaklar uydurmadır. Uygulama Türkçe Windows'ta Türkçe açılır.</sub>

## Özellikler

**Müzik**
- Ana sayfa, keşfet, kitaplık, arama, albüm, sanatçı, oynatma listesi ve podcast sayfaları
- Sıra, karıştırma, tekrar, müzikle ilerleyen şarkı sözleri, benzer şarkılar, şarkı ile klip arasında geçiş
- Beğenme; liste oluşturma, düzenleme ve sıralama

**Windows**
- Sistem tepsisi, hep üstte duran mini oynatıcı, bilgisayarla birlikte başlama
- Medya tuşları ve Windows medya denetimleri, ileri geri sarma dahil
- Genel kısayollar ve şarkı bildirimi
- Koyu, açık ya da Windows ile aynı tema; ayrıca yerleşimi ve hareketleri farklı dört tasarım: Cam, Plak, Dergi ve Müzik seti
- Uygulama içinden güncelleme; her güncellemenin imzası kurulmadan önce doğrulanır

## İndirme

1. [Son sürümü](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest) aç ve adı `setup.exe` ile biten dosyayı indir.
2. Çalıştır. Yönetici izni istemez.
3. Google hesabınla oturum aç ya da oturum açmadan dinle.

Kurulum dosyasının ücretli imza sertifikası henüz olmadığı için Windows **"Windows kişisel bilgisayarınızı korudu"** uyarısını gösterebilir. **Ek bilgi**'yi, sonra **Yine de çalıştır**'ı seç. İstersen [kendin de derleyebilirsin](docs/DEVELOPMENT.md).

Windows 10 veya 11 ve internet bağlantısı gerekir. Şimdiye kadar Windows 11'de denendi; Windows 10 kullanıyorsan nasıl çalıştığını yaz.

## Klavye kısayolları

| Tuşlar | İş | Nerede |
| --- | --- | --- |
| <kbd>Boşluk</kbd> | Oynat veya duraklat | Uygulamada |
| <kbd>/</kbd> | Ara | Uygulamada |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>↓</kbd> | Oynat veya duraklat | Her yerde |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>→</kbd> veya <kbd>←</kbd> | Sonraki veya önceki şarkı | Her yerde |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>Home</kbd> | Pencereyi göster | Her yerde |

Her yerde çalışan kısayollar kapalı gelir, Ayarlar'dan açılır.

## Bilmen gerekenler

- TuneBolt bağımsız bir açık kaynak projesidir. Google veya YouTube tarafından yapılmadı, onaylanmadı ve desteklenmiyor.
- Premium şart değildir; neleri çalabileceğin, sitede olduğu gibi hesabına bağlıdır. Şimdiye kadar çoğunlukla Premium hesapla denendi.
- Reklamları engellemez, şarkı indirmez, DRM'e dokunmaz.
- Parolanı görmez; oturumun bilgisayarındaki WebView2 profilinde kalır.
- YouTube Music'in herkese açık bir API'si yoktur. Uygulama sitenin kendi veri isteklerini kullanır; site değişirse bir sayfa düzeltilene kadar bozulabilir ve bu kullanım YouTube koşullarına aykırı sayılabilir.
- Hesaplar arasında geçmek için oturumu kapatman gerekir.
- Bu erken bir sürümdür. Sorun yaşarsan [bildir](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/issues/new/choose).

## Katkı ve lisans

Hata bildirimi, fikir ve katkılar için [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) sayfasına bak. TuneBolt işine yaradıysa yıldız vermen başkalarının da bulmasını kolaylaştırır.

[GPL-3.0](LICENSE) © unalsoftware

<sub>YouTube ve YouTube Music, Google LLC'nin ticari markalarıdır. TuneBolt'un Google LLC ile bağlantısı yoktur.</sub>
