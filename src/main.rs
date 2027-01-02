#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod covers;
mod japanese;
mod jobs;
mod journal;
mod lang;
mod lyrics;
mod net;
mod queue;
mod room;
mod services;
mod spotify;
mod store;
mod system;
mod themes;
mod translate;
mod update;
mod video;
mod youtube;

/// Slint'in ürettiği kod bizim kod kurallarımıza tabi değildir.
#[allow(clippy::all, clippy::unwrap_used, clippy::panic, clippy::expect_used)]
mod ui {
    slint::include_modules!();
}
use ui::*;

fn main() -> Result<(), slint::PlatformError> {
    if system::is_sign_in_window() || system::is_site_window() {
        return Ok(());
    }
    #[cfg(windows)]
    if let Some(code) = update::serve_elevated() {
        std::process::exit(code);
    }
    if !update::after_old(|| system::first_instance(app::reopen)) {
        return Ok(());
    }
    journal::start();
    app::run()
}
