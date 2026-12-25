//! Görünmeyen WebView2 penceresinden önbelleklerini bırakmasını ister; sayfa ve ses çalışmayı sürdürür.

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_19,
};
use windows::core::Interface;

/// Bellek ayarı çalmayı etkilememeli; başarısızlık yalnızca kaydedilir.
pub fn set_low_memory(window: &WebviewWindow, low: bool) {
    let level =
        if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
    let label = window.label().to_owned();
    let result = window.with_webview(move |webview| {
        // SAFETY: denetleyici, kapanış ana iş parçacığında çalışırken geçerlidir.
        #[allow(unsafe_code)]
        let result = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.cast::<ICoreWebView2_19>())
                .and_then(|core| core.SetMemoryUsageTargetLevel(level))
        };
        match result {
            Ok(()) => tracing::info!(label, low, "bellek hedefi ayarlandı"),
            Err(error) => tracing::warn!(label, %error, "bellek hedefi ayarlanamadı"),
        }
    });
    if let Err(error) = result {
        tracing::warn!(%error, "bellek hedefi istenemedi");
    }
}
