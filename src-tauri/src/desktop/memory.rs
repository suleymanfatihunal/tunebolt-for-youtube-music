//! Görünmeyen web görünümlerini düşük bellek düzeyine alır, pencere tepsideyken arayüzün çizimini durdurur.
//!
//! Düşük düzeyde sayfa çalışmaya devam eder; Windows, kullanılmayan belleğini geri alabilir.
//! Gizlenen sayfanın betikleri de çalışır, yalnızca canlandırmaları ve çizimi durur.
//! Yeni şarkı yüklenirken normal düzeye dönülür ki geçiş yavaşlamasın.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Webview};

use super::window;
use crate::engine::{ENGINE_LABEL, EngineState};
use crate::error::Result;

/// Şarkı ve kuyruğu bu sürede yüklenmiş olur.
const SETTLE: Duration = Duration::from_secs(10);
/// Uzun şarkılarda bellek yeniden büyür; bu aralıkla yinelenir.
const RENEW: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub struct MemoryLevels(Mutex<Levels>);

#[derive(Default)]
struct Levels {
    engine: EngineLevel,
    ui: UiLevel,
}

/// Simge durumunda çizimi Windows zaten durdurur; orada gizlenirse geri açılınca siyah görünebilir.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct UiLevel {
    low: bool,
    hidden: bool,
}

/// Değişince sayfanın işi artar.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Scene {
    ready: bool,
    shown: bool,
    video_id: Option<String>,
}

#[derive(Debug, Default)]
struct EngineLevel {
    scene: Option<Scene>,
    changed_at: Option<Instant>,
    low: bool,
}

impl EngineLevel {
    /// Düzey değişecekse yenisini döndürür (`true`: düşük).
    fn next(&mut self, now: Instant, scene: Scene) -> Option<bool> {
        if self.scene.as_ref() != Some(&scene) {
            self.scene = Some(scene);
            self.changed_at = Some(now);
            return std::mem::take(&mut self.low).then_some(false);
        }
        let wait = if self.low { RENEW } else { SETTLE };
        let due = self.changed_at.is_some_and(|at| now.duration_since(at) >= wait);
        if !due || !scene.ready || scene.shown {
            return None;
        }
        self.changed_at = Some(now);
        self.low = true;
        Some(true)
    }
}

/// Pencere gösterilmeden hemen önce çağrılır; yoksa arayüz çizilene kadar pencere siyah görünür.
pub fn before_show(app: &AppHandle) {
    let before = {
        let levels = app.state::<MemoryLevels>();
        let mut levels = levels.0.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut levels.ui)
    };
    if before != UiLevel::default()
        && let Some(webview) = app.get_webview("main")
        && let Err(error) = set_level(&webview, false, true)
    {
        tracing::warn!(%error, "arayüz görünür yapılamadı");
    }
}

/// Motorun her raporunda ve pencere öne gelince çağrılır.
pub fn update(app: &AppHandle) {
    if crate::is_test() && std::env::var_os("YTM_TEST_MEMORY_OFF").is_some() {
        return;
    }
    let state = app.state::<EngineState>();
    let snapshot = state.snapshot();
    let scene = Scene { ready: snapshot.ready, shown: state.is_shown(), video_id: snapshot.video_id };
    let now_ui = UiLevel { low: window::is_out_of_sight(app), hidden: window::is_hidden(app) };
    let (engine, ui) = {
        let levels = app.state::<MemoryLevels>();
        let mut levels = levels.0.lock().unwrap_or_else(PoisonError::into_inner);
        let ui = (std::mem::replace(&mut levels.ui, now_ui) != now_ui).then_some(now_ui.low);
        (levels.engine.next(Instant::now(), scene), ui)
    };
    for (label, low) in [(ENGINE_LABEL, engine), ("main", ui)] {
        // Motor hep çizer: gizli sayfada site kuyruk satırlarını oluşturmuyor.
        let visible = label == ENGINE_LABEL || !now_ui.hidden;
        if let (Some(low), Some(webview)) = (low, app.get_webview(label))
            && let Err(error) = set_level(&webview, low, visible)
        {
            tracing::warn!(%error, label, "bellek düzeyi değiştirilemedi");
        }
    }
}

#[cfg(windows)]
fn set_level(webview: &Webview, low: bool, visible: bool) -> Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW as LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL as NORMAL,
        ICoreWebView2_19,
    };
    use windows::core::Interface;

    let label = webview.label().to_owned();
    webview.with_webview(move |platform| {
        // Düşük düzey yalnızca geçiş anında etkili; yinelemek için önce normale dönülür.
        // SAFETY: denetleyici canlı görünüme ait ve çağrı onun iş parçacığında yapılıyor.
        #[allow(unsafe_code)]
        let done = unsafe {
            let controller = platform.controller();
            controller
                .SetIsVisible(visible)
                .and_then(|()| controller.CoreWebView2())
                .and_then(|core| core.cast::<ICoreWebView2_19>())
                .and_then(|core| {
                    core.SetMemoryUsageTargetLevel(NORMAL)?;
                    if low { core.SetMemoryUsageTargetLevel(LOW) } else { Ok(()) }
                })
        };
        match done {
            Ok(()) => tracing::debug!(label, low, visible, "bellek düzeyi"),
            Err(error) => tracing::warn!(%error, label, "bellek düzeyi değiştirilemedi"),
        }
    })?;
    Ok(())
}

#[cfg(not(windows))]
fn set_level(_: &Webview, _: bool, _: bool) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(video_id: &str, shown: bool) -> Scene {
        Scene { ready: true, shown, video_id: Some(video_id.into()) }
    }

    #[test]
    fn lowers_after_each_track_settles_and_renews() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut level = EngineLevel::default();
        assert_eq!(level.next(at(0), scene("a", false)), None);
        assert_eq!(level.next(at(9), scene("a", false)), None);
        assert_eq!(level.next(at(10), scene("a", false)), Some(true));
        assert_eq!(level.next(at(11), scene("a", false)), None);
        assert_eq!(level.next(at(310), scene("a", false)), Some(true));
        assert_eq!(level.next(at(320), scene("b", false)), Some(false));
        assert_eq!(level.next(at(329), scene("b", false)), None);
        assert_eq!(level.next(at(330), scene("b", false)), Some(true));
    }

    #[test]
    fn stays_normal_while_shown_or_loading() {
        let start = Instant::now();
        let later = start + RENEW;
        let mut level = EngineLevel::default();
        assert_eq!(level.next(start, scene("a", true)), None);
        assert_eq!(level.next(later, scene("a", true)), None);
        let loading = Scene { ready: false, shown: false, video_id: None };
        assert_eq!(level.next(later, loading.clone()), None);
        assert_eq!(level.next(later + RENEW, loading), None);
    }
}
