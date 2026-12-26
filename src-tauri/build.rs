fn main() {
    // Uygulama komutları burada listelenir ki uzak kaynak (motor) yalnızca
    // `engine_` ile başlayanların iznini alabilsin.
    let commands = tauri_build::AppManifest::new().commands(&[
        "engine_report",
        "engine_response",
        "engine_queue",
        "player_command",
        "sign_in",
        "cancel_sign_in",
        "sign_out",
        "get_account",
        "place_engine",
        "reopen_engine",
        "get_settings",
        "get_shortcuts",
        "save_settings",
        "set_mini",
        "check_update",
        "install_update",
        "get_snapshot",
        "get_health",
        "get_page",
        "get_saved_page",
        "get_queue",
        "get_track_tabs",
        "get_lyrics",
        "get_synced_lyrics",
        "get_continuation",
        "search",
        "search_suggestions",
        "search_history",
        "remove_search",
        "set_like",
        "set_subscription",
        "get_playlist_options",
        "create_playlist",
        "delete_playlist",
        "edit_playlist",
    ]);
    if let Err(error) = tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)) {
        println!("cargo:warning={error:#}");
        std::process::exit(1);
    }
}
