fn main() {
    // Uygulama komutları burada listelenir ki uzak kaynak (motor) yalnızca
    // `engine_report` iznini alabilsin.
    let commands = tauri_build::AppManifest::new().commands(&[
        "engine_report",
        "player_command",
        "set_engine_visible",
        "get_snapshot",
        "get_health",
    ]);
    if let Err(error) = tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)) {
        println!("cargo:warning={error:#}");
        std::process::exit(1);
    }
}
