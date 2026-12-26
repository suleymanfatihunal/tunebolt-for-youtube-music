//! Pencere arkadayken de çalışan kısayollar. Medya tuşlarını Windows medya oturumu karşılar.

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use super::window;
use crate::engine;
use crate::error::{AppError, Result};
use crate::i18n::t;
use crate::model::PlayerCommand;

#[derive(Debug, Clone, Copy)]
enum Action {
    Toggle,
    Next,
    Previous,
    ShowWindow,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Toggle => t("Play or pause"),
            Self::Next => t("Next song"),
            Self::Previous => t("Previous song"),
            Self::ShowWindow => t("Show window"),
        }
    }
}

/// Kısayol, ekranda görünen adı ve işi. Türkçe klavyede Ctrl+Alt (AltGr) ile karakter yazan tuşlar kullanılmaz.
const SHORTCUTS: [(&str, &str, Action); 4] = [
    ("ctrl+alt+down", "Down arrow", Action::Toggle),
    ("ctrl+alt+right", "Right arrow", Action::Next),
    ("ctrl+alt+left", "Left arrow", Action::Previous),
    ("ctrl+alt+home", "Home", Action::ShowWindow),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutInfo {
    pub action: &'static str,
    /// Ctrl ve Alt ile birlikte basılan tuş.
    pub key: &'static str,
    /// Açık olduğu halde kapalıysa tuşları başka bir program kullanıyordur.
    pub active: bool,
}

pub fn list(app: &AppHandle) -> Vec<ShortcutInfo> {
    SHORTCUTS
        .into_iter()
        .map(|(keys, key, action)| ShortcutInfo {
            action: action.label(),
            key: t(key),
            active: app.global_shortcut().is_registered(keys),
        })
        .collect()
}

/// Tuşları dolu olan kısayol atlanır, diğerleri çalışır; hangisinin atlandığı ayarlarda görünür.
pub fn set_enabled(app: &AppHandle, enabled: bool) -> Result<()> {
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all().map_err(|error| AppError::Shortcut(error.to_string()))?;
    if !enabled {
        return Ok(());
    }
    for (keys, _, action) in SHORTCUTS {
        let registered = shortcuts.on_shortcut(keys, move |app, _, event| {
            if event.state == ShortcutState::Pressed {
                run(app, action);
            }
        });
        if let Err(error) = registered {
            tracing::warn!(keys, %error, "genel kısayol kaydedilemedi");
        }
    }
    Ok(())
}

fn run(app: &AppHandle, action: Action) {
    let result = match action {
        Action::Toggle => engine::toggle(app),
        Action::Next => engine::send(app, &PlayerCommand::Next),
        Action::Previous => engine::send(app, &PlayerCommand::Previous),
        Action::ShowWindow => window::show(app),
    };
    if let Err(error) = result {
        tracing::warn!(?action, %error, "genel kısayol uygulanamadı");
    }
}
