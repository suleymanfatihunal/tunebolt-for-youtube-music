//! İşletim sistemiyle konuşan küçük parçalar

#[cfg(windows)]
mod signin;
#[cfg(windows)]
mod signin_window;
#[cfg(windows)]
mod site_window;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod webview;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use signin::{prepare_sign_in, sign_in};
#[cfg(windows)]
pub use signin_window::is_sign_in_window;
#[cfg(windows)]
pub use site_window::is_site_window;
#[cfg(windows)]
pub use windows::{
    MediaCard, delete_at_restart, first_instance, note_version, notify, prepare, run_elevated, seal, set_autostart,
    set_pace, unseal,
};

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
mod signin_browser;
#[cfg(not(windows))]
pub use other::{
    MediaCard, first_instance, is_sign_in_window, is_site_window, notify, prepare, prepare_sign_in, seal,
    set_autostart, set_pace, sign_in, unseal,
};

#[cfg(target_os = "macos")]
mod dock;
#[cfg(target_os = "macos")]
pub use dock::answer_dock;

mod site;
mod site_words;
pub use site::SitePlayer;
pub use site_words::{Opening, PageNews, SiteNews, State};

/// Bir iş parçacığının işlemcideki sırası. Zayıf bilgisayarda pencere baştan çizilirken ses kesilmesin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Ses kartını besleyen iş parçacığı
    Sound,
    /// Sesi hazırlayan
    High,
    Normal,
    Low,
}

/// Medya tuşlarından ya da sistemin medya kartından gelen istek.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaAction {
    Toggle,
    Play,
    Pause,
    Next,
    Previous,
    Seek(f64),
}

pub struct Song<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub cover: &'a str,
    #[cfg_attr(windows, expect(dead_code, reason = "Windows süreyi konumla birlikte alır"))]
    pub duration: u32,
}

/// Oturum açma penceresinin sonucu.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(windows, derive(serde::Serialize, serde::Deserialize))]
pub enum SignIn {
    /// Tarayıcının kendini tanıttığı ad ve sitenin çerezleri.
    Done { agent: String, cookies: Vec<(String, String)> },
    /// Kullanıcı pencereyi kapattı.
    Closed,
    /// WebView2 (Windows) ya da uygun bir tarayıcı yok, veya açılamadı.
    Unavailable,
    /// Pencere yarıda çöktü.
    #[cfg_attr(not(windows), expect(dead_code, reason = "Tarayıcının kapanması iptal sayılır"))]
    Broken,
}
