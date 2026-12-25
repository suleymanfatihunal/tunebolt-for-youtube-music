//! Arayüzün ve motorun çağırabildiği komutlar.

use tauri::{AppHandle, State};

use crate::desktop::MediaControls;
use crate::engine::{self, EngineState};
use crate::error::Result;
use crate::model::{EngineHealth, EngineReport, PlayerCommand, PlayerSnapshot};

/// Motor sayfasının çağırabildiği tek komut.
#[tauri::command]
pub fn engine_report(app: AppHandle, media: State<'_, MediaControls>, report: EngineReport) -> Result<()> {
    if let Some(snapshot) = engine::accept_report(&app, report)? {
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
