mod commands;
mod desktop;
mod engine;
mod error;
mod logging;
mod model;
mod storage;
mod ytm;

use tauri::window::Color;
use tauri::{App, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use desktop::MediaControls;
use engine::EngineState;
pub use error::{AppError, Result};
use storage::Storage;

/// Sayfa çizilene kadar görünen renk; verilmezse WebView2 beyaz gösterir.
const BACKGROUND: Color = Color(3, 3, 3, 255);

pub fn run() -> Result<()> {
    tauri::Builder::default()
        .manage(EngineState::default())
        .manage(ytm::Requests::default())
        .invoke_handler(tauri::generate_handler![
            commands::engine_report,
            commands::engine_response,
            commands::engine_queue,
            commands::player_command,
            commands::sign_in,
            commands::get_snapshot,
            commands::get_health,
            commands::get_page,
            commands::get_saved_page,
            commands::get_queue,
            commands::get_track_tabs,
            commands::get_lyrics,
            commands::get_continuation,
            commands::search,
            commands::search_suggestions,
            commands::search_history,
            commands::remove_search,
            commands::set_like,
            commands::set_subscription,
            commands::get_playlist_options,
            commands::create_playlist,
            commands::delete_playlist,
            commands::edit_playlist,
        ])
        .setup(|app| setup(app).map_err(Into::into))
        .run(tauri::generate_context!())?;
    Ok(())
}

fn setup(app: &mut App) -> Result<()> {
    app.manage(logging::init(&app.path().app_log_dir()?)?);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "uygulama başladı");

    app.manage(Storage::open(&app.path().app_local_data_dir()?.join("ytm.db"))?);

    let main = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("YTM Desktop")
        .inner_size(1280.0, 800.0)
        .min_inner_size(480.0, 400.0)
        .additional_browser_args(engine::BROWSER_ARGS)
        .background_color(BACKGROUND)
        // Listeler sayfanın kendi sürükle bırak olaylarıyla sıralanır.
        .disable_drag_drop_handler()
        // Arka plan denemeleri kullanıcıyı bölmesin.
        .visible(!(cfg!(debug_assertions) && std::env::var_os("YTM_TEST_HIDDEN").is_some()))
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
