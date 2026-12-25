//! Arayüzün ve motorun çağırabildiği komutlar.

use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::desktop::MediaControls;
use crate::engine::{self, EngineState};
use crate::error::Result;
use crate::model::content::{Lyrics, Page, TrackTabs};
use crate::model::{EngineHealth, EngineReport, PlayerCommand, PlayerSnapshot, Queue};
use crate::storage::Storage;
use crate::ytm::{self, Requests};

/// Albüm ve sanatçı sayfaları nadiren değişir; kişisel sayfalar önbelleğe alınmaz.
const PAGE_LIFETIME: Duration = Duration::from_secs(60 * 60);

// Motor sayfası yalnızca `engine_` ile başlayan komutları çağırabilir.

#[tauri::command]
pub fn engine_report(
    app: AppHandle,
    state: State<'_, EngineState>,
    storage: State<'_, Storage>,
    media: State<'_, MediaControls>,
    report: EngineReport,
) -> Result<()> {
    let was_logged_in = state.snapshot().logged_in;
    if let Some(snapshot) = engine::accept_report(&app, report)? {
        if snapshot.logged_in != was_logged_in {
            storage.clear_cache()?;
        }
        media.update(&snapshot);
    }
    Ok(())
}

#[tauri::command]
pub fn player_command(app: AppHandle, command: PlayerCommand) -> Result<()> {
    engine::send(&app, &command)
}

#[tauri::command]
pub async fn set_engine_visible(app: AppHandle, visible: bool) -> Result<()> {
    let window = engine::window(&app)?;
    crate::desktop::set_low_memory(&window, !visible);
    if visible {
        window.show()?;
        window.set_focus()?;
    } else {
        window.hide()?;
    }
    Ok(())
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

#[tauri::command]
pub async fn get_page(
    app: AppHandle,
    storage: State<'_, Storage>,
    browse_id: String,
    params: Option<String>,
) -> Result<Page> {
    let cacheable = browse_id.starts_with("MPREb_") || browse_id.starts_with("UC");
    let key = format!("page:{browse_id}:{}", params.as_deref().unwrap_or_default());
    if cacheable
        && let Some(json) = storage.cached(&key)?
        && let Ok(page) = serde_json::from_str(&json)
    {
        return Ok(page);
    }
    let page = ytm::page(&app, &browse_id, params.as_deref()).await?;
    if cacheable {
        storage.cache(&key, &serde_json::to_string(&page)?, PAGE_LIFETIME)?;
    }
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
