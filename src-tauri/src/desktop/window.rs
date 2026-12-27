//! Ana pencerenin görünürlüğü, teması ve mini boyutu.

use std::sync::{Mutex, PoisonError};

use tauri::window::Color;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Size, Window};

use super::memory;
use crate::error::{AppError, Result};
use crate::settings::{self, Theme};

/// Sayfa çizilene kadar görünen renk; verilmezse WebView2 koyu temada da beyaz gösterir.
pub const DARK: Color = Color(3, 3, 3, 255);
const LIGHT: Color = Color(255, 255, 255, 255);
pub const MIN_SIZE: LogicalSize<f64> = LogicalSize::new(480.0, 400.0);
const MINI_SIZE: LogicalSize<f64> = LogicalSize::new(320.0, 464.0);

/// Mini pencereye geçmeden önceki yerleşim.
#[derive(Debug, Clone, Copy)]
struct Placement {
    size: PhysicalSize<u32>,
    position: PhysicalPosition<i32>,
    maximized: bool,
}

#[derive(Default)]
pub struct MiniWindow(Mutex<Option<Placement>>);

fn main(app: &AppHandle) -> Result<Window> {
    app.get_window("main").ok_or(AppError::EngineUnavailable)
}

pub fn show(app: &AppHandle) -> Result<()> {
    let window = main(app)?;
    memory::before_show(app);
    window.show()?;
    window.unminimize()?;
    window.set_focus()?;
    Ok(())
}

/// Tepsideyken veya simge durumundayken kullanıcı pencereyi görmez.
pub fn is_out_of_sight(app: &AppHandle) -> bool {
    is_hidden(app) || main(app).is_ok_and(|window| window.is_minimized().unwrap_or(false))
}

/// Pencere tepside.
pub fn is_hidden(app: &AppHandle) -> bool {
    main(app).is_ok_and(|window| !window.is_visible().unwrap_or(true))
}

pub fn background(theme: Theme) -> Color {
    match theme {
        Theme::Light => LIGHT,
        Theme::Dark | Theme::Auto => DARK,
        // Tasarım temalarının `--bg` değerleri (src/lib/styles/themes).
        Theme::Glass => Color(17, 24, 27, 255),
        Theme::Vinyl => Color(27, 19, 13, 255),
        Theme::Magazine => Color(244, 239, 230, 255),
        Theme::Stereo => Color(23, 24, 26, 255),
    }
}

pub fn native_theme(theme: Theme) -> Option<tauri::Theme> {
    match theme {
        Theme::Light | Theme::Magazine => Some(tauri::Theme::Light),
        Theme::Auto => None,
        Theme::Dark | Theme::Glass | Theme::Vinyl | Theme::Stereo => Some(tauri::Theme::Dark),
    }
}

pub fn set_theme(app: &AppHandle, theme: Theme) -> Result<()> {
    main(app)?.set_theme(native_theme(theme))?;
    Ok(())
}

pub fn set_always_on_top(app: &AppHandle, on_top: bool) -> Result<()> {
    main(app)?.set_always_on_top(on_top)?;
    Ok(())
}

/// Aynı pencereyi küçültür; ikinci bir pencere ve sayfa bellek harcamaz.
pub fn set_mini(app: &AppHandle, mini: bool) -> Result<()> {
    let window = main(app)?;
    let state = app.state::<MiniWindow>();
    let mut saved = state.0.lock().unwrap_or_else(PoisonError::into_inner);
    if mini == saved.is_some() {
        return Ok(());
    }
    if let Some(before) = saved.take() {
        window.set_min_size(Some(MIN_SIZE))?;
        window.set_resizable(true)?;
        window.set_maximizable(true)?;
        window.set_size(before.size)?;
        window.set_position(before.position)?;
        if before.maximized {
            window.maximize()?;
        }
        window.set_always_on_top(settings::current(app).always_on_top)?;
        return Ok(());
    }
    let maximized = window.is_maximized()?;
    if maximized {
        window.unmaximize()?;
    }
    *saved = Some(Placement { size: window.inner_size()?, position: window.outer_position()?, maximized });
    window.set_min_size(None::<Size>)?;
    window.set_size(MINI_SIZE)?;
    window.set_resizable(false)?;
    window.set_maximizable(false)?;
    window.set_always_on_top(true)?;
    Ok(())
}
