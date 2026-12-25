# YTM Desktop

Rust ve Tauri 2 ile yazılan, Windows öncelikli YouTube Music masaüstü istemcisi. Google veya YouTube ile bağlantısı yoktur.

Durum: Aşama 2a, motor denemesi. Günlük kullanıma hazır değil.

## Geliştirme

Gerekenler: Rust (MSVC), Visual Studio Build Tools (C++), Node.js, WebView2.

```powershell
npm install
npm run tauri dev
```

Testler: `cargo test` (`src-tauri` içinde) ve `npm run check`.

Günlükler: `%LOCALAPPDATA%\io.github.suleymanfatihunal.ytmdesktop\logs`. Ayrıntı düzeyi `YTM_LOG` ile değişir.
