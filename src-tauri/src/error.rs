use serde::{Serialize, Serializer};

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Oynatıcı penceresi bulunamadı")]
    EngineUnavailable,
    #[error("YouTube Music henüz hazır değil")]
    EngineNotReady,
    #[error("Geçersiz oynatıcı komutu")]
    InvalidCommand,
    #[error("Pencere hatası: {0}")]
    Tauri(#[from] tauri::Error),
    #[error("Veri hatası: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Dosya hatası: {0}")]
    Io(#[from] std::io::Error),
    #[cfg(windows)]
    #[error("Windows hatası: {0}")]
    Windows(#[from] windows::core::Error),
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
