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
    #[error("YouTube Music'ten içerik alınamadı. İnternet bağlantını denetleyip yeniden dene.")]
    ContentRequest,
    #[error("YouTube Music zamanında yanıt vermedi")]
    ContentTimeout,
    #[error("YouTube Music beklenmeyen bir yanıt gönderdi")]
    UnexpectedContent,
    #[error("Bunun için oturum açman gerekiyor")]
    SignInRequired,
    #[error("Değişiklik kaydedilmedi. Şarkı zaten listede olabilir ya da liste değişmiş olabilir.")]
    EditRejected,
    #[error("Genel kısayollar kapatılamadı: {0}")]
    Shortcut(String),
    #[error("Bilgisayarla birlikte başlatma ayarlanamadı: {0}")]
    Autostart(String),
    #[error("Yayınlanmış bir sürüm bulunamadı.")]
    UpdateNotPublished,
    #[error("Güncelleme sunucusuna ulaşılamadı. İnternet bağlantını denetleyip yeniden dene.")]
    UpdateConnection,
    #[error("İndirilen güncelleme doğrulanamadı, bu yüzden kurulmadı.")]
    UpdateRejected,
    #[error("Güncelleme tamamlanamadı: {0}")]
    Update(String),
    #[error("Pencere hatası: {0}")]
    Tauri(#[from] tauri::Error),
    #[error("Veri hatası: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Dosya hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error("Veritabanı hatası: {0}")]
    Database(#[from] rusqlite::Error),
    #[cfg(windows)]
    #[error("Windows hatası: {0}")]
    Windows(#[from] windows::core::Error),
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
