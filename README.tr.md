<div align="center">

<img src="docs/images/hero.webp" alt="TuneBolt, resmi olmayan YouTube Music masaüstü uygulaması: ana sayfa, şarkıyla ilerleyen sözler ve mini oynatıcı" width="100%">

# TuneBolt for YouTube Music

**Masaüstün için hafif bir YouTube Music oynatıcısı. Rust ile yazıldı, içinde tarayıcı yok.**

[![Son sürüm](https://img.shields.io/github/v/release/suleymanfatihunal/tunebolt-for-youtube-music?style=flat-square&color=d90429&label=s%C3%BCr%C3%BCm)](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest)
[![İndirme](https://img.shields.io/github/downloads/suleymanfatihunal/tunebolt-for-youtube-music/total?style=flat-square&color=d90429&label=indirme)](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases)
[![Lisans: GPL-3.0](https://img.shields.io/badge/lisans-GPL--3.0-1f1f23?style=flat-square)](LICENSE)

### [⬇ Windows için indir](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt-setup.exe)

[Kurulumsuz .exe](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt.exe) · [Mac (.dmg)](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt.dmg) · [Linux ve bütün dosyalar](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest)

[English](README.md) | Türkçe

</div>

YouTube Music masaüstü uygulamalarının çoğu, siteyi bir tarayıcı penceresinde açar. TuneBolt öyle değil: sayfaları çizen, sesi çalan ve YouTube Music ile konuşan tek bir küçük program.

- **Hafif.** Ana sayfada yaklaşık 20 MB, çalarken 22 MB bellek; işlemcinin tek çekirdeğinin %2'si kadar.<sup>1</sup>
- **Tanıdık.** Ana sayfa, Keşfet, Kitaplık, arama, sanatçılar, albümler ve listeler alıştığın yerde.
- **Sana göre.** Yedi farklı düzen, kendi temaların, on bantlı ekolayzer ve 23 dil.

<sub><sup>1</sup> Görev Yöneticisi'ndeki bellek değeri (private working set). Windows, Xeon E-2244G, 1280×820 pencere, oturum açılmadan, 28 Aralık 2026'da 1.0'dan önceki son derlemeyle ölçüldü. Sözler ve klipler işlemciyi daha çok kullanır.</sub>

## Görüntüler

| Vitrin düzeni | Afiş düzeni |
| --- | --- |
| <img src="docs/images/showcase.webp" alt="Vitrin düzeni: kapak oynatıcıyı doldurur, sözler solda"> | <img src="docs/images/poster.webp" alt="Afiş düzeni: büyük şarkı adı ve sıra"> |

| Açık görünüm | Ekolayzer |
| --- | --- |
| <img src="docs/images/light.webp" alt="Açık görünümde ana sayfa"> | <img src="docs/images/equalizer.webp" alt="On bantlı ekolayzer ve hazır ayarlar"> |

<sub>Görüntülerdeki şarkılar, sanatçılar, kapaklar ve sözler uydurmadır.</sub>

## Özellikler

**Dinlerken**
- Sıra, karıştırma, tekrar, sıra bitince benzer şarkılar, şarkı ile klibi arasında geçiş
- Şarkıyla ilerleyen sözler, zamanı bilinen kayıtlarda sözcük sözcük; bir satıra tıklayınca oraya gider
- Sözlerin çevirisi ve Latin harfleriyle okunuşu
- Hazır ayarlı on bantlı ekolayzer, ses eşitleme, hız ve perde, Sing modu, bir bölümü döngüye alma, uyku zamanlayıcısı
- 16 kişiye kadar birlikte dinleme (yeni: şimdilik yalnızca aynı bilgisayardaki kopyalar arasında denendi)

**Müziğin**
- Oturum açınca kitaplığın, beğendiklerin ve geçmişin; liste oluşturma, düzenleme, sıralama
- Herkese açık Spotify listelerini ve albümlerini aktarma, dinlediklerini ListenBrainz'e yazma

**Masaüstünde**
- Üstte duran mini oynatıcı, tepsi simgesi, bilgisayarla birlikte başlama
- Medya tuşları, sarmayı da destekleyen sistem medya denetimleri, şarkı bildirimi, genel kısayollar
- Şarkı, sayfa ve ayar bulmak için <kbd>Ctrl</kbd> <kbd>K</kbd>
- Koyu, açık ya da sistemle aynı görünüm, kapağın renklerini alan arka plan
- Uygulama içinden güncelleme; her güncellemenin imzası kurulmadan önce doğrulanır

## Kurulum

**Windows 10 ve 11.** [TuneBolt-setup.exe](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt-setup.exe) dosyasını çalıştır. Yönetici izni istemez. Bir şey kurmak istemezsen [TuneBolt.exe](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt.exe) tek dosyada uygulamanın tamamıdır.

Dosyaların ücretli bir imza sertifikası olmadığı için Windows **"Windows kişisel bilgisayarınızı korudu"** diyebilir. **Ek bilgi**'ye, sonra **Yine de çalıştır**'a bas.

**Linux (x86-64).** [Son sürümden](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest) `.deb` ya da `.tar.gz` dosyasını al. Ubuntu 22.04'te derlenir. Uygulama yeni sürümü haber verir, kurmak sana kalır.

**macOS 11 ve sonrası.** [TuneBolt.dmg](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt.dmg) dosyasını aç, TuneBolt'u Applications klasörüne sürükle. Aynı dosya hem Apple hem Intel işlemcili Mac'ler içindir.

macOS ilk açılışı engeller, çünkü uygulama Apple'a kayıtlı değil; kayıt yıllık ücretli. Bir kez açmayı dene, sonra **Sistem Ayarları › Gizlilik ve Güvenlik** bölümünde **Yine de Aç**'ı seç. Yeni sürümleri uygulama haber verir, kurmak sana kalır. TuneBolt şimdiye kadar yalnızca GitHub'ın deneme Mac'lerinde (macOS 15 ve 26), hesap açılmadan denendi. Çalışmayan bir şey görürsen [bildir](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/issues).

TuneBolt 0.1'den mi geliyorsun? Uygulama içindeki güncelleme seni buraya getirir. 1.0 yeni bir programdır: bir kez daha oturum aç ve ayarlarını yeniden seç.

## Sık sorulanlar

<details>
<summary><b>Bu resmi YouTube Music uygulaması mı?</b></summary>

Hayır. TuneBolt bağımsız, açık kaynaklı bir projedir. Google ya da YouTube tarafından yapılmadı, onaylanmadı ve desteklenmiyor.
</details>

<details>
<summary><b>Google hesabım güvende mi?</b></summary>

Oturumu Google'ın kendi sayfasında açarsın: Windows'ta Microsoft Edge WebView2'de, Linux ve macOS'ta kendi Chrome, Edge, Brave ya da Chromium'unda. TuneBolt parolanı görmez. Oturum bilgisayarında kalır, Windows'ta Windows hesabınla şifrelenir.

TuneBolt, YouTube Music sitesinin kullandığı belgelenmemiş hizmeti kullanır. Oradaki bir değişiklik, burada düzeltilene kadar bir şeyi bozabilir; bu kullanım YouTube'un koşullarına aykırı görülebilir ve Google, resmi olmayan uygulamalarda kullanılan hesapları kısıtlayabilir. Oturum açmadan da dinleyebilirsin.
</details>

<details>
<summary><b>Bilgisayarımdan ne çıkıyor?</b></summary>

Bizim reklamımız, izleyicimiz ya da sunucumuz yok. Uygulama şunlarla konuşur:

- Sayfalar, ses ve resimler için YouTube ve Google
- Zamanlı sözler için [LRCLIB](https://lrclib.net): şarkının adı, sanatçısı ve süresi (kapatabilirsin)
- Yalnızca sözlerin çevirisini istediğinde Google Çeviri
- Yeni sürüme bakmak için GitHub (kapatabilirsin)
- ListenBrainz gibi kendin bağladığın hizmetler
- Birlikte dinlerken odadaki diğer kişiler; doğrudan ya da [iroh](https://www.iroh.computer)'un herkese açık aktarıcıları üzerinden, bu yüzden IP adresini öğrenebilirler
</details>

<details>
<summary><b>Şarkı indirebilir miyim?</b></summary>

Hayır. İndirme ve çevrimdışı çalma yok, korumalı (DRM) akışlar hiç açılmaz.
</details>

<details>
<summary><b>YouTube Premium gerekli mi?</b></summary>

Hayır. Şarkılar, oturum açık olsa da hesapsız sunulan kalitede çalar.
</details>

## Katkı

Hata bildirimleri, fikirler ve değişiklik istekleri memnuniyetle karşılanır. Uygulamanın nasıl derlendiği [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) içinde (İngilizce).

## Lisans

[GPL-3.0](LICENSE) © unalsoftware. Kitaplıkların lisansları [THIRD_PARTY.txt](THIRD_PARTY.txt) dosyasında ve Ayarlar › Hakkında'da.

<sub>YouTube ve YouTube Music, Google LLC'nin markalarıdır. TuneBolt'un Google LLC ile bağlantısı yoktur.</sub>
