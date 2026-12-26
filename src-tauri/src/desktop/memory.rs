//! Görünmeyen web görünümlerinin bellek düzeyi. Düşük düzeyde sayfa çalışmaya devam eder.

use tauri::Webview;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_19,
};
use windows::core::Interface;

use crate::error::Result;

pub fn set_low(webview: &Webview, low: bool) -> Result<()> {
    let label = webview.label().to_owned();
    webview.with_webview(move |platform| {
        let level =
            if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
        // SAFETY: denetleyici canlı görünüme ait ve çağrı onun iş parçacığında yapılıyor.
        #[allow(unsafe_code)]
        let done = unsafe {
            platform
                .controller()
                .CoreWebView2()
                .and_then(|core| core.cast::<ICoreWebView2_19>())
                .and_then(|core| core.SetMemoryUsageTargetLevel(level))
        };
        match done {
            Ok(()) => tracing::debug!(label, low, "bellek düzeyi"),
            Err(error) => tracing::warn!(%error, label, "bellek düzeyi değiştirilemedi"),
        }
    })?;
    Ok(())
}
