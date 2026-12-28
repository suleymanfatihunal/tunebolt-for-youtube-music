//! Dinlenenleri kullanıcının seçtiği hizmetlere bildirir. Her hizmet ayrı açılır, hepsi kapalı başlar.

mod discord;
mod lastfm;
mod listenbrainz;

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::net::{self, NetError};
use crate::store;

/// Gönderilemeyen dinlemeler bu aralıkla yeniden denenir.
const RETRY: Duration = Duration::from_secs(300);
/// Bağlantı haftalarca gelmezse dosya büyümesin.
const MOST_WAITING: usize = 2000;
/// Bir istekte gönderilen dinleme sayısı (Last.fm'in sınırı 50'dir).
const BATCH: usize = 50;

/// Hizmet anahtarları. Şifreli saklanır, ayar dosyasına yazılmaz.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub listenbrainz: Option<Login>,
    pub lastfm: Option<Login>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Login {
    pub user: String,
    pub token: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Service {
    ListenBrainz,
    LastFm,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub title: String,
    /// Yalnızca ilk sanatçı; hizmetler şarkıyı onunla eşleştirir.
    pub artist: String,
    pub artists: String,
    pub album: String,
    pub cover: String,
    pub video_id: String,
    pub duration: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Listen {
    song: Song,
    /// Dinlemenin başladığı an (Unix saniyesi)
    at: u64,
    service: Service,
}

pub enum Notice {
    /// Şarkı başladı ya da sürdü; ikincisi şarkının kaçıncı saniyesinde olduğu.
    Playing(Song, f64),
    Paused,
    /// Yarısı ya da dört dakikası dinlendi.
    Listened(Song, u64),
    Keys(Keys),
    Discord(bool),
}

#[derive(Clone)]
pub struct Services {
    scrobbles: Sender<Notice>,
    discord: Sender<discord::Change>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub use discord::available as discord_available;
pub use lastfm::{ask_permission, available as lastfm_available, wait_for_permission};
pub use listenbrainz::validate;

impl Services {
    pub fn start(keys: Keys, discord_on: bool) -> Self {
        let (scrobbles, inbox) = mpsc::channel();
        let (discord, changes) = mpsc::channel();
        let spawn = |name: &str, work: Box<dyn FnOnce() + Send>| {
            if let Err(error) = std::thread::Builder::new().name(name.into()).spawn(work) {
                log::error!("{name} başlatılamadı: {error}");
            }
        };
        spawn("dinleme", Box::new(move || Scrobbler::new(keys).run(&inbox)));
        if discord::available() {
            spawn("discord", Box::new(move || discord::run(&changes, discord_on)));
        }
        Self { scrobbles, discord }
    }

    pub fn tell(&self, notice: Notice) {
        match &notice {
            Notice::Playing(song, position) => {
                let _ = self.discord.send(discord::Change::Playing(song.clone(), *position));
            }
            Notice::Paused => {
                let _ = self.discord.send(discord::Change::Idle);
            }
            Notice::Discord(on) => {
                let _ = self.discord.send(discord::Change::Enabled(*on));
                return;
            }
            Notice::Listened(..) | Notice::Keys(_) => {}
        }
        let _ = self.scrobbles.send(notice);
    }
}

struct Scrobbler {
    keys: Keys,
    waiting: Vec<Listen>,
}

impl Scrobbler {
    fn new(keys: Keys) -> Self {
        Self { keys, waiting: store::load_listens() }
    }

    fn run(mut self, inbox: &Receiver<Notice>) {
        self.deliver();
        loop {
            let received = if self.waiting.is_empty() {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                inbox.recv_timeout(RETRY)
            };
            match received {
                Ok(notice) => self.handle(notice),
                Err(RecvTimeoutError::Timeout) => self.deliver(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn login(&self, service: Service) -> Option<&Login> {
        match service {
            Service::ListenBrainz => self.keys.listenbrainz.as_ref(),
            Service::LastFm => self.keys.lastfm.as_ref(),
        }
    }

    fn handle(&mut self, notice: Notice) {
        match notice {
            Notice::Playing(song, _) => {
                for service in [Service::ListenBrainz, Service::LastFm] {
                    let Some(login) = self.login(service) else { continue };
                    let told = match service {
                        Service::ListenBrainz => listenbrainz::playing(login, &song),
                        Service::LastFm => lastfm::playing(login, &song),
                    };
                    if let Err(error) = told {
                        log::info!("{service:?} çalanı almadı: {error}");
                    }
                }
            }
            Notice::Listened(song, at) => {
                for service in [Service::ListenBrainz, Service::LastFm] {
                    if self.login(service).is_some() {
                        self.waiting.push(Listen { song: song.clone(), at, service });
                    }
                }
                let extra = self.waiting.len().saturating_sub(MOST_WAITING);
                self.waiting.drain(..extra);
                store::save_listens(&self.waiting);
                self.deliver();
            }
            Notice::Keys(keys) => {
                self.keys = keys;
                // Bağlantısı kesilen hizmetin bekleyenleri başkasının hesabına gitmesin.
                let (keys, waiting) = (&self.keys, &mut self.waiting);
                waiting.retain(|listen| match listen.service {
                    Service::ListenBrainz => keys.listenbrainz.is_some(),
                    Service::LastFm => keys.lastfm.is_some(),
                });
                store::save_listens(&self.waiting);
            }
            Notice::Paused | Notice::Discord(_) => {}
        }
    }

    /// Bekleyen dinlemeleri gönderir; gönderilemeyen durur, sonra yeniden denenir.
    fn deliver(&mut self) {
        for service in [Service::ListenBrainz, Service::LastFm] {
            loop {
                let batch: Vec<Listen> =
                    self.waiting.iter().filter(|listen| listen.service == service).take(BATCH).cloned().collect();
                let Some(login) = self.login(service).filter(|_| !batch.is_empty()) else { break };
                let sent = match service {
                    Service::ListenBrainz => listenbrainz::listened(login, &batch),
                    Service::LastFm => lastfm::listened(login, &batch),
                };
                match sent {
                    Ok(()) => log::info!("{service:?}: {} dinleme gönderildi", batch.len()),
                    // Sunucunun kabul etmediği kayıt sonsuza kadar denenmez.
                    Err(NetError::Status(400)) => log::warn!("{service:?} dinlemeyi reddetti"),
                    Err(error) => {
                        log::info!("{service:?}: dinleme sonra gönderilecek: {error}");
                        break;
                    }
                }
                self.waiting.retain(|listen| !batch.contains(listen));
                store::save_listens(&self.waiting);
            }
        }
    }
}

/// Anahtar derlemeye konmadıysa hizmet arayüzde hiç görünmez.
fn key(built_in: Option<&'static str>, name: &str) -> Option<String> {
    if cfg!(debug_assertions)
        && let Ok(given) = std::env::var(name)
    {
        return Some(given);
    }
    built_in.filter(|key| !key.is_empty()).map(Into::into)
}

type Result<T> = net::Result<T>;
