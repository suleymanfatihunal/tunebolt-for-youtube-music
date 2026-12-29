use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use slint::Window;
use souvlaki::{
    MediaControlEvent as Request, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};

use super::{MediaAction, SignIn, Song, signin_browser};
use crate::store::FOLDER;

/// Medya tuşları ve masaüstünün medya denetimi (Linux'ta MPRIS, macOS'ta Şu An Çalan).
pub struct MediaCard(Mutex<MediaControls>);

impl MediaCard {
    pub fn new(_window: &Window, act: fn(MediaAction)) -> Option<Self> {
        let config = PlatformConfig { dbus_name: "tunebolt", display_name: "TuneBolt", hwnd: None };
        let handle = move |request| match request {
            Request::Play => act(MediaAction::Play),
            Request::Pause | Request::Stop => act(MediaAction::Pause),
            Request::Toggle => act(MediaAction::Toggle),
            Request::Next => act(MediaAction::Next),
            Request::Previous => act(MediaAction::Previous),
            Request::SetPosition(MediaPosition(place)) => act(MediaAction::Seek(place.as_secs_f64())),
            _ => {}
        };
        let connect = || {
            // Kütüphane, masaüstü veri yoluna ulaşamazsa hata vermek yerine çöküyor.
            #[cfg(target_os = "linux")]
            if let Err(error) = zbus::blocking::Connection::session() {
                return Err(souvlaki::Error::ThreadPanicked).inspect_err(|_| log::info!("D-Bus yok: {error}"));
            }
            let mut controls = MediaControls::new(config)?;
            controls.attach(handle)?;
            Ok::<_, souvlaki::Error>(Self(Mutex::new(controls)))
        };
        connect().inspect_err(|error| log::warn!("medya denetimi yok: {error:?}")).ok()
    }

    fn update(&self, work: impl FnOnce(&mut MediaControls) -> Result<(), souvlaki::Error>) {
        let mut controls = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Err(error) = work(&mut controls) {
            log::warn!("medya denetimi: {error:?}");
        }
    }

    pub fn show(&self, song: &Song) {
        self.update(|controls| {
            controls.set_metadata(MediaMetadata {
                title: Some(song.title),
                artist: Some(song.artist),
                album: Some(song.album),
                cover_url: Some(song.cover).filter(|cover| !cover.is_empty()),
                duration: Some(Duration::from_secs(u64::from(song.duration))),
            })
        });
    }

    pub fn state(&self, playing: bool, position: f64, _duration: f64) {
        let progress = Some(MediaPosition(Duration::from_secs_f64(position.max(0.0))));
        self.update(|controls| {
            controls.set_playback(if playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            })
        });
    }
}

pub fn prepare(_icon: &[u8]) {}

pub fn notify(title: &str, text: &str, picture: Option<&Path>) {
    let mut notice = notify_rust::Notification::new();
    notice.appname("TuneBolt").summary(title).body(text);
    if let Some(picture) = picture {
        notice.icon(&picture.display().to_string());
    }
    // Masaüstü yanıt vermezse arayüz beklemesin.
    std::thread::spawn(move || {
        if let Err(error) = notice.show() {
            log::warn!("bildirim: {error}");
        }
    });
}

/// Uygulama zaten açıksa onun penceresini öne getirir ve `false` döner.
pub fn first_instance(reopened: fn()) -> bool {
    let place = FOLDER.join("instance.sock");
    if UnixStream::connect(&place).and_then(|mut open| open.write_all(b"1")).is_ok() {
        return false;
    }
    // Yanıt veren yoksa dosya, beklenmedik biçimde kapanmış bir kopyadan kalmıştır.
    let _ = std::fs::remove_file(&place);
    let listen = || std::fs::create_dir_all(&*FOLDER).and_then(|()| UnixListener::bind(&place));
    if let Ok(listener) = listen() {
        std::thread::spawn(move || listener.incoming().flatten().for_each(|_| reopened()));
    }
    true
}

/// Oturum açılınca başlama; yalnızca kullanıcının kendi klasörüne yazılır.
pub fn set_autostart(on: bool) -> bool {
    let Some(place) = autostart_file() else { return false };
    if !on {
        let _ = std::fs::remove_file(&place);
        return !place.exists();
    }
    // AppImage her açılışta başka bir klasöre bağlanır; kalıcı olan bu değişkendeki yoldur.
    let program = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok());
    let Some(text) = program.and_then(|program| Some(autostart_text(program.to_str()?))) else { return false };
    let folder = place.parent().map_or(Ok(()), std::fs::create_dir_all);
    folder.and_then(|()| std::fs::write(&place, text)).inspect_err(|error| log::warn!("başlangıç: {error}")).is_ok()
}

fn autostart_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return Some(home?.join("Library/LaunchAgents/com.unalsoftware.tunebolt.plist"));
    }
    let settings = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| Some(home?.join(".config")))?;
    Some(settings.join("autostart/tunebolt.desktop"))
}

fn autostart_text(program: &str) -> String {
    if cfg!(target_os = "macos") {
        let program = program.replace('&', "&amp;").replace('<', "&lt;");
        return format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\n\
             <key>Label</key><string>com.unalsoftware.tunebolt</string>\n\
             <key>ProgramArguments</key><array><string>{program}</string><string>--tray</string></array>\n\
             <key>RunAtLoad</key><true/>\n</dict></plist>\n"
        );
    }
    // Masaüstü dosyasında tırnak içindeki bu işaretler ters bölüyle yazılır.
    let mut quoted = String::new();
    for c in program.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push_str("\\\\");
        }
        quoted.push(c);
        if c == '%' {
            quoted.push('%');
        }
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=TuneBolt\nExec=\"{quoted}\" --tray\nX-GNOME-Autostart-enabled=true\n"
    )
}

/// Oturum penceresi bu sistemlerde bilgisayardaki tarayıcıdır.
pub fn is_sign_in_window() -> bool {
    false
}

pub fn prepare_sign_in(_title: String, _wait: String) {}

pub fn sign_in(_title: String, _wait: String, done: impl FnOnce(SignIn) + Send + 'static) {
    // Deneme derlemesinde oturum "ad=değer; ad=değer" biçiminde verilebilir.
    let given = std::env::var("TUNEBOLT_COOKIES").ok().filter(|_| cfg!(debug_assertions));
    let Some(given) = given else { return signin_browser::sign_in(done) };
    let pairs = given.split("; ").filter_map(|pair| pair.split_once('='));
    let cookies = pairs.map(|(name, value)| (name.into(), value.into())).collect();
    done(SignIn::Done { agent: "Mozilla/5.0".into(), cookies });
}

/// YouTube'un kendi sayfasını tutacak bileşen yalnızca Windows'ta var.
pub fn is_site_window() -> bool {
    false
}

/// Bu sistemlerde koruma dosya iznidir: dosyayı yalnızca sahibi okuyabilir (`store::write`).
pub fn seal(content: &[u8]) -> Option<Vec<u8>> {
    Some(content.to_vec())
}

pub fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
    Some(sealed.to_vec())
}

/// Sırayı yükseltmek Linux'ta ayrıcalık ister; macOS ses iş parçacığını kendisi öne alır.
pub fn set_pace(_: super::Pace) {}
