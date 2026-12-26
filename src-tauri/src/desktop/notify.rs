//! Windows bildirimleri.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use super::window;
use crate::i18n::t;
use crate::model::PlayerSnapshot;
use crate::settings;
use crate::storage::Storage;

const TRAY_HINT_SHOWN: &str = "trayHintShown";

/// Son görülen şarkı; aynı şarkı iki kez bildirilmez.
#[derive(Default)]
pub struct LastTrack(Mutex<Option<(String, String)>>);

pub fn track(app: &AppHandle, snapshot: &PlayerSnapshot) {
    let (Some(title), Some(artist)) = (&snapshot.title, &snapshot.artist) else { return };
    if !snapshot.playing || snapshot.ad_playing {
        return;
    }
    let track = (title.clone(), artist.clone());
    let state = app.state::<LastTrack>();
    let is_new = state.0.lock().unwrap_or_else(PoisonError::into_inner).replace(track.clone()) != Some(track);
    if is_new && window::is_out_of_sight(app) && settings::load(&app.state::<Storage>()).notifications {
        show(app, title, artist);
    }
}

/// Pencere ilk kez tepsiye alınırken uygulamanın kapanmadığı bir kez söylenir.
pub fn tray_hint(app: &AppHandle) {
    let storage = app.state::<Storage>();
    if storage.setting::<bool>(TRAY_HINT_SHOWN).ok().flatten() == Some(true) {
        return;
    }
    show(app, t("TuneBolt is still running"), t("To close it, right-click the tray icon and choose Quit."));
    if let Err(error) = storage.set_setting(TRAY_HINT_SHOWN, &true) {
        tracing::warn!(%error, "tepsi ipucu kaydedilemedi");
    }
}

fn show(app: &AppHandle, title: &str, body: &str) {
    // Gizli denemeler kullanıcının ekranında bildirim göstermesin.
    if crate::is_test() {
        return;
    }
    if let Err(error) = app.notification().builder().title(title).body(body).show() {
        tracing::warn!(%error, "bildirim gösterilemedi");
    }
}
