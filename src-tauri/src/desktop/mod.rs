//! Windows masaüstü entegrasyonu.

pub mod autostart;
pub mod memory;
pub mod notify;
pub mod shortcuts;
pub mod tray;
pub mod update;
pub mod window;

#[cfg(windows)]
mod smtc;
#[cfg(windows)]
pub use smtc::MediaControls;

/// Pencere açılamadan oluşan hatayı kullanıcıya gösterir; yayın derlemesinin konsolu yoktur.
#[cfg(windows)]
pub fn startup_error(error: &crate::error::AppError) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    use windows::core::HSTRING;

    use crate::i18n::t;

    // Denemeler kullanıcının ekranında pencere açmasın.
    if crate::is_test() {
        return;
    }
    let text = HSTRING::from(format!(
        "{}\n\n{error}\n\n{}\n%LOCALAPPDATA%\\io.github.suleymanfatihunal.tunebolt\\logs",
        t("The app couldn't be opened."),
        t("Restart your computer and try again. If the problem continues, the logs are in this folder:"),
    ));
    // SAFETY: Metinler çağrı boyunca yaşar; sahibi olmayan ileti penceresi açılır.
    #[allow(unsafe_code)]
    unsafe {
        MessageBoxW(None, &text, &HSTRING::from("TuneBolt"), MB_ICONERROR);
    }
}
#[cfg(not(windows))]
pub fn startup_error(_: &crate::error::AppError) {}

#[cfg(not(windows))]
mod unsupported {
    use tauri::{AppHandle, WebviewWindow};

    use crate::error::Result;
    use crate::model::PlayerSnapshot;

    /// Windows dışındaki derlemeler yalnızca geliştirme ve test içindir.
    pub struct MediaControls;

    impl MediaControls {
        pub fn new(_: &AppHandle, _: &WebviewWindow) -> Result<Self> {
            Ok(Self)
        }

        pub fn update(&self, _: &PlayerSnapshot) {}
    }
}
#[cfg(not(windows))]
pub use unsupported::MediaControls;
