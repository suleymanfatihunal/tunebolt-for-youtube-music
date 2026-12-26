//! Windows masaüstü entegrasyonu.

pub mod autostart;
#[cfg(windows)]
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

    // Denemeler kullanıcının ekranında pencere açmasın.
    if crate::is_test() {
        return;
    }
    let text = HSTRING::from(format!(
        "Uygulama açılamadı.\n\n{error}\n\nBilgisayarı yeniden başlatıp bir daha dene. Sorun sürerse kayıtlar \
         %LOCALAPPDATA%\\io.github.suleymanfatihunal.ytmdesktop\\logs klasöründe."
    ));
    // SAFETY: Metinler çağrı boyunca yaşar; sahibi olmayan ileti penceresi açılır.
    #[allow(unsafe_code)]
    unsafe {
        MessageBoxW(None, &text, &HSTRING::from("YTM Desktop"), MB_ICONERROR);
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
