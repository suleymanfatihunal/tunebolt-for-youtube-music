# TuneBolt for YouTube Music

YouTube Music için resmi olmayan Windows masaüstü uygulaması. Rust ve Tauri 2 ile yazıldı. Google veya YouTube ile bağlantısı yoktur.

## Özellikler

- Ana sayfa, keşfet, kitaplık, arama, albüm, sanatçı ve oynatma listesi sayfaları
- Kuyruk, karıştırma, tekrar, şarkı sözleri, benzer şarkılar, şarkı ile klip arasında geçiş
- Beğenme, liste oluşturma, düzenleme ve sıralama
- Sistem tepsisi, mini oynatıcı, medya tuşları, genel kısayollar, şarkı bildirimi, bilgisayarla birlikte başlama
- Koyu, açık ve Windows ile aynı tema
- Uygulama içinden güncelleme

| Kısayol | İş |
| --- | --- |
| Boşluk | Oynat veya duraklat (uygulama öndeyken) |
| / | Aramaya geç (uygulama öndeyken) |
| Ctrl + Alt + Aşağı ok | Oynat veya duraklat (genel) |
| Ctrl + Alt + Sağ ok / Sol ok | Sonraki / önceki şarkı (genel) |
| Ctrl + Alt + Home | Pencereyi göster (genel) |

Genel kısayollar kapalı gelir; hesap menüsündeki Ayarlar'dan açılır.

## Nasıl çalışır?

Ana pencerede iki web görünümü vardır: kendi arayüzümüz ve resmi music.youtube.com oynatıcısı. Şarkıyı her zaman resmi oynatıcı çalar; klip, reklam ya da Google oturum sayfası gerektiğinde görünür, diğer zamanlarda ekran dışında durur.

- Reklamlar engellenmez ve atlanmaz. DRM'e dokunulmaz.
- Oturum Google'ın kendi sayfasında açılır. Parola uygulamadan geçmez; çerezler yalnızca WebView2 profilinde durur.
- Ayarlar, arama geçmişi ve son açılan sayfalar bu bilgisayarda `%LOCALAPPDATA%\io.github.suleymanfatihunal.tunebolt` klasöründe saklanır.

### Sınırlar

- YouTube Music'in herkese açık bir API'si yoktur. Uygulama sitenin kendi veri isteklerini kullanır; site değişirse bazı bölümler düzeltme isteyebilir. Bu kullanım YouTube koşullarına aykırı sayılabilir.
- Şarkı indirme yoktur, internet bağlantısı gerekir.
- Birden fazla hesap arasında geçiş yoktur; oturumu kapatıp diğer hesapla açmak gerekir.

## Geliştirme

Gerekenler: Rust 1.92 veya yenisi (MSVC), Visual Studio Build Tools (C++), Node.js, WebView2.

```powershell
npm install
npm run tauri dev
```

Denetimler: `npm run check`, `src-tauri` içinde `cargo test` ve `cargo clippy --all-targets -- -D warnings`.

| Klasör | İçerik |
| --- | --- |
| `src` | Arayüz (Svelte) |
| `src-tauri/bridge/bridge.js` | Resmi sayfada çalışan köprü |
| `src-tauri/src/engine` | Oynatıcı motoru, oturum, gizli denemeler |
| `src-tauri/src/ytm` | İçerik istekleri ve ayrıştırma |
| `src-tauri/src/desktop` | Windows özellikleri |
| `src-tauri/src/storage` | SQLite: ayarlar, önbellek, arama geçmişi |

Hata ayıklama derlemesi, `YTM_TEST_HIDDEN` ile pencere göstermeden denenebilir. Diğer `YTM_TEST_*` değişkenleri `src-tauri/src/engine/check.rs` başında yazılıdır. Denemeler gerçek veriye karışmasın diye ayrı bir kimlikle derlenmelidir.

Günlükler: `%LOCALAPPDATA%\io.github.suleymanfatihunal.tunebolt\logs`. Ayrıntı düzeyi `YTM_LOG` ile değişir.

### Kurulum dosyası

```powershell
npm run tauri build
```

Dosya `src-tauri\target\release\bundle\nsis` klasöründe oluşur. Yönetici izni istemez. Tauri ilk derlemede NSIS aracını indirir.

Bağımlılıklar değişince `npm run licenses` ile `src-tauri/licenses.txt` yenilenir; bu dosya uygulamayla birlikte kurulur.

### Sürüm yayınlama

Uygulama, Ayarlar'daki "Güncellemeleri denetle" ile bu deponun son GitHub yayınına bakar, kurulum dosyasını indirir, imzasını doğrular ve kurar. Depo herkese açık değilken yayınlar görünmez ve uygulama "Yayınlanmış bir sürüm bulunamadı" der.

Bir kez yapılır:

1. `npx tauri signer generate -w "$HOME\.tauri\ytm-desktop.key"` ile imza anahtarı oluşturulur. `.key` dosyası gizlidir ve yedeklenir; kaybolursa kurulu uygulamalar yeni sürümleri kabul etmez.
2. `.key.pub` dosyasının içeriği `src-tauri/tauri.conf.json` içindeki `pubkey` alanına yazılır.
3. `.key` dosyasının içeriği GitHub'da Settings > Secrets and variables > Actions altında `TAURI_SIGNING_PRIVATE_KEY` adıyla kaydedilir. Anahtar parolalıysa parolası `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` olur.

Her sürümde:

1. `src-tauri/Cargo.toml` içindeki sürüm artırılır (tek yer burasıdır) ve `CHANGELOG.md` dosyasına o sürümün notları yazılır.
2. `main` dalına gönderilince GitHub kurulum dosyasını derler, imzalar ve taslak yayın açar.
3. Taslak GitHub'daki Releases sayfasında denetlenip "Publish release" ile yayınlanır. Yayınlanmadan önce değişen bir şey olursa taslak, Actions sayfasındaki "Sürüm" çalışması elle başlatılarak yenilenir. Kullanıcılar güncellemeyi ancak bundan sonra görür.
