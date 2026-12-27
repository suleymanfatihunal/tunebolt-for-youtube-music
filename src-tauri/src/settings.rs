//! Kullanıcının seçtiği uygulama ayarları.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::desktop::{autostart, shortcuts, window};
use crate::error::Result;
use crate::storage::Storage;

const KEY: &str = "settings";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    /// Windows'un temasını izler.
    Auto,
    /// Bundan sonrakilerin tasarımı arayüzdedir (src/lib/styles/themes).
    Glass,
    Vinyl,
    Magazine,
    Stereo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: Theme,
    /// Pencere kapatılınca müzik tepside sürer.
    pub close_to_tray: bool,
    pub always_on_top: bool,
    /// Pencere görünmüyorken yeni şarkıyı bildirir.
    pub notifications: bool,
    pub shortcuts: bool,
    /// Satır zamanlarını LRCLIB'den ister.
    pub synced_lyrics: bool,
    /// Kaydı Windows'ta durur; burada yalnızca son bilinen değeri vardır.
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            close_to_tray: true,
            always_on_top: false,
            notifications: true,
            // Genel kısayollar başka programlarla çakışabilir; kullanıcı açar.
            shortcuts: false,
            synced_lyrics: true,
            autostart: false,
        }
    }
}

/// Okunamayan ayarlar uygulamanın açılmasını engellemez.
pub fn load(storage: &Storage) -> Settings {
    storage
        .setting(KEY)
        .inspect_err(|error| tracing::warn!(%error, "ayarlar okunamadı, varsayılanlar kullanılacak"))
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn current(app: &AppHandle) -> Settings {
    let mut settings = load(&app.state::<Storage>());
    settings.autostart = autostart::is_enabled(app).unwrap_or(settings.autostart);
    settings
}

/// Değişen ayarları uygular; biri uygulanamazsa hiçbiri kaydedilmez.
pub fn save(app: &AppHandle, settings: &Settings) -> Result<()> {
    let before = current(app);
    if settings.shortcuts != before.shortcuts {
        shortcuts::set_enabled(app, settings.shortcuts)?;
    }
    if settings.autostart != before.autostart {
        autostart::set_enabled(app, settings.autostart)?;
    }
    if settings.theme != before.theme {
        window::set_theme(app, settings.theme)?;
    }
    if settings.always_on_top != before.always_on_top {
        window::set_always_on_top(app, settings.always_on_top)?;
    }
    app.state::<Storage>().set_setting(KEY, settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_keep_their_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"theme":"auto"}"#).unwrap_or_default();
        assert_eq!(settings, Settings { theme: Theme::Auto, ..Settings::default() });
    }
}
