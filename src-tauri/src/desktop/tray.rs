//! Sistem tepsisi simgesi ve menüsü.

use tauri::AppHandle;
use tauri::menu::{MenuBuilder, MenuEvent};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::window;
use crate::engine;
use crate::error::Result;
use crate::i18n::t;
use crate::model::{PlayerCommand, PlayerSnapshot};

const ID: &str = "main";
/// Windows ipucunda bundan uzun metin göstermez.
const TOOLTIP_LIMIT: usize = 120;

pub fn create(app: &AppHandle) -> Result<()> {
    let menu = MenuBuilder::new(app)
        .text("show", t("Show window"))
        .separator()
        .text("toggle", t("Play / Pause"))
        .text("next", t("Next"))
        .text("previous", t("Previous"))
        .separator()
        .text("quit", t("Quit"))
        .build()?;
    let mut builder = TrayIconBuilder::with_id(ID)
        .tooltip("TuneBolt")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu)
        .on_tray_icon_event(on_click);
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Simgenin ipucunda çalan şarkı görünür.
pub fn update(app: &AppHandle, snapshot: &PlayerSnapshot) {
    let Some(tray) = app.tray_by_id(ID) else { return };
    let text = match (&snapshot.title, &snapshot.artist) {
        (Some(title), Some(artist)) => format!("{title} • {artist}"),
        (Some(title), None) => title.clone(),
        _ => "TuneBolt".into(),
    };
    let text: String = text.chars().take(TOOLTIP_LIMIT).collect();
    if let Err(error) = tray.set_tooltip(Some(text)) {
        tracing::warn!(%error, "tepsi ipucu güncellenemedi");
    }
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    let result = match event.id().as_ref() {
        "show" => window::show(app),
        "toggle" => engine::toggle(app),
        "next" => engine::send(app, &PlayerCommand::Next),
        "previous" => engine::send(app, &PlayerCommand::Previous),
        "quit" => {
            app.exit(0);
            Ok(())
        }
        _ => Ok(()),
    };
    if let Err(error) = result {
        tracing::warn!(%error, "tepsi komutu uygulanamadı");
    }
}

fn on_click(tray: &TrayIcon, event: TrayIconEvent) {
    let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event else {
        return;
    };
    if let Err(error) = window::show(tray.app_handle()) {
        tracing::warn!(%error, "pencere tepsiden açılamadı");
    }
}
