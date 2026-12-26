mod commands;
mod desktop;
mod engine;
mod error;
mod i18n;
mod logging;
mod lyrics;
mod model;
mod settings;
mod storage;
mod ytm;

use tauri::webview::NewWindowResponse;
use tauri::{App, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use desktop::{MediaControls, autostart, memory, notify, shortcuts, tray, update, window};
use engine::EngineState;
pub use error::{AppError, Result};
use storage::Storage;

pub fn run() -> Result<()> {
    let mut builder = tauri::Builder::default();
    // Uygulama açıkken yeniden başlatılırsa ikinci bir oynatıcı yerine açık pencere öne gelir.
    if !is_test() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Err(error) = window::show(app) {
                tracing::error!(%error, "açık pencere öne getirilemedi");
            }
        }));
    }
    builder
        .manage(EngineState::default())
        .manage(ytm::Requests::default())
        .manage(window::MiniWindow::default())
        .manage(memory::MemoryLevels::default())
        .manage(tray::Tooltip::default())
        .manage(notify::LastTrack::default())
        .manage(update::FoundUpdate::default())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().installer_arg(autostart::UPDATED_ARG).build())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![autostart::HIDDEN_ARG])))
        .invoke_handler(tauri::generate_handler![
            commands::engine_report,
            commands::engine_response,
            commands::engine_queue,
            commands::player_command,
            commands::sign_in,
            commands::cancel_sign_in,
            commands::sign_out,
            commands::get_account,
            commands::place_engine,
            commands::reopen_engine,
            commands::get_settings,
            commands::get_shortcuts,
            commands::save_settings,
            commands::set_mini,
            commands::check_update,
            commands::install_update,
            commands::get_snapshot,
            commands::get_health,
            commands::get_page,
            commands::get_saved_page,
            commands::get_queue,
            commands::get_track_tabs,
            commands::get_lyrics,
            commands::get_synced_lyrics,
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
        .setup(|app| {
            if let Err(error) = setup(app) {
                tracing::error!(%error, "uygulama başlatılamadı");
                desktop::startup_error(&error);
                std::process::exit(1);
            }
            Ok(())
        })
        .run(tauri::generate_context!())?;
    Ok(())
}

/// Yalnızca hata ayıklama derlemesindeki gizli denemeler.
fn is_test() -> bool {
    cfg!(debug_assertions) && std::env::var_os("YTM_TEST_HIDDEN").is_some()
}

/// Arayüzün yerine başka bir sayfa açılamaz; örneğin pencereye bırakılan bir bağlantı ya da dosya.
fn is_own_page(url: &Url, dev_url: Option<&Url>) -> bool {
    // Tauri yalnızca bu adresi kendisi yanıtlar; `https` ya da başka bir kapı bilgisayardaki bir sunucuya gider.
    let is_bundled = url.scheme() == "http" && url.host_str() == Some("tauri.localhost") && url.port().is_none();
    is_bundled || dev_url.is_some_and(|dev_url| dev_url.origin() == url.origin())
}

fn setup(app: &mut App) -> Result<()> {
    app.manage(logging::init(&app.path().app_log_dir()?)?);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "uygulama başladı");

    let storage = Storage::open(&app.path().app_local_data_dir()?.join("ytm.db"))?;
    let settings = settings::load(&storage);
    app.manage(storage);

    let dev_url = app.config().build.dev_url.clone().filter(|_| tauri::is_dev());
    let main = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("TuneBolt for YouTube Music")
        .inner_size(1280.0, 800.0)
        .min_inner_size(window::MIN_SIZE.width, window::MIN_SIZE.height)
        .additional_browser_args(&engine::browser_args())
        .background_color(window::background(settings.theme))
        .theme(window::native_theme(settings.theme))
        .always_on_top(settings.always_on_top)
        // Listeler sayfanın kendi sürükle bırak olaylarıyla sıralanır.
        .disable_drag_drop_handler()
        .on_navigation(move |url| is_own_page(url, dev_url.as_ref()))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        // Arka plan denemeleri kullanıcıyı bölmesin.
        .visible(!is_test() && !autostart::started_hidden())
        .build()?;
    app.manage(MediaControls::new(app.handle(), &main)?);
    // Medya oturumu durum olarak kaydedilmeden motor rapor göndermemeli.
    engine::create(&main)?;

    if !is_test() {
        tray::create(app.handle())?;
        // Kısayolu başka bir program almışsa uygulama yine de açılır.
        if settings.shortcuts
            && let Err(error) = shortcuts::set_enabled(app.handle(), true)
        {
            tracing::warn!(%error, "genel kısayollar açılamadı");
        }
    }

    let handle = app.handle().clone();
    let window = main.as_ref().window();
    main.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } if settings::load(&handle.state::<Storage>()).close_to_tray => {
            api.prevent_close();
            match window.hide() {
                Ok(()) => notify::tray_hint(&handle),
                Err(error) => tracing::error!(%error, "pencere tepsiye alınamadı"),
            }
        }
        // Küçültme ve geri açma da boyut olayı gönderir.
        WindowEvent::Focused(true) | WindowEvent::Resized(_) => memory::update(&handle),
        WindowEvent::Destroyed => handle.exit(0),
        _ => {}
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interface_stays_on_its_own_page() {
        let dev_url = "http://localhost:1420".parse().ok();
        let own = |url: &str, dev_url| url.parse().is_ok_and(|url| is_own_page(&url, dev_url));
        assert!(own("http://tauri.localhost/#/browse/FEmusic_home", None));
        assert!(own("http://localhost:1420/", dev_url.as_ref()));
        assert!(!own("http://localhost:1420/", None));
        assert!(!own("https://example.com/", dev_url.as_ref()));
        assert!(!own("https://tauri.localhost/", None));
        assert!(!own("http://tauri.localhost:8080/", None));
        assert!(!own("http://tauri.localhost.example.com/", None));
        assert!(!own("file:///C:/Windows/win.ini", None));
    }
}
