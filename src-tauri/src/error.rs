use serde::{Serialize, Serializer};

use crate::i18n::t;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{}", t("The player window was not found"))]
    EngineUnavailable,
    #[error("{}", t("YouTube Music isn't ready yet"))]
    EngineNotReady,
    #[error("{}", t("Invalid player command"))]
    InvalidCommand,
    #[error("{}", t("Couldn't load content from YouTube Music. Check your internet connection and try again."))]
    ContentRequest,
    #[error("{}", t("YouTube Music took too long to respond"))]
    ContentTimeout,
    #[error("{}", t("YouTube Music sent an unexpected response"))]
    UnexpectedContent,
    #[error("{}", t("You need to sign in to do this"))]
    SignInRequired,
    #[error(
        "{}",
        t("The change wasn't saved. The song may already be in the playlist, or the playlist may have changed.")
    )]
    EditRejected,
    #[error("{}: {}", t("Global shortcuts couldn't be turned off"), .0)]
    Shortcut(String),
    #[error("{}: {}", t("Starting with Windows couldn't be changed"), .0)]
    Autostart(String),
    #[error("{}", t("No published release was found."))]
    UpdateNotPublished,
    #[error("{}", t("Couldn't reach the update server. Check your internet connection and try again."))]
    UpdateConnection,
    #[error("{}", t("The downloaded update couldn't be verified, so it wasn't installed."))]
    UpdateRejected,
    #[error("{}: {}", t("The update couldn't be completed"), .0)]
    Update(String),
    #[error("{}", t("Couldn't load synced lyrics"))]
    Lyrics,
    #[error("{}: {}", t("Window error"), .0)]
    Tauri(#[from] tauri::Error),
    #[error("{}: {}", t("Data error"), .0)]
    Json(#[from] serde_json::Error),
    #[error("{}: {}", t("File error"), .0)]
    Io(#[from] std::io::Error),
    #[error("{}: {}", t("Database error"), .0)]
    Database(#[from] rusqlite::Error),
    #[cfg(windows)]
    #[error("{}: {}", t("Windows error"), .0)]
    Windows(#[from] windows::core::Error),
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
