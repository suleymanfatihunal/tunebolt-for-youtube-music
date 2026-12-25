# YTM Desktop

Rust ve Tauri 2 ile yazılan, Windows öncelikli YouTube Music masaüstü istemcisi. Google veya YouTube ile bağlantısı yoktur.

Durum: Aşama 4, kitaplık ve liste düzenleme. Ana pencerede iki web görünümü vardır: kendi arayüzümüz ve klip, reklam ya da oturum sayfası gerektiğinde gösterilen resmi oynatıcı.

## Geliştirme

Gerekenler: Rust (MSVC), Visual Studio Build Tools (C++), Node.js, WebView2.

```powershell
npm install
npm run tauri dev
```

Testler: `cargo test` (`src-tauri` içinde) ve `npm run check`.

Hata ayıklama derlemesinde arka plan denemesi için `YTM_TEST_HIDDEN`, `YTM_TEST_CONTENT`, `YTM_TEST_VIDEO=<video kimliği>`, `YTM_TEST_CONTROLS` ve `YTM_TEST_PLAY_SECONDS=<saniye>` ortam değişkenleri kullanılabilir.

Günlükler: `%LOCALAPPDATA%\io.github.suleymanfatihunal.ytmdesktop\logs`. Ayrıntı düzeyi `YTM_LOG` ile değişir.
