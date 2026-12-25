//! Resmi music.youtube.com oynatıcısını barındıran motor penceresi.

mod health;

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::error::{AppError, Result};
use crate::model::{EngineHealth, EngineReport, PlayerCommand, PlayerSnapshot};
use health::HealthMonitor;

pub const ENGINE_LABEL: &str = "engine";
pub const SNAPSHOT_EVENT: &str = "player://snapshot";
const HOME_URL: &str = "https://music.youtube.com/";
const BRIDGE: &str = include_str!("../../bridge/bridge.js");

/// Aynı WebView2 profilini paylaşan bütün pencereler aynı bağımsız değişkenleri kullanmalı.
/// Zamanlayıcı ve işleyici anahtarları gizliyken yavaşlatmayı, medya özellikleri ise
/// Windows'ta ikinci bir medya oturumu açılmasını önler.
pub const BROWSER_ARGS: &str = "--autoplay-policy=no-user-gesture-required \
    --disable-background-timer-throttling --disable-renderer-backgrounding \
    --disable-backgrounding-occluded-windows \
    --disable-features=msWebOOUI,msPdfOOUI,HardwareMediaKeyHandling,MediaSessionService";

#[derive(Default)]
pub struct EngineState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    snapshot: PlayerSnapshot,
    monitor: HealthMonitor,
}

impl EngineState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        self.lock().snapshot.clone()
    }

    pub fn health(&self) -> EngineHealth {
        self.lock().monitor.current()
    }
}

pub fn create(app: &AppHandle) -> Result<()> {
    let url: Url = HOME_URL.parse().map_err(|_| AppError::EngineUnavailable)?;
    let window = WebviewWindowBuilder::new(app, ENGINE_LABEL, WebviewUrl::External(url))
        .title("YouTube Music")
        .inner_size(1100.0, 760.0)
        .visible(false)
        .additional_browser_args(BROWSER_ARGS)
        .initialization_script(BRIDGE)
        .on_navigation(|url| {
            let allowed = is_allowed_navigation(url);
            if !allowed {
                tracing::warn!(host = url.host_str(), "motorda izin verilmeyen gezinme engellendi");
            }
            allowed
        })
        .on_new_window(|url, _| {
            tracing::info!(host = url.host_str(), "motorun yeni pencere isteği reddedildi");
            NewWindowResponse::Deny
        })
        .build()?;

    // Motor penceresini kapatmak müziği durdurmasın: yalnızca gizlenir.
    let handle = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Err(error) = handle.hide() {
                tracing::error!(%error, "motor penceresi gizlenemedi");
            }
        }
    });
    Ok(())
}

/// Yalnızca YouTube ve Google oturum sayfalarına izin verir.
fn is_allowed_navigation(url: &Url) -> bool {
    if url.as_str() == "about:blank" {
        return true;
    }
    let Some(host) = url.host_str() else { return false };
    let within = |domain: &str| host == domain || host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'));
    url.scheme() == "https" && (within("youtube.com") || within("google.com") || host.starts_with("accounts.google."))
}

pub fn window(app: &AppHandle) -> Result<WebviewWindow> {
    app.get_webview_window(ENGINE_LABEL).ok_or(AppError::EngineUnavailable)
}

pub fn send(app: &AppHandle, command: &PlayerCommand) -> Result<()> {
    if !command.is_valid() {
        return Err(AppError::InvalidCommand);
    }
    if !app.state::<EngineState>().health().ready {
        return Err(AppError::EngineNotReady);
    }
    let json = serde_json::to_string(command)?;
    window(app)?.eval(format!("window.__ytmBridge?.run({json})"))?;
    Ok(())
}

/// Sayfanın kendi ağ katmanıyla içerik ister; yanıt `engine_response` komutuyla gelir.
pub fn request(app: &AppHandle, request: &serde_json::Value) -> Result<()> {
    if !app.state::<EngineState>().health().ready {
        return Err(AppError::EngineNotReady);
    }
    window(app)?.eval(format!("window.__ytmBridge?.request({request})"))?;
    Ok(())
}

/// Köprüden gelen raporu işler ve değiştiyse arayüze yayınlar.
/// Dönen değer, yeni anlık görüntüdür (değişmediyse `None`).
pub fn accept_report(app: &AppHandle, report: EngineReport) -> Result<Option<PlayerSnapshot>> {
    if let Some(error) = &report.error {
        tracing::warn!(%error, "köprü komutu başarısız");
    }
    let state = app.state::<EngineState>();
    let (changed, health) = {
        let mut inner = state.lock();
        inner.monitor.record(Instant::now(), &report);
        let changed = inner.snapshot != report.snapshot;
        inner.snapshot = report.snapshot.clone();
        (changed, inner.monitor.current())
    };
    if health.heartbeats == 1 || health.heartbeats.is_multiple_of(60) {
        tracing::info!(
            ready = health.ready,
            heartbeats = health.heartbeats,
            longest_gap_ms = health.longest_gap_ms,
            stalled_ms = health.stalled_ms,
            playing = report.snapshot.playing,
            position = report.snapshot.position,
            logged_in = report.snapshot.logged_in,
            visible = window(app)?.is_visible().unwrap_or(false),
            "motor durumu"
        );
    }
    #[cfg(debug_assertions)]
    run_debug_checks(app, health.ready);
    if !changed {
        return Ok(None);
    }
    app.emit_to("main", SNAPSHOT_EVENT, &report.snapshot)?;
    Ok(Some(report.snapshot))
}

/// Yalnızca hata ayıklama derlemesi, motor hazır olunca bir kez çalışır.
/// `YTM_TEST_VIDEO`: verilen şarkıyı kısık sesle açar. `YTM_TEST_CONTENT`: içerik isteklerini dener.
#[cfg(debug_assertions)]
fn run_debug_checks(app: &AppHandle, ready: bool) {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ready || DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    if std::env::var_os("YTM_TEST_CONTENT").is_some() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { crate::ytm::self_check(&app).await });
    }
    let Ok(video_id) = std::env::var("YTM_TEST_VIDEO") else { return };
    for command in [PlayerCommand::SetVolume { volume: 10 }, PlayerCommand::Open { video_id }] {
        if let Err(error) = send(app, &command) {
            tracing::error!(%error, "deneme şarkısı açılamadı");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(url: &str) -> bool {
        url.parse().is_ok_and(|url| is_allowed_navigation(&url))
    }

    #[test]
    fn allows_only_youtube_and_google_sign_in() {
        assert!(allowed("https://music.youtube.com/watch?v=x"));
        assert!(allowed("https://accounts.google.com/signin"));
        assert!(allowed("https://accounts.google.com.tr/accounts/SetSID"));
        assert!(!allowed("https://evilyoutube.com/"));
        assert!(!allowed("https://youtube.com.evil.example/"));
        assert!(!allowed("http://music.youtube.com/"));
        assert!(!allowed("file:///C:/Windows"));
    }
}
