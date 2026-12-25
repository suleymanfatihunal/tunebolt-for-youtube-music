//! Bilgisayarla birlikte başlama.

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

use crate::error::{AppError, Result};

/// Windows ile birlikte başlayınca pencere açılmaz, uygulama tepside bekler.
pub const HIDDEN_ARG: &str = "--hidden";

pub fn is_enabled(app: &AppHandle) -> Option<bool> {
    app.autolaunch().is_enabled().inspect_err(|error| tracing::warn!(%error, "otomatik başlatma durumu okunamadı")).ok()
}

pub fn set_enabled(app: &AppHandle, enabled: bool) -> Result<()> {
    let manager = app.autolaunch();
    let result = if enabled { manager.enable() } else { manager.disable() };
    result.map_err(|error| AppError::Autostart(error.to_string()))
}

pub fn started_hidden() -> bool {
    std::env::args().any(|argument| argument == HIDDEN_ARG)
}
