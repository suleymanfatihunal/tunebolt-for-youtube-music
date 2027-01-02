//! Ayarlar ve son oturum. Uygulama klasöründe JSON olarak durur; yarım kalan yazma eskisini bozmaz.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::audio::dsp::Equalizer;
use crate::queue::Queue;
use crate::services;
use crate::system;
use crate::youtube::account::SignedIn;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Boşsa Windows'un dili.
    pub language: String,
    pub appearance: Appearance,
    /// Seçili temanın kimliği; boşsa YouTube Music görünümü
    pub theme: String,
    pub volume: f32,
    pub muted: bool,
    pub normalize: bool,
    pub equalizer: Equalizer,
    /// Kullanıcının kaydettiği ekolayzer ayarları.
    pub presets: Vec<(String, Equalizer)>,
    pub device: Option<String>,
    pub speed: f32,
    /// Hız değişince ses incelip kalınlaşmasın.
    pub keep_pitch: bool,
    pub semitones: i32,
    /// Oturum açıkken dinlenenler YouTube geçmişine eklensin.
    pub history: bool,
    pub discord: bool,
    pub autoplay: bool,
    pub ambient: bool,
    pub motion: bool,
    pub tray: bool,
    pub autostart: bool,
    pub notifications: bool,
    /// Yeni sürüm kendiliğinden aransın.
    pub updates: bool,
    /// Pencereyi işlemci yerine ekran kartı çizsin: çok büyük ekranda daha akıcı, belleği birkaç kat çok
    pub graphics: bool,
    /// Arkadayken de çalışan kısayollar ve ön tuşlarının sırası
    pub hotkeys: bool,
    /// Birlikte dinlerken görünen ad
    pub room_name: String,
    pub hotkey_prefix: usize,
    pub synced_lyrics: bool,
    pub lyrics_size: f32,
    pub lyrics_meaning: bool,
    pub lyrics_reading: bool,
    /// Şarkı şarkı söz kayması (saniye)
    pub lyric_shifts: Vec<(String, f64)>,
    pub mini_on_top: bool,
    pub mini_place: Option<(i32, i32)>,
    pub searches: Vec<String>,
    pub visitor: Option<String>,
    pub window: Option<(u32, u32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: String::new(),
            appearance: Appearance::Dark,
            theme: String::new(),
            volume: 0.8,
            muted: false,
            normalize: true,
            equalizer: Equalizer::default(),
            presets: Vec::new(),
            device: None,
            speed: 1.0,
            keep_pitch: true,
            semitones: 0,
            history: true,
            discord: false,
            autoplay: true,
            ambient: true,
            motion: true,
            tray: true,
            autostart: false,
            notifications: false,
            updates: true,
            graphics: false,
            hotkeys: false,
            room_name: String::new(),
            hotkey_prefix: 0,
            synced_lyrics: true,
            lyrics_size: 1.0,
            lyrics_meaning: false,
            lyrics_reading: false,
            lyric_shifts: Vec::new(),
            mini_on_top: true,
            mini_place: None,
            searches: Vec::new(),
            visitor: None,
            window: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub queue: Queue,
    pub position: f64,
}

/// Denemeler gerçek verilere dokunmasın diye `TUNEBOLT_DATA` ile değiştirilebilir.
pub static FOLDER: LazyLock<PathBuf> = LazyLock::new(|| {
    if let Some(folder) = std::env::var_os("TUNEBOLT_DATA") {
        return folder.into();
    }
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("TuneBolt")
});

const SETTINGS: &str = "settings.json";
const SESSION: &str = "session.json";

pub fn load_settings() -> Settings {
    load(&FOLDER.join(SETTINGS))
}

pub fn load_session() -> Session {
    load(&FOLDER.join(SESSION))
}

pub fn save_settings(settings: &Settings) {
    save(&FOLDER.join(SETTINGS), settings);
}

pub fn save_session(session: &Session) {
    save(&FOLDER.join(SESSION), session);
}

const ACCOUNT: &str = "account.bin";
const SERVICES: &str = "services.bin";
const LISTENS: &str = "listens.json";
const THEMES: &str = "themes.json";

pub fn load_account() -> Option<SignedIn> {
    load_secret(ACCOUNT)
}

pub fn save_account(account: Option<&SignedIn>) {
    save_secret(ACCOUNT, account);
}

pub fn load_keys() -> services::Keys {
    load_secret(SERVICES).unwrap_or_default()
}

pub fn save_keys(keys: &services::Keys) {
    save_secret(SERVICES, Some(keys).filter(|keys| **keys != services::Keys::default()));
}

/// Gönderilmeyi bekleyen dinlemeler.
pub fn load_listens<T: DeserializeOwned + Default>() -> T {
    load(&FOLDER.join(LISTENS))
}

pub fn save_listens<T: Serialize>(listens: &T) {
    save(&FOLDER.join(LISTENS), listens);
}

/// Kullanıcının kendi temaları
pub fn load_themes<T: DeserializeOwned + Default>() -> T {
    load(&FOLDER.join(THEMES))
}

pub fn save_themes<T: Serialize>(themes: &T) {
    save(&FOLDER.join(THEMES), themes);
}

/// Oturum ve hizmet anahtarları yalnızca bu bilgisayar kullanıcısının açabileceği biçimde saklanır.
fn load_secret<T: DeserializeOwned>(name: &str) -> Option<T> {
    let sealed = match fs::read(FOLDER.join(name)) {
        Ok(sealed) => sealed,
        Err(error) if error.kind() == ErrorKind::NotFound => return None,
        Err(error) => {
            log::warn!("{name} okunamadı: {error}");
            return None;
        }
    };
    let content = system::unseal(&sealed).and_then(|content| serde_json::from_slice(&content).ok());
    if content.is_none() {
        log::warn!("{name} açılamadı");
    }
    content
}

fn save_secret<T: Serialize>(name: &str, content: Option<&T>) {
    let path = FOLDER.join(name);
    let Some(content) = content else {
        let _ = fs::remove_file(&path);
        return;
    };
    // Şifrelenemezse eldeki dosya durur; bir sonraki yazma düzeltebilir.
    let Some(sealed) = serde_json::to_vec(content).ok().and_then(|content| system::seal(&content)) else { return };
    if let Err(error) = write(&path, &sealed) {
        log::warn!("{name} saklanamadı: {error}");
    }
}

/// Bozuk ya da eski dosya açılışı engellemez.
fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = fs::read(path) else { return T::default() };
    serde_json::from_slice(&text).unwrap_or_else(|error| {
        log::warn!("{} okunamadı: {error}", path.display());
        T::default()
    })
}

fn save<T: Serialize>(path: &Path, value: &T) {
    if let Err(error) = serde_json::to_vec(value).map_err(Into::into).and_then(|text| write(path, &text)) {
        log::warn!("{} yazılamadı: {error}", path.display());
    }
}

fn write(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = path.with_extension("tmp");
    let mut options = fs::File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&draft)?;
    file.write_all(content)?;
    file.sync_data()?;
    fs::rename(draft, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_falls_back_to_defaults() {
        let path = std::env::temp_dir().join(format!("tunebolt-{}.json", std::process::id()));
        let settings = Settings { volume: 0.25, ..Default::default() };
        save(&path, &settings);
        assert_eq!(load::<Settings>(&path), settings);
        let _ = fs::write(&path, "{\"volume\": 0.5, \"yeni\": 1}");
        assert_eq!(load::<Settings>(&path).volume, 0.5);
        let _ = fs::write(&path, "{");
        assert_eq!(load::<Settings>(&path), Settings::default());
        let _ = fs::remove_file(&path);
    }
}
