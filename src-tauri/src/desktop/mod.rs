//! Windows masaüstü entegrasyonu.

#[cfg(windows)]
mod smtc;
#[cfg(windows)]
pub use smtc::MediaControls;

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
