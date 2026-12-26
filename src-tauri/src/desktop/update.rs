//! Uygulama güncellemesi. Yeni sürümler GitHub'daki yayınlardan gelir ve ancak imzası tutarsa kurulur.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::error::{AppError, Result};

const CHECK_TIMEOUT: Duration = Duration::from_secs(20);

/// Son denetimde bulunan, kullanıcının onayını bekleyen sürüm.
#[derive(Default)]
pub struct FoundUpdate(Mutex<Option<Update>>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

fn describe(error: Error) -> AppError {
    tracing::warn!(%error, "güncelleme tamamlanamadı");
    match error {
        Error::ReleaseNotFound => AppError::UpdateNotPublished,
        Error::Reqwest(_) | Error::Network(_) => AppError::UpdateConnection,
        Error::Minisign(_)
        | Error::SignatureUtf8(_)
        | Error::Base64(_)
        | Error::MissingSignedVersion
        | Error::SignedVersionMismatch { .. } => AppError::UpdateRejected,
        other => AppError::Update(other.to_string()),
    }
}

/// Güncel sürüm kullanılıyorsa `None` döner.
pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>> {
    let updater = app.updater_builder().timeout(CHECK_TIMEOUT).build().map_err(describe)?;
    let found = updater.check().await.map_err(describe)?.map(|mut update| {
        // Denetimin süresi, büyük olan kurulum dosyasının inmesine yetmeyebilir.
        update.timeout = None;
        update
    });
    let info = found.as_ref().map(|update| UpdateInfo { version: update.version.clone(), notes: update.body.clone() });
    tracing::info!(found = ?info.as_ref().map(|info| &info.version), "güncelleme denetlendi");
    *app.state::<FoundUpdate>().0.lock().unwrap_or_else(PoisonError::into_inner) = found;
    Ok(info)
}

/// Bulunan sürümü indirir ve kurar; `progress` yüzde bildirir. Kurulum başlayınca uygulama kapanır, bitince açılır.
pub async fn install(app: &AppHandle, progress: &Channel<u64>) -> Result<()> {
    let update = app.state::<FoundUpdate>().0.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let update = update.ok_or(AppError::UpdateNotPublished)?;
    let (mut received, mut reported) = (0, 0);
    let on_chunk = |length: usize, total: Option<u64>| {
        received += length as u64;
        let percent = total.filter(|&total| total > 0).map_or(0, |total| (received * 100 / total).min(100));
        if percent > reported {
            reported = percent;
            // Ayarlar penceresi kapatılmış olabilir; indirme sürer.
            let _ = progress.send(percent);
        }
    };
    let installer = update.download(on_chunk, || ()).await.map_err(describe)?;
    tracing::info!(version = update.version, "güncelleme kuruluyor");
    update.install(installer).map_err(describe)
}
