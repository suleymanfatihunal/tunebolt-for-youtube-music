//! Pencere arkadayken de çalışan kısayollar. Medya tuşlarını Windows medya oturumu karşılar.

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use super::window;
use crate::engine;
use crate::error::{AppError, Result};
use crate::model::PlayerCommand;

#[derive(Debug, Clone, Copy)]
enum Action {
    Toggle,
    Next,
    Previous,
    ShowWindow,
}

/// Türkçe klavyede Ctrl+Alt (AltGr) ile karakter yazan tuşlar kullanılmaz. Arayüzdeki listeyle aynı olmalı.
const SHORTCUTS: [(&str, Action); 4] = [
    ("ctrl+alt+space", Action::Toggle),
    ("ctrl+alt+right", Action::Next),
    ("ctrl+alt+left", Action::Previous),
    ("ctrl+alt+home", Action::ShowWindow),
];

pub fn set_enabled(app: &AppHandle, enabled: bool) -> Result<()> {
    let shortcuts = app.global_shortcut();
    if !enabled {
        return shortcuts.unregister_all().map_err(|error| AppError::Shortcut(error.to_string()));
    }
    for (keys, action) in SHORTCUTS {
        let registered = shortcuts.on_shortcut(keys, move |app, _, event| {
            if event.state == ShortcutState::Pressed {
                run(app, action);
            }
        });
        if let Err(error) = registered {
            tracing::warn!(keys, %error, "genel kısayol kaydedilemedi");
            if let Err(error) = shortcuts.unregister_all() {
                tracing::warn!(%error, "genel kısayollar geri alınamadı");
            }
            return Err(AppError::ShortcutTaken(keys));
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
