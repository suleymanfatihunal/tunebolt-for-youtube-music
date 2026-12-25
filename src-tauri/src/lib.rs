mod commands;
mod desktop;
mod engine;
mod error;
mod logging;
mod model;

use tauri::{App, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use desktop::MediaControls;
use engine::EngineState;
pub use error::{AppError, Result};

pub fn run() -> Result<()> {
    tauri::Builder::default()
        .manage(EngineState::default())
        .invoke_handler(tauri::generate_handler![
            commands::engine_report,
            commands::player_command,
            commands::set_engine_visible,
            commands::get_snapshot,
            commands::get_health,
        ])
        .setup(|app| setup(app).map_err(Into::into))
        .run(tauri::generate_context!())?;
    Ok(())
}

fn setup(app: &mut App) -> Result<()> {
    app.manage(logging::init(&app.path().app_log_dir()?)?);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "uygulama başladı");

    let main = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("YTM Desktop")
        .inner_size(1280.0, 800.0)
        .min_inner_size(480.0, 400.0)
        .additional_browser_args(engine::BROWSER_ARGS)
        .build()?;
    app.manage(MediaControls::new(app.handle(), &main)?);
    // Medya oturumu durum olarak kaydedilmeden motor rapor göndermemeli.
    engine::create(app.handle())?;

    let handle = app.handle().clone();
    main.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            handle.exit(0);
        }
    });
    Ok(())
}
