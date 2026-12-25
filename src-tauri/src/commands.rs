//! Arayüzün ve motorun çağırabildiği komutlar.

use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::desktop::MediaControls;
use crate::engine::{self, EngineState};
use crate::error::Result;
use crate::model::content::Page;
use crate::model::{EngineHealth, EngineReport, PlayerCommand, PlayerSnapshot};
use crate::storage::Storage;
use crate::ytm::{self, Requests};

/// Albüm ve sanatçı sayfaları nadiren değişir; kişisel sayfalar önbelleğe alınmaz.
const PAGE_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// Motor sayfasının çağırabildiği iki komuttan biri; diğeri `engine_response`.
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
