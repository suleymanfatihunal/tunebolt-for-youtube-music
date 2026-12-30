//! Sesin geldiği yer: kendi motorumuz ya da oturumsuz verilmeyen şarkıda YouTube'un kendi oynatıcısı.

use std::cell::{OnceCell, RefCell};
use std::time::Instant;

use super::{Core, core, explain};
use crate::audio::{Command, Event, Player};
use crate::lang;
use crate::net::NetError;
use crate::system::{Opening, PageNews, SiteNews, SitePlayer, State};
use crate::youtube::account;

/// Uygulamanın geri kalanı sesin hangisinden geldiğini bilmez; ikisi de aynı komutları alır.
pub struct Speaker {
    motor: Player,
    site: OnceCell<Option<SitePlayer>>,
    stage: RefCell<Stage>,
}

struct Stage {
    open: Option<Open>,
    state: State,
    looped: Option<(f64, f64)>,
    /// Kullanıcı YouTube'un içerik uyarısını bu çalışmada onayladı.
    confirmed: bool,
}

/// YouTube'un oynatıcısındaki şarkı
struct Open {
    token: u64,
    /// Oturumun sırası; çerezler yalnızca aynı oturuma geri yazılır.
    turn: u64,
    at: f64,
    /// `at` bu anda bildirildi; şarkı ilerlemiyorsa yoktur.
    since: Option<Instant>,
    asked: bool,
    ad: bool,
    waiting: bool,
}

impl Speaker {
    pub fn new(motor: Player) -> Self {
        let state = State { play: false, volume: 1.0, speed: 1.0, keep_pitch: true, seek: (0, 0.0) };
        let stage = Stage { open: None, state, looped: None, confirmed: false };
        Self { motor, site: OnceCell::new(), stage: RefCell::new(stage) }
    }

    fn site(&self) -> Option<&SitePlayer> {
        self.site
            .get_or_init(|| {
                SitePlayer::new(|token, news| {
                    let _ = slint::invoke_from_event_loop(move || core(|core| core.on_site(token, news)));
                })
            })
            .as_ref()
    }

    pub fn send(&self, command: Command) {
        let stage = &mut *self.stage.borrow_mut();
        match command {
            // Motordaki eğrinin aynısı
            Command::Volume(volume) => stage.state.volume = volume.clamp(0.0, 1.0).powi(2),
            Command::Speed(speed, pitch) => {
                stage.state.speed = speed;
                stage.state.keep_pitch = (pitch - speed).abs() > 0.01 || (speed - 1.0).abs() < 0.01;
            }
            Command::Loop(part) => stage.looped = part,
            Command::Load { .. } | Command::Stop => {
                stage.looped = None;
                if stage.open.take().is_some()
                    && let Some(site) = self.site()
                {
                    site.rest();
                }
            }
            _ => {}
        }
        let Some(open) = &mut stage.open else { return self.motor.send(command) };
        match command {
            Command::Play | Command::Pause => {
                open.at = open.now(stage.state.speed);
                open.since = None;
                stage.state.play = matches!(command, Command::Play);
            }
            Command::Seek(seconds) => {
                open.at = seconds;
                open.since = open.since.map(|_| Instant::now());
                stage.state.seek = (stage.state.seek.0 + 1, seconds);
            }
            Command::Volume(_) | Command::Speed(..) => self.motor.send(command),
            // Sıradaki şarkı motora ancak YouTube'un çaldığı bitince verilir.
            Command::Preload { .. } | Command::Loop(_) => return,
            _ => return self.motor.send(command),
        }
        if let Some(site) = self.site() {
            site.change(open.token, stage.state);
        }
    }

    /// Klip, görüntüyü motorun saatine göre ilerletir.
    pub fn motor(&self) -> Player {
        self.motor.clone()
    }

    pub fn position(&self) -> Option<(u64, f64)> {
        let stage = self.stage.borrow();
        match &stage.open {
            Some(open) => Some((open.token, open.now(stage.state.speed))),
            None => self.motor.position(),
        }
    }

    /// Sıradakini YouTube'un oynatıcısı çalacak; araya giren sessizlik kısalsın diye tarayıcı önceden başlar.
    pub fn warm_site(&self) {
        if self.site_ready()
            && let Some(site) = self.site()
        {
            site.warm();
        }
    }

    /// Şarkı gerekirse YouTube'un oynatıcısına bırakılabilir mi.
    pub fn site_ready(&self) -> bool {
        account::signed_in() && self.site().is_some()
    }

    /// Şarkıyı YouTube'un kendi oynatıcısında açar. Oturum ya da gereken bileşen yoksa `false`.
    fn open_on_site(&self, token: u64, video: &str, at: f64, play: bool) -> bool {
        let (Some((turn, cookies)), Some(site)) = (account::cookies(), self.site()) else { return false };
        self.motor.send(Command::Stop);
        let stage = &mut *self.stage.borrow_mut();
        stage.open = Some(Open { token, turn, at, since: None, asked: false, ad: false, waiting: true });
        stage.state = State { play, seek: (stage.state.seek.0 + 1, at), ..stage.state };
        stage.looped = None;
        let (state, confirmed) = (stage.state, stage.confirmed);
        site.open(Opening { token, video: video.into(), state, confirmed, cookies });
        true
    }

    /// Şarkıyı YouTube'un oynatıcısı çalıyor; dinleneni hesabın geçmişine de o yazar.
    pub fn on_site(&self) -> bool {
        self.stage.borrow().open.is_some()
    }

    /// Hesap değişti: eski oturumun sayfası kapanır. Çalan şarkı ondaysa `true` döner.
    pub fn forget_site(&self) -> bool {
        if let Some(Some(site)) = self.site.get() {
            site.close();
        }
        let stage = &mut *self.stage.borrow_mut();
        stage.confirmed = false;
        stage.open.take().is_some()
    }
}

impl Open {
    fn now(&self, speed: f32) -> f64 {
        self.at + self.since.map_or(0.0, |since| since.elapsed().as_secs_f64() * f64::from(speed))
    }
}

impl Core {
    /// Yaş sınırlı ya da oturumsuz verilmeyen şarkı: kimin dinleyebileceğine YouTube karar versin diye onun
    /// oynatıcısına bırakılır.
    pub fn leave_to_site(&mut self, token: u64, video: &str, at: f64, play: bool) -> bool {
        let opened = self.player.open_on_site(token, video, at, play);
        if opened {
            log::info!("şarkı YouTube'un oynatıcısında açılıyor");
            self.now().set_buffering(play);
        }
        opened
    }

    /// Oturum açılınca, kapanınca ya da düşünce
    pub fn account_moved(&mut self) {
        let at = self.position();
        if self.player.forget_site() {
            self.lose_song(at);
        }
    }

    fn on_site(&mut self, token: u64, news: SiteNews) {
        let open = {
            let stage = self.player.stage.borrow();
            stage.open.as_ref().filter(|open| open.token == token).map(|open| (open.turn, open.asked, open.ad))
        };
        // Şarkı bu arada değişmiş olabilir.
        let Some((turn, asked, in_ad)) = open else { return };
        match news {
            SiteNews::Page(PageNews::Started { of }) => {
                if asked {
                    self.player.stage.borrow_mut().confirmed = true;
                }
                self.know_duration(of);
                self.on_audio(Event::Started(token));
            }
            SiteNews::Page(PageNews::Place { at, ad, moving, waiting, .. }) => {
                if ad && !in_ad {
                    self.toast(lang::t("YouTube is playing an ad"));
                }
                self.move_site(at, ad, moving, waiting);
            }
            SiteNews::Page(PageNews::Ended) => self.on_audio(Event::Ended(token)),
            SiteNews::Page(PageNews::Asks) => {
                if let Some(open) = &mut self.player.stage.borrow_mut().open {
                    open.asked = true;
                }
                self.now().set_buffering(false);
                self.toast(lang::t("YouTube wants your approval for this song. Answer in the window that opened."));
            }
            SiteNews::Page(PageNews::Refused { status, reason }) => match status.as_str() {
                "OFFLINE" => self.interrupt(explain(&NetError::Offline)),
                "LATE" | "ELSEWHERE" => self.skip_doubted(),
                _ => self.skip_broken(reason),
            },
            SiteNews::Page(PageNews::Hello) => {}
            SiteNews::Cookies(cookies) => account::keep(turn, cookies),
            SiteNews::Closed => self.lose_song(self.position()),
            SiteNews::Lost => self.skip_doubted(),
        }
    }

    fn move_site(&mut self, at: f64, ad: bool, moving: bool, waiting: bool) {
        let mut back = None;
        let mut hold = None;
        {
            let stage = &mut *self.player.stage.borrow_mut();
            let Some(open) = &mut stage.open else { return };
            open.ad = ad;
            // Reklamın saniyesi şarkının yeri değildir.
            if ad {
                open.since = None;
            } else if at > 0.0 {
                (open.at, open.since) = (at, moving.then(Instant::now));
                back = stage.looped.filter(|(_, end)| at >= *end).map(|(start, _)| start);
            }
            if open.waiting != waiting {
                open.waiting = waiting;
                hold = Some(waiting);
            }
        }
        if let Some(start) = back {
            self.player.send(Command::Seek(start));
        }
        if let Some(waiting) = hold {
            self.on_audio(Event::Buffering(waiting));
        }
    }
}
