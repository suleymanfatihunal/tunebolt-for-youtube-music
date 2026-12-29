//! Şarkının gerçekten dinlenip dinlenmediğini izler ve seçilen hizmetlere bildirir.

use std::time::{Duration, Instant};

use slint::ComponentHandle;
use slint::winit_030::WinitWindowAccessor;

use super::{Core, core, explain};
use crate::covers;
use crate::services::{self, Keys, Login, Notice, Song};
use crate::youtube::{self, account};
use crate::{Links, lang, store, system};

/// Bundan kısa şarkılar dinlenmiş sayılmaz (Last.fm ve ListenBrainz'in kuralı).
const SHORTEST: u32 = 30;
/// Uzun şarkılarda bu kadarı yeter.
const ENOUGH: Duration = Duration::from_secs(240);

#[derive(Default)]
pub struct Listening {
    /// Sıradaki kaydın numarası
    entry: u64,
    since: u64,
    heard: Duration,
    seen: Option<Instant>,
    counted: bool,
}

pub fn connect(links: &Links) {
    links.on_connect_listenbrainz(|token| core(|core| core.connect_listenbrainz(token.trim())));
    links.on_connect_lastfm(|| core(Core::connect_lastfm));
    links.on_disconnect(|service| {
        core(|core| {
            if service == 0 {
                core.keys.listenbrainz = None;
            } else {
                core.keys.lastfm = None;
            }
            core.keys_changed();
        });
    });
    links.on_open(|page| core(|core| core.open_in_browser(&page)));
    links.on_changed(|| {
        core(|core| {
            let links = core.ui.global::<Links>();
            core.settings.discord = links.get_discord();
            core.settings.history = links.get_history();
            core.save_settings();
            core.services.tell(Notice::Discord(core.settings.discord));
        });
    });
}

impl Core {
    pub fn show_links(&self) {
        let links = self.ui.global::<Links>();
        let user = |login: &Option<Login>| login.as_ref().map(|login| login.user.as_str()).unwrap_or_default().into();
        links.set_listenbrainz(user(&self.keys.listenbrainz));
        links.set_lastfm(user(&self.keys.lastfm));
        links.set_lastfm_available(services::lastfm_available());
        links.set_discord_available(services::discord_available());
        links.set_discord(self.settings.discord);
        links.set_history(self.settings.history);
    }

    fn keys_changed(&mut self) {
        store::save_keys(&self.keys);
        self.services.tell(Notice::Keys(self.keys.clone()));
        self.show_links();
    }

    fn connect_listenbrainz(&mut self, token: &str) {
        if token.is_empty() {
            return;
        }
        self.ui.global::<Links>().set_waiting(true);
        let token = token.to_owned();
        let ask = move || (services::validate(&token), token);
        self.api.ask(ask, |(result, token)| {
            core(|core| {
                core.ui.global::<Links>().set_waiting(false);
                match result {
                    Ok(Some(user)) => {
                        core.keys.listenbrainz = Some(Login { user, token });
                        core.keys_changed();
                        core.announce();
                    }
                    Ok(None) => core.toast(lang::t("ListenBrainz didn't accept this token")),
                    Err(crate::net::NetError::Status(_)) => {
                        core.toast(lang::t("ListenBrainz didn't accept this token"));
                    }
                    Err(error) => core.toast(explain(&error)),
                }
            });
        });
    }

    /// İzin tarayıcıda verilir; uygulama arkada bekler.
    fn connect_lastfm(&mut self) {
        self.ui.global::<Links>().set_waiting(true);
        let failed = || {
            core(|core| {
                core.ui.global::<Links>().set_waiting(false);
                core.toast(lang::t("Last.fm didn't connect"));
            });
        };
        self.api.ask(services::ask_permission, move |result| {
            let Ok((page, token)) = result else { return failed() };
            core(|core| {
                core.open_in_browser(&page);
                core.slow.ask(
                    move || services::wait_for_permission(&token),
                    move |result| {
                        let Ok(login) = result else { return failed() };
                        core_connected(Keys { lastfm: Some(login), ..Default::default() });
                    },
                );
            });
        });
    }

    fn song(&self) -> Option<Song> {
        let track = &self.playback.queue.current()?.track;
        Some(Song {
            title: track.title.clone(),
            artist: track.artists.first().map(|artist| artist.name.clone()).unwrap_or_default(),
            artists: track.artist_line(),
            album: track.album.as_ref().map(|album| album.name.clone()).unwrap_or_default(),
            cover: covers::sized(track.thumbnail.as_deref().unwrap_or_default(), 544),
            video_id: track.video_id.clone(),
            duration: track.duration,
        })
    }

    /// Şarkı başlayınca, sürünce ve durunca.
    pub fn announce(&mut self) {
        self.share();
        let playing = self.now().get_playing() && !self.now().get_buffering();
        let Some(song) = self.song().filter(|_| playing) else { return self.services.tell(Notice::Paused) };
        self.services.tell(Notice::Playing(song, self.position()));
    }

    /// Uygulama önde değilken başlayan şarkının bildirimi.
    pub fn notify_song(&self) {
        let front = self.ui.window().with_winit_window(|window| window.has_focus()).unwrap_or(false);
        if !self.settings.notifications || front || self.mini_open() {
            return;
        }
        let Some(song) = self.song() else { return };
        self.slow.run(move || {
            // Bildirim resmi uzantısı olan bir dosyadan okunur; ada sayaç eklenmesi eski resmin görünmesini önler.
            let copy = store::FOLDER.join(format!("bildirim-{}.jpg", services::now() % 4));
            let picture = covers::file(&song.cover, 240).filter(|file| std::fs::copy(file, &copy).is_ok());
            system::notify(&song.title, &song.artists, picture.map(|_| copy.as_path()));
        });
    }

    /// Saatin her adımında: çalınan süre birikir, yeterince dinlenince bir kez bildirilir.
    pub fn count_listening(&mut self) {
        let Some((entry, length)) = self.playback.queue.current().map(|entry| (entry.id, entry.track.duration)) else {
            return;
        };
        let listening = &mut self.listening;
        if listening.entry != entry {
            *listening = Listening { entry, since: services::now(), ..Default::default() };
        }
        let now = Instant::now();
        let step = listening.seen.replace(now).map_or(Duration::ZERO, |seen| now - seen);
        // Duraklatma ve uyku süresi dinleme değildir.
        if step < Duration::from_secs(3) && !self.ui.global::<crate::Now>().get_buffering() {
            listening.heard += step;
        }
        let needed = Duration::from_secs(u64::from(length) / 2).min(ENOUGH);
        if listening.counted || length < SHORTEST || listening.heard < needed {
            return;
        }
        listening.counted = true;
        let since = listening.since;
        let Some(song) = self.song() else { return };
        // YouTube'un kendi oynatıcısı bunu zaten yazar.
        if self.settings.history && account::signed_in() && !self.player.on_site() {
            let video_id = song.video_id.clone();
            self.api.run(move || {
                if let Err(error) = youtube::remember(&video_id) {
                    log::info!("geçmişe yazılamadı: {error}");
                }
            });
        }
        self.services.tell(Notice::Listened(song, since));
    }

    /// Şarkı baştan başlatıldı; yeni bir dinlemedir.
    pub fn listen_again(&mut self) {
        self.listening = Listening::default();
    }
}

fn core_connected(found: Keys) {
    core(|core| {
        core.ui.global::<Links>().set_waiting(false);
        core.keys.lastfm = found.lastfm;
        core.keys_changed();
        core.announce();
    });
}
