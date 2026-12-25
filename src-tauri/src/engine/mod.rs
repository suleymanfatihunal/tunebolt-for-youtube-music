//! Resmi music.youtube.com oynatıcısını barındıran motor penceresi.

#[cfg(debug_assertions)]
mod check;
mod health;

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tauri::webview::{NewWindowResponse, PageLoadEvent, PageLoadPayload};
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::error::{AppError, Result};
use crate::model::content::LikeStatus;
use crate::model::{EngineHealth, EngineReport, PlayerCommand, PlayerSnapshot, Queue};
use health::HealthMonitor;

pub const ENGINE_LABEL: &str = "engine";
pub const QUEUE_EVENT: &str = "player://queue";
pub const ERROR_EVENT: &str = "player://error";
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
    queue: Queue,
    monitor: HealthMonitor,
    sign_in: SignIn,
    account: Option<bool>,
}

/// Oturum açma adımları. Köprü yalnızca music.youtube.com'da çalıştığı için,
/// Google sayfası görüldükten sonraki ilk rapor dönüldüğünü gösterir.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum SignIn {
    #[default]
    Idle,
    Requested,
    AtGoogle,
}

impl EngineState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        self.lock().snapshot.clone()
    }

    pub fn queue(&self) -> Queue {
        self.lock().queue.clone()
    }

    /// Oturum durumu son hazır rapordan beri değiştiyse (veya ilk kez öğrenildiyse) `true`.
    pub fn account_changed(&self) -> bool {
        let mut inner = self.lock();
        let now = inner.snapshot.ready.then_some(inner.snapshot.logged_in);
        now.is_some() && std::mem::replace(&mut inner.account, now) != now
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
        .background_color(crate::BACKGROUND)
        .on_page_load(show_sign_in_page)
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
            // Oturum açmaktan vazgeçildiyse çalmayı sağlayan sayfaya dönülür.
            let state = handle.state::<EngineState>();
            if std::mem::take(&mut state.lock().sign_in) != SignIn::Idle {
                navigate_home(&handle);
            }
        }
    });
    Ok(())
}

/// Google'ın oturum sayfası yüklenince pencere görünür olur; arada boş sayfa gösterilmez.
fn show_sign_in_page(window: WebviewWindow, payload: PageLoadPayload<'_>) {
    let at_google = payload.url().host_str().is_some_and(|host| host.starts_with("accounts.google."));
    if payload.event() != PageLoadEvent::Finished || !at_google {
        return;
    }
    let state = window.state::<EngineState>();
    if state.lock().sign_in != SignIn::Requested {
        return;
    }
    // Bu sayfadayken ne çalınabilir ne de içerik istenebilir.
    let snapshot = {
        let mut inner = state.lock();
        inner.sign_in = SignIn::AtGoogle;
        inner.snapshot = PlayerSnapshot::default();
        inner.snapshot.clone()
    };
    let shown = window
        .emit_to("main", SNAPSHOT_EVENT, &snapshot)
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        tracing::error!(%error, "oturum sayfası gösterilemedi");
    }
}

fn navigate_home(window: &WebviewWindow) {
    let result = HOME_URL.parse().map_err(|_| AppError::EngineUnavailable);
    if let Err(error) = result.and_then(|url| Ok(window.navigate(url)?)) {
        tracing::error!(%error, "motor YouTube Music'e dönemedi");
    }
}

/// Motoru, sitenin kendi oturum açma adresine götürür. Parola yalnızca Google'ın sayfasına yazılır.
pub fn sign_in(app: &AppHandle) -> Result<()> {
    let state = app.state::<EngineState>();
    if !state.snapshot().content_ready {
        return Err(AppError::EngineNotReady);
    }
    let engine = window(app)?;
    if state.lock().sign_in == SignIn::AtGoogle {
        engine.show()?;
        engine.set_focus()?;
        return Ok(());
    }
    state.lock().sign_in = SignIn::Requested;
    engine.eval("window.__ytmBridge?.signIn()")?;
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
    if !app.state::<EngineState>().snapshot().ready {
        return Err(AppError::EngineNotReady);
    }
    let json = serde_json::to_string(command)?;
    window(app)?.eval(format!("window.__ytmBridge?.run({json})"))?;
    Ok(())
}

/// Beğeni, sitenin kendi düğmesine basmadan değiştiği için köprüye ayrıca bildirilir.
pub fn remember_like(app: &AppHandle, video_id: &str, status: LikeStatus) -> Result<()> {
    let json = serde_json::to_string(&(video_id, status))?;
    window(app)?.eval(format!("window.__ytmBridge?.rememberLike(...{json})"))?;
    Ok(())
}

/// Sayfanın kendi ağ katmanıyla içerik ister; yanıt `engine_response` komutuyla gelir.
pub fn request(app: &AppHandle, request: &serde_json::Value) -> Result<()> {
    if !app.state::<EngineState>().snapshot().content_ready {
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
        app.emit_to("main", ERROR_EVENT, "YouTube Music bu işlemi yapamadı")?;
    }
    if let Some(notice) = &report.notice {
        tracing::info!(%notice, "köprü");
    }
    let state = app.state::<EngineState>();
    let mut returned = false;
    let (changed, became_ready, health) = {
        let mut inner = state.lock();
        let was_ready = inner.snapshot.ready;
        inner.monitor.record(Instant::now(), &report);
        if inner.sign_in == SignIn::AtGoogle {
            inner.sign_in = SignIn::Idle;
            returned = true;
        }
        let changed = inner.snapshot != report.snapshot;
        inner.snapshot = report.snapshot.clone();
        (changed, !was_ready && report.snapshot.ready, inner.monitor.current())
    };
    if became_ready {
        tracing::info!("motor çalmaya hazır");
    }
    if returned {
        tracing::info!(logged_in = report.snapshot.logged_in, "oturum sayfasından dönüldü");
        window(app)?.hide()?;
        if let Some(main) = app.get_webview_window("main") {
            main.set_focus()?;
        }
    }
    if health.heartbeats == 1 || health.heartbeats.is_multiple_of(60) {
        tracing::info!(
            ready = report.snapshot.ready,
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
    check::run_once(app, report.snapshot.ready);
    if !changed {
        return Ok(None);
    }
    app.emit_to("main", SNAPSHOT_EVENT, &report.snapshot)?;
    Ok(Some(report.snapshot))
}

pub fn accept_queue(app: &AppHandle, queue: Queue) -> Result<()> {
    app.emit_to("main", QUEUE_EVENT, &queue)?;
    app.state::<EngineState>().lock().queue = queue;
    Ok(())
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
