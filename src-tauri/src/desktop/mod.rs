//! Windows masaüstü entegrasyonu.

#[cfg(windows)]
mod memory;
#[cfg(windows)]
mod smtc;
#[cfg(windows)]
pub use memory::set_low_memory;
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

    pub fn set_low_memory(_: &WebviewWindow, _: bool) {}
}
#[cfg(not(windows))]
pub use unsupported::{MediaControls, set_low_memory};
