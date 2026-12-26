# YTM Desktop

Windows için YouTube Music masaüstü istemcisi. Rust ve Tauri 2 ile yazıldı. Google veya YouTube ile bağlantısı yoktur.

## Özellikler

- Ana sayfa, keşfet, kitaplık, arama, albüm, sanatçı ve oynatma listesi sayfaları
- Kuyruk, karıştırma, tekrar, şarkı sözleri, benzer şarkılar, şarkı ile klip arasında geçiş
- Beğenme, liste oluşturma, düzenleme ve sıralama
- Sistem tepsisi, mini oynatıcı, medya tuşları, genel kısayollar, şarkı bildirimi, bilgisayarla birlikte başlama
- Koyu, açık ve Windows ile aynı tema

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
- Ayarlar, arama geçmişi ve son açılan sayfalar bu bilgisayarda `%LOCALAPPDATA%\io.github.suleymanfatihunal.ytmdesktop` klasöründe saklanır.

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

Günlükler: `%LOCALAPPDATA%\io.github.suleymanfatihunal.ytmdesktop\logs`. Ayrıntı düzeyi `YTM_LOG` ile değişir.

### Kurulum dosyası

```powershell
npm run tauri build
```

Dosya `src-tauri\target\release\bundle\nsis` klasöründe oluşur. Yönetici izni istemez. Sürüm numarası `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` ve `package.json` içinde birlikte artırılır.

Bağımlılıklar değişince `npm run licenses` ile `src-tauri/licenses.txt` yenilenir; bu dosya uygulamayla birlikte kurulur.
