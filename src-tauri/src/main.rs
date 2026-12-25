#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    match ytm_desktop_lib::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Uygulama başlatılamadı: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
