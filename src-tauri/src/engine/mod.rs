//! Ana pencerenin içindeki motor: resmi music.youtube.com oynatıcısı.
//!
//! Kendi arayüzümüz de motor da aynı pencerede ayrı birer web görünümüdür. Motor normalde
//! pencerenin görünen alanının dışında durur; klip, reklam ve Google oturum sayfası için
//! arayüzün ayırdığı alana taşınır. Taşımak sayfayı yeniden yüklemez, müzik kesilmez.

#[cfg(debug_assertions)]
mod check;
mod health;

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tauri::webview::{NewWindowResponse, PageLoadEvent, PageLoadPayload, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Rect, Url, Webview, WebviewUrl, WebviewWindow};

use crate::desktop::memory;
use crate::desktop::window::DARK;
use crate::error::{AppError, Result};
use crate::i18n::t;
use crate::model::content::LikeStatus;
use crate::model::{Area, EngineHealth, EngineReport, PlayerCommand, PlayerSnapshot, Queue};
use health::HealthMonitor;

pub const ENGINE_LABEL: &str = "engine";
pub const QUEUE_EVENT: &str = "player://queue";
pub const ERROR_EVENT: &str = "player://error";
pub const SNAPSHOT_EVENT: &str = "player://snapshot";
const HOME_URL: &str = "https://music.youtube.com/";
const BRIDGE: &str = include_str!("../../bridge/bridge.js");
/// Ekran dışındaki yer. Gizlemek yerine taşınır: gizli sayfada site kuyruk satırlarını çizmiyor.
const PARKED: Area = Area { x: -20_000.0, y: 0.0, width: 1100.0, height: 760.0 };
/// Google'ın, herkesin kendi sayfasını koyabildiği adresleri; oturum açarken bunlara gidilmez.
const USER_PAGE_HOSTS: [&str; 5] =
    ["sites.google.com", "docs.google.com", "drive.google.com", "script.google.com", "groups.google.com"];
/// Google'ın çıkış sayfası bu sürede siteye dönmezse motor siteyi kendisi açar.
const SIGN_OUT_LIMIT: Duration = Duration::from_secs(8);

/// Aynı WebView2 profilini paylaşan bütün pencereler aynı bağımsız değişkenleri kullanmalı.
/// Zamanlayıcı ve işleyici anahtarları gizliyken yavaşlatmayı, medya özellikleri ise
/// Windows'ta ikinci bir medya oturumu açılmasını önler.
const BROWSER_ARGS: &str = "--autoplay-policy=no-user-gesture-required \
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
    area: Option<Area>,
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
    SigningOut,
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

    /// Motor şu an arayüzün ayırdığı alanda görünüyor mu?
    pub fn is_shown(&self) -> bool {
        self.lock().area.is_some()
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

pub fn browser_args() -> String {
    // Denemelerin sesi burada kapatılır: Windows'un ses karıştırıcısı ayarı WebView2 kullanan her uygulama için saklar.
    if crate::is_test() { format!("{BROWSER_ARGS} --mute-audio") } else { BROWSER_ARGS.into() }
}

pub fn create(main: &WebviewWindow) -> Result<()> {
    let url: Url = HOME_URL.parse().map_err(|_| AppError::EngineUnavailable)?;
    let builder = WebviewBuilder::new(ENGINE_LABEL, WebviewUrl::External(url))
        .focused(false)
        .background_color(DARK)
        .on_page_load(on_page_load)
        .additional_browser_args(&browser_args())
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
        .on_download(|_, _| {
            tracing::warn!("motorun dosya indirme isteği reddedildi");
            false
        });
    let bounds = bounds(PARKED);
    main.as_ref().window().add_child(builder, bounds.position, bounds.size)?;
    Ok(())
}

fn bounds(area: Area) -> Rect {
    Rect {
        position: LogicalPosition::new(area.x, area.y).into(),
        size: LogicalSize::new(area.width, area.height).into(),
    }
}

/// Motoru verilen alanda gösterir, `None` ise ekran dışına alır.
pub fn place(app: &AppHandle, area: Option<Area>) -> Result<()> {
    if area.is_some_and(|area| !area.is_valid()) {
        return Err(AppError::InvalidCommand);
    }
    let (before, at_google) = {
        let state = app.state::<EngineState>();
        let mut inner = state.lock();
        (std::mem::replace(&mut inner.area, area), inner.sign_in == SignIn::AtGoogle)
    };
    if before == area {
        return Ok(());
    }
    let engine = webview(app)?;
    // Çekilirken boyutu korunur; aynı alana dönünce sayfa yeniden yerleşmez.
    let parked = Area { x: PARKED.x, y: PARKED.y, ..before.unwrap_or(PARKED) };
    engine.set_bounds(bounds(area.unwrap_or(parked)))?;
    if area.is_some() {
        if at_google {
            engine.set_focus()?;
        }
    } else if engine.window().is_focused()?
        && let Some(ui) = app.get_webview("main")
    {
        // Klavye, ekrandan çekilen oynatıcıda kalmasın.
        ui.set_focus()?;
    }
    Ok(())
}

/// Arayüz, Google'ın oturum sayfası yüklenince ona yer açar; arada boş sayfa gösterilmez.
fn on_page_load(engine: Webview, payload: PageLoadPayload<'_>) {
    // Yeni yüklenen sitede sayfanın kalanı gizli değildir; oturumdan dönüşte de görünmemeli.
    if payload.event() == PageLoadEvent::Started && payload.url().host_str() == Some("music.youtube.com") {
        if let Err(error) = place(engine.app_handle(), None) {
            tracing::error!(%error, "motor ekrandan çekilemedi");
        }
        return;
    }
    let at_google = payload.url().host_str().is_some_and(|host| host.starts_with("accounts.google."));
    let state = engine.state::<EngineState>();
    if payload.event() != PageLoadEvent::Finished || !at_google || state.lock().sign_in != SignIn::Requested {
        return;
    }
    // Bu sayfadayken ne çalınabilir ne de içerik istenebilir.
    let snapshot = PlayerSnapshot { signing_in: true, ..PlayerSnapshot::default() };
    if let Err(error) = leave_site(engine.app_handle(), SignIn::AtGoogle, snapshot) {
        tracing::error!(%error, "oturum sayfası gösterilemedi");
    }
}

/// Motor siteden ayrılırken eski çalma durumu arayüzde kalmasın.
fn leave_site(app: &AppHandle, step: SignIn, snapshot: PlayerSnapshot) -> Result<()> {
    {
        let state = app.state::<EngineState>();
        let mut inner = state.lock();
        inner.sign_in = step;
        inner.snapshot = snapshot.clone();
    }
    app.emit_to("main", SNAPSHOT_EVENT, &snapshot)?;
    Ok(())
}

fn navigate_home(app: &AppHandle) -> Result<()> {
    let url: Url = HOME_URL.parse().map_err(|_| AppError::EngineUnavailable)?;
    webview(app)?.navigate(url)?;
    Ok(())
}

/// Bağlantı yokken ya da bir hata yüzünden yüklenemeyen siteyi yeniden açar.
pub fn reopen(app: &AppHandle) -> Result<()> {
    let state = app.state::<EngineState>();
    if state.snapshot().content_ready || state.lock().sign_in != SignIn::Idle {
        return Ok(());
    }
    tracing::info!("site hazır değil, yeniden açılıyor");
    navigate_home(app)
}

/// Motoru, sitenin kendi oturum açma adresine götürür. Parola yalnızca Google'ın sayfasına yazılır.
pub fn sign_in(app: &AppHandle) -> Result<()> {
    let state = app.state::<EngineState>();
    if !state.snapshot().content_ready {
        return Err(AppError::EngineNotReady);
    }
    state.lock().sign_in = SignIn::Requested;
    webview(app)?.eval("window.__ytmBridge?.signIn()")?;
    Ok(())
}

/// Oturum açmaktan vazgeçildiğinde çalmayı sağlayan sayfaya dönülür.
pub fn cancel_sign_in(app: &AppHandle) -> Result<()> {
    if app.state::<EngineState>().lock().sign_in != SignIn::AtGoogle {
        return Ok(());
    }
    leave_site(app, SignIn::Idle, PlayerSnapshot::default())?;
    navigate_home(app)
}

/// Sitenin kendi çıkış adresini açar; Google oradan siteye geri yönlendirir.
pub fn sign_out(app: &AppHandle) -> Result<()> {
    if !app.state::<EngineState>().snapshot().logged_in {
        return Err(AppError::EngineNotReady);
    }
    webview(app)?.eval("window.__ytmBridge?.signOut()")?;
    leave_site(app, SignIn::SigningOut, PlayerSnapshot::default())?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SIGN_OUT_LIMIT).await;
        {
            let state = app.state::<EngineState>();
            let mut inner = state.lock();
            if inner.sign_in != SignIn::SigningOut {
                return;
            }
            inner.sign_in = SignIn::Idle;
        }
        tracing::warn!("çıkış sayfası siteye dönmedi, site yeniden açılıyor");
        if let Err(error) = navigate_home(&app) {
            tracing::error!(%error, "motor YouTube Music'e dönemedi");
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
    let hosts_user_pages = USER_PAGE_HOSTS.iter().any(|domain| within(domain));
    let is_google = within("google.com") && !hosts_user_pages;
    url.scheme() == "https" && (within("youtube.com") || is_google || is_country_sign_in(host))
}

/// Google oturumu ülke adresine de taşır: `accounts.google.de`, `accounts.google.com.tr`, `accounts.google.co.uk`.
fn is_country_sign_in(host: &str) -> bool {
    let Some(ending) = host.strip_prefix("accounts.google.") else { return false };
    let country = ending.strip_prefix("com.").or_else(|| ending.strip_prefix("co.")).unwrap_or(ending);
    country.len() == 2 && country.bytes().all(|byte| byte.is_ascii_lowercase())
}

pub fn webview(app: &AppHandle) -> Result<Webview> {
    app.get_webview(ENGINE_LABEL).ok_or(AppError::EngineUnavailable)
}

pub fn send(app: &AppHandle, command: &PlayerCommand) -> Result<()> {
    if !command.is_valid() {
        return Err(AppError::InvalidCommand);
    }
    if !app.state::<EngineState>().snapshot().ready {
        return Err(AppError::EngineNotReady);
    }
    memory::wake(app);
    let json = serde_json::to_string(command)?;
    webview(app)?.eval(format!("window.__ytmBridge?.run({json})"))?;
    Ok(())
}

/// Çalıyorsa duraklatır, duruyorsa sürdürür.
pub fn toggle(app: &AppHandle) -> Result<()> {
    let playing = app.state::<EngineState>().snapshot().playing;
    send(app, if playing { &PlayerCommand::Pause } else { &PlayerCommand::Play })
}

/// Beğeni, sitenin kendi düğmesine basmadan değiştiği için köprüye ayrıca bildirilir.
pub fn remember_like(app: &AppHandle, video_id: &str, status: LikeStatus) -> Result<()> {
    let json = serde_json::to_string(&(video_id, status))?;
    webview(app)?.eval(format!("window.__ytmBridge?.rememberLike(...{json})"))?;
    Ok(())
}

/// Sayfanın kendi ağ katmanıyla içerik ister; yanıt `engine_response` komutuyla gelir.
pub fn request(app: &AppHandle, request: &serde_json::Value) -> Result<()> {
    if !app.state::<EngineState>().snapshot().content_ready {
        return Err(AppError::EngineNotReady);
    }
    webview(app)?.eval(format!("window.__ytmBridge?.request({request})"))?;
    Ok(())
}

/// Köprüden gelen raporu işler ve değiştiyse arayüze yayınlar.
/// Dönen değer, yeni anlık görüntüdür (değişmediyse `None`).
pub fn accept_report(app: &AppHandle, report: EngineReport) -> Result<Option<PlayerSnapshot>> {
    if let Some(error) = &report.error {
        tracing::warn!(%error, "köprü komutu başarısız");
        app.emit_to("main", ERROR_EVENT, t("YouTube Music couldn't do that"))?;
    }
    if let Some(notice) = &report.notice {
        tracing::info!(%notice, "köprü");
    }
    let state = app.state::<EngineState>();
    // Çıkış sürerken ayrılmakta olan sayfadan gelen eski raporlar oturumu açık gösterir.
    if state.lock().sign_in == SignIn::SigningOut && (report.snapshot.logged_in || !report.snapshot.content_ready) {
        return Ok(None);
    }
    let mut returned = false;
    let (changed, became_ready, health) = {
        let mut inner = state.lock();
        let was_ready = inner.snapshot.ready;
        inner.monitor.record(Instant::now(), &report);
        if matches!(inner.sign_in, SignIn::AtGoogle | SignIn::SigningOut) {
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
            shown = state.lock().area.is_some(),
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
        assert!(allowed("https://accounts.google.co.uk/accounts/SetSID"));
        assert!(allowed("https://accounts.google.de/accounts/SetSID"));
        assert!(allowed("https://myaccount.google.com/"));
        assert!(!allowed("https://accounts.google.example.com/"));
        assert!(!allowed("https://accounts.google.com.example.com/"));
        assert!(!allowed("https://accounts.google.evil/"));
        assert!(!allowed("https://sites.google.com/view/x"));
        assert!(!allowed("https://evilyoutube.com/"));
        assert!(!allowed("https://youtube.com.evil.example/"));
        assert!(!allowed("http://music.youtube.com/"));
        assert!(!allowed("file:///C:/Windows"));
    }
}
