//! Arayüzün ve motorun çağırabildiği komutlar.

use std::time::Duration;

use serde_json::Value;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::desktop::shortcuts::{self, ShortcutInfo};
use crate::desktop::update::{self, UpdateInfo};
use crate::desktop::{MediaControls, memory, notify, tray, window};
use crate::engine::{self, EngineState};
use crate::error::Result;
use crate::lyrics::{self, Line};
use crate::model::content::{
    Account, LikeStatus, Lyrics, Page, PlayTarget, PlaylistEdit, PlaylistOption, Privacy, Track, TrackTabs,
};
use crate::model::{Area, EngineHealth, EngineReport, PlayerCommand, PlayerSnapshot, Queue};
use crate::settings::{self, Settings};
use crate::storage::Storage;
use crate::ytm::{self, Requests};

/// Albüm ve sanatçı sayfaları nadiren değişir; bu süre içinde yeniden istenmez.
const FRESH_LIFETIME: Duration = Duration::from_secs(60 * 60);
/// Her sayfanın son hali, yenisi gelene kadar hemen gösterilmek üzere saklanır.
const SAVED_LIFETIME: Duration = Duration::from_secs(14 * 24 * 60 * 60);
const FRESH: &str = "page:";
const SAVED: &str = "saved:";
const SIGNED_IN: &str = "signedIn";

// Motor sayfası yalnızca `engine_` ile başlayan komutları çağırabilir.

#[tauri::command]
pub fn engine_report(
    app: AppHandle,
    state: State<'_, EngineState>,
    storage: State<'_, Storage>,
    media: State<'_, MediaControls>,
    report: EngineReport,
) -> Result<()> {
    let changed = engine::accept_report(&app, report)?;
    if state.account_changed() {
        let logged_in = state.snapshot().logged_in;
        // Açılışta aynı hesap görülürse saklanan sayfalar korunur.
        if storage.setting::<bool>(SIGNED_IN)? != Some(logged_in) {
            storage.clear_cache()?;
            storage.set_setting(SIGNED_IN, &logged_in)?;
        }
    }
    if let Some(snapshot) = changed {
        media.update(&snapshot);
        notify::track(&app, &snapshot);
        tray::update(&app, &snapshot);
    }
    memory::update(&app);
    Ok(())
}

#[tauri::command]
pub fn player_command(app: AppHandle, command: PlayerCommand) -> Result<()> {
    engine::send(&app, &command)
}

#[tauri::command]
pub async fn reopen_engine(app: AppHandle) -> Result<()> {
    engine::reopen(&app)
}

#[tauri::command]
pub async fn sign_in(app: AppHandle) -> Result<()> {
    engine::sign_in(&app)
}

#[tauri::command]
pub async fn cancel_sign_in(app: AppHandle) -> Result<()> {
    engine::cancel_sign_in(&app)
}

#[tauri::command]
pub async fn sign_out(app: AppHandle, storage: State<'_, Storage>) -> Result<()> {
    engine::sign_out(&app)?;
    // Bilgisayarı sonra kullanan kişi önceki hesabın aramalarını görmesin.
    storage.clear_searches()
}

/// Hesap adı ve resmi yalnızca bellekte tutulur; önbelleğe ve günlüğe yazılmaz.
#[tauri::command]
pub async fn get_account(app: AppHandle) -> Result<Account> {
    ytm::account(&app).await
}

/// Resmi oynatıcıyı arayüzün ayırdığı alana yerleştirir; `None` ekran dışına alır.
#[tauri::command]
pub async fn place_engine(app: AppHandle, area: Option<Area>) -> Result<()> {
    engine::place(&app, area)
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Settings {
    settings::current(&app)
}

#[tauri::command]
pub async fn get_shortcuts(app: AppHandle) -> Vec<ShortcutInfo> {
    shortcuts::list(&app)
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, settings: Settings) -> Result<()> {
    settings::save(&app, &settings)
}

#[tauri::command]
pub async fn set_mini(app: AppHandle, mini: bool) -> Result<()> {
    window::set_mini(&app, mini)
}

#[tauri::command]
pub fn get_snapshot(state: State<'_, EngineState>) -> PlayerSnapshot {
    state.snapshot()
}

#[tauri::command]
pub fn get_health(state: State<'_, EngineState>) -> EngineHealth {
    state.health()
}

#[tauri::command]
pub fn engine_response(requests: State<'_, Requests>, id: u64, body: Option<Value>, error: Option<String>) {
    requests.resolve(id, body.ok_or_else(|| error.unwrap_or_else(|| "boş yanıt".into())));
}

fn page_key(prefix: &str, browse_id: &str, params: Option<&str>) -> String {
    format!("{prefix}{browse_id}:{}", params.unwrap_or_default())
}

fn stored_page(storage: &Storage, key: &str) -> Result<Option<Page>> {
    Ok(storage.cached(key)?.and_then(|json| serde_json::from_str(&json).ok()))
}

/// Sayfanın bilgisayarda saklanan son hali; motor hazır olmadan da okunabilir.
#[tauri::command]
pub async fn get_saved_page(
    storage: State<'_, Storage>,
    browse_id: String,
    params: Option<String>,
) -> Result<Option<Page>> {
    stored_page(&storage, &page_key(SAVED, &browse_id, params.as_deref()))
}

#[tauri::command]
pub async fn get_page(
    app: AppHandle,
    storage: State<'_, Storage>,
    browse_id: String,
    params: Option<String>,
) -> Result<Page> {
    let stays_fresh = browse_id.starts_with("MPREb_") || browse_id.starts_with("UC");
    let key = page_key(FRESH, &browse_id, params.as_deref());
    if stays_fresh && let Some(page) = stored_page(&storage, &key)? {
        return Ok(page);
    }
    let page = ytm::page(&app, &browse_id, params.as_deref()).await?;
    let json = serde_json::to_string(&page)?;
    if stays_fresh {
        storage.cache(&key, &json, FRESH_LIFETIME)?;
    }
    storage.cache(&page_key(SAVED, &browse_id, params.as_deref()), &json, SAVED_LIFETIME)?;
    Ok(page)
}

#[tauri::command]
pub async fn get_continuation(app: AppHandle, token: String) -> Result<Page> {
    ytm::continuation(&app, &token).await
}

#[tauri::command]
pub async fn search(
    app: AppHandle,
    storage: State<'_, Storage>,
    query: String,
    params: Option<String>,
) -> Result<Page> {
    storage.add_search(&query)?;
    ytm::search(&app, query.trim(), params.as_deref()).await
}

#[tauri::command]
pub async fn search_suggestions(app: AppHandle, input: String) -> Result<Vec<String>> {
    ytm::suggestions(&app, &input).await
}

#[tauri::command]
pub fn search_history(storage: State<'_, Storage>) -> Result<Vec<String>> {
    storage.searches()
}

#[tauri::command]
pub fn remove_search(storage: State<'_, Storage>, query: String) -> Result<()> {
    storage.remove_search(&query)
}

#[tauri::command]
pub fn engine_queue(app: AppHandle, queue: Queue) -> Result<()> {
    engine::accept_queue(&app, queue)
}

#[tauri::command]
pub fn get_queue(state: State<'_, EngineState>) -> Queue {
    state.queue()
}

#[tauri::command]
pub async fn get_track_tabs(app: AppHandle, video_id: String) -> Result<TrackTabs> {
    ytm::track_tabs(&app, &video_id).await
}

#[tauri::command]
pub async fn get_lyrics(app: AppHandle, browse_id: String) -> Result<Option<Lyrics>> {
    ytm::lyrics(&app, &browse_id).await
}

/// Ayar kapalıysa başka bir siteye istek gitmez.
#[tauri::command]
pub async fn get_synced_lyrics(storage: State<'_, Storage>, track: Track) -> Result<Option<Vec<Line>>> {
    if !settings::load(&storage).synced_lyrics {
        return Ok(None);
    }
    lyrics::synced(&track).await
}

// Aşağıdakiler kullanıcının hesabını değiştirir. Albüm ve sanatçı sayfaları eski durumu göstermesin diye yeniden istenir.

#[tauri::command]
pub async fn set_like(
    app: AppHandle,
    storage: State<'_, Storage>,
    target: PlayTarget,
    status: LikeStatus,
) -> Result<()> {
    ytm::set_like(&app, &target, status).await?;
    if let Some(video_id) = &target.video_id {
        engine::remember_like(&app, video_id, status)?;
    }
    storage.forget(FRESH)
}

#[tauri::command]
pub async fn set_subscription(
    app: AppHandle,
    storage: State<'_, Storage>,
    channel_id: String,
    subscribed: bool,
) -> Result<()> {
    ytm::set_subscription(&app, &channel_id, subscribed).await?;
    storage.forget(FRESH)
}

#[tauri::command]
pub async fn get_playlist_options(app: AppHandle, video_id: String) -> Result<Vec<PlaylistOption>> {
    ytm::playlist_options(&app, &video_id).await
}

#[tauri::command]
pub async fn create_playlist(
    app: AppHandle,
    title: String,
    description: String,
    privacy: Privacy,
    video_id: Option<String>,
) -> Result<String> {
    ytm::create_playlist(&app, &title, &description, privacy, video_id.as_deref()).await
}

#[tauri::command]
pub async fn delete_playlist(app: AppHandle, playlist_id: String) -> Result<()> {
    ytm::delete_playlist(&app, &playlist_id).await
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>> {
    update::check(&app).await
}

#[tauri::command]
pub async fn install_update(app: AppHandle, progress: Channel<u64>) -> Result<()> {
    update::install(&app, &progress).await
}

#[tauri::command]
pub async fn edit_playlist(app: AppHandle, playlist_id: String, edit: PlaylistEdit) -> Result<()> {
    ytm::edit_playlist(&app, &playlist_id, &edit).await
}
