//! Çalma akışı: sıra, akış adresi, bir sonraki şarkının hazırlanması, sözler ve kapağın renkleri.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use slint::platform::Key as Keyboard;
use slint::{ComponentHandle, Model, ModelRc, SharedString, TimerMode, VecModel};

use super::lists::Undo;
use super::words::{self, Words};
use super::{Core, clock, core, explain};
use crate::audio::{Command, Event, Failure};
use crate::covers::{self, Key, Mood, Outline};
use crate::jobs::Pool;
use crate::net;
use crate::queue::{Queue, Repeat};
use crate::room::{self, Act};
use crate::store::{self, Session};
use crate::system::Song;
use crate::youtube;
use crate::youtube::account;
use crate::youtube::content::{Page, PlayTarget, QueuePage, QueueTrack, TrackTabs};
use crate::youtube::stream::{self, Stream, StreamError};
use crate::{App, LyricsState, MiniPanel, Now, QueueRow, Shell, Tab, lang};

pub struct Playback {
    pub queue: Queue,
    rows: Rc<VecModel<QueueRow>>,
    /// Akış istekleri; sayfa istekleri şarkının başlamasını bekletmesin diye ayrıdır.
    pub streams: Pool,
    last_token: u64,
    /// Motordaki şarkı
    loaded: Option<Loaded>,
    /// Ara vermeden geçilecek olan
    next: Option<Loaded>,
    /// Sıradaki şarkıyı YouTube'un kendi oynatıcısı çalacak.
    limited_next: bool,
    /// Kullanıcı çalmasını istiyor mu.
    wanted: bool,
    /// Geri yüklenen oturumda kalınan yer
    resume: f64,
    request: u64,
    extending: bool,
    autoplay: Option<PlayTarget>,
    /// Üst üste çalınamayan şarkılar; hepsi açılmıyorsa sıra sonuna kadar atlanmaz.
    failures: u32,
    /// Üst üste çalınamayanların ilki; vazgeçilince ona dönülür.
    first_broken: Option<u64>,
    /// Adresi son zamanlarda geri çevrilen şarkı, kaç kez yenilendiği ve ilkinin anı.
    renewals: (u64, u32, Instant),
    /// Sesin gelmesi bekleniyorsa ne zamandan beri
    waiting: Option<Instant>,
    /// En son duyulan yükleme; aynı şarkı YouTube'un oynatıcısında sürerse yeniden bildirilmez.
    heard: u64,
    /// Çalan şarkının gerisi alınamıyor; elde kalan ses bitince ne yapılacağına bakılır.
    dried: Option<Dried>,
    tabs: Option<(String, TrackTabs)>,
    pub words: Words,
    related_of: String,
    tick: Duration,
    /// Geçerli şarkının istendiği an
    asked: Instant,
    /// Başlatılan şarkıların sayacı; geçilen şarkının uzayan isteği buna bakıp bırakılır.
    started: Arc<AtomicU64>,
    /// Birlikte dinlerken uygulanan hız
    pub speed: f32,
    /// Sistemin medya kartına en son ne zaman hangi saniyenin bildirildiği; kart arasını kendisi sayar.
    told: Cell<(Instant, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Loaded {
    token: u64,
    entry: u64,
}

/// Gerisi neden alınamadı; adres birkaç kez üst üste geri çevrildiyse neden yoktur.
type Dried = Option<StreamError>;

const KEEP_AHEAD: usize = 4;
const GIVE_UP_AFTER: u32 = 2;
/// Bir şarkının adresi bu süre içinde en çok bu kadar yenilenir; fazlası YouTube'un sınırına takılır.
const RENEWALS: u32 = 3;
const RENEWALS_WITHIN: Duration = Duration::from_secs(60);
/// Baştan bu kadar saniye geçtiyse "önceki" şarkıyı başa sarar.
const RESTART_AFTER: f64 = 3.0;
/// Sıradakini YouTube'un oynatıcısı çalacaksa onun sayfası bu kadar saniye kala hazırlanır.
const WARM_BEFORE: f64 = 12.0;
const BAR_STEP: f64 = 0.24;
/// Medya kartı gerçek yerden bu kadar saniye ayrılınca düzeltilir.
const CARD_DRIFT: f64 = 1.0;

impl Playback {
    pub fn new(ui: &App) -> Self {
        let rows = Rc::new(VecModel::default());
        ui.global::<Now>().set_queue(ModelRc::from(Rc::clone(&rows)));
        Self {
            queue: Queue::default(),
            rows,
            streams: Pool::new("akış", 2),
            last_token: 0,
            loaded: None,
            next: None,
            limited_next: false,
            wanted: false,
            resume: 0.0,
            request: 0,
            extending: false,
            autoplay: None,
            failures: 0,
            first_broken: None,
            renewals: (0, 0, Instant::now()),
            waiting: None,
            heard: 0,
            dried: None,
            tabs: None,
            words: Words::default(),
            related_of: String::new(),
            tick: Duration::ZERO,
            asked: Instant::now(),
            started: Arc::default(),
            speed: 1.0,
            told: Cell::new((Instant::now(), 0.0)),
        }
    }

    fn token(&mut self, entry: u64) -> Loaded {
        self.last_token += 1;
        Loaded { token: self.last_token, entry }
    }

    /// Arka plandaki isteğe verilir: o arada başka bir şarkı başlatıldıysa `false` döner.
    pub fn still_wanted(&self) -> impl Fn() -> bool + Send + 'static {
        let (started, mine) = (Arc::clone(&self.started), self.started.load(Ordering::Relaxed));
        move || started.load(Ordering::Relaxed) == mine
    }

    /// Duyulan (ya da yüklenen) şarkının motordaki numarası.
    pub fn token_now(&self) -> Option<u64> {
        self.loaded.map(|loaded| loaded.token)
    }

    fn track(&self) -> Option<&QueueTrack> {
        self.queue.current().map(|entry| &entry.track)
    }
}

/// YouTube şarkıyı oturumsuz vermek istemiyor; hesap açıksa kendi oynatıcısı çalar.
fn reluctant(result: &Result<Stream, StreamError>) -> bool {
    match result {
        Ok(stream) => stream.shaky,
        Err(error) => !matches!(error, StreamError::Net(_) | StreamError::AgeLimited),
    }
}

/// Ana ve küçük pencerenin denetimleri aynı işlere bağlanır.
pub fn connect(now: &Now, shell: &Shell) {
    now.on_toggle(|| core(Core::toggle));
    now.on_next(|| core(Core::skip));
    now.on_previous(|| core(Core::previous));
    now.on_seek(|seconds| core(|core| core.seek(f64::from(seconds))));
    now.on_set_volume(|volume| core(|core| core.set_volume(volume)));
    now.on_toggle_mute(|| core(Core::toggle_mute));
    now.on_toggle_shuffle(|| core(Core::toggle_shuffle));
    now.on_cycle_repeat(|| core(Core::cycle_repeat));
    now.on_jump(|id| core(|core| core.jump(id as u64)));
    now.on_remove(|id| core(|core| core.remove_from_queue(id as u64)));
    now.on_move(|id, to| core(|core| core.move_in_queue(id as u64, to.max(0) as usize)));
    now.on_clear_queue(|| {
        core(|core| {
            if core.asks_room(|| None) {
                return;
            }
            let before = core.playback.queue.clone();
            core.playback.queue.clear_upcoming();
            core.playback.autoplay = None;
            core.queue_changed();
            if before.remaining() > 0 {
                core.offer_undo(lang::t("Queue cleared"), Undo::Queue(Box::new(before)));
            }
        });
    });
    now.on_queue_menu(|id, x, y| core(|core| core.track_menu(Some(id as u64), x, y)));
    now.on_track_menu(|x, y| core(|core| core.track_menu(None, x, y)));
    now.on_open_artist(|| {
        core(|core| {
            let artist = core.playback.track().and_then(|track| track.artists.iter().find_map(|a| a.browse_id.clone()));
            if let Some(artist) = artist {
                core.browse(&artist, None);
            }
        });
    });
    now.on_open_album(|| {
        core(|core| {
            let album = core.playback.track().and_then(|track| track.album.as_ref()?.browse_id.clone());
            if let Some(album) = album {
                core.browse(&album, None);
            }
        });
    });
    now.on_tab_shown(|_| core(Core::fill_tab));
    shell.on_key(|text, control| {
        let known = shortcut(&text, control);
        if let Some(action) = known {
            core(|core| core.shortcut(action));
        }
        known.is_some()
    });
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shortcut {
    Toggle,
    Next,
    Previous,
    Seek(f64),
    Louder(f32),
    Mute,
    Shuffle,
    Repeat,
    Loop,
}

/// YouTube Music'in kendi kısayolları ve alışılmış ok tuşları.
fn shortcut(text: &str, control: bool) -> Option<Shortcut> {
    let is = |key: Keyboard| text == SharedString::from(key).as_str();
    Some(match text {
        " " | ";" => Shortcut::Toggle,
        "j" => Shortcut::Next,
        "k" => Shortcut::Previous,
        "h" => Shortcut::Seek(-10.0),
        "l" if !control => Shortcut::Seek(10.0),
        "m" => Shortcut::Mute,
        "b" if !control => Shortcut::Loop,
        "s" if !control => Shortcut::Shuffle,
        "r" if !control => Shortcut::Repeat,
        "=" | "+" => Shortcut::Louder(0.05),
        "-" => Shortcut::Louder(-0.05),
        _ if is(Keyboard::RightArrow) && control => Shortcut::Next,
        _ if is(Keyboard::LeftArrow) && control => Shortcut::Previous,
        _ if is(Keyboard::RightArrow) => Shortcut::Seek(5.0),
        _ if is(Keyboard::LeftArrow) => Shortcut::Seek(-5.0),
        _ if is(Keyboard::UpArrow) && control => Shortcut::Louder(0.05),
        _ if is(Keyboard::DownArrow) && control => Shortcut::Louder(-0.05),
        _ => return None,
    })
}

impl Core {
    fn shortcut(&mut self, action: Shortcut) {
        match action {
            Shortcut::Toggle => self.toggle(),
            Shortcut::Next => self.skip(),
            Shortcut::Previous => self.previous(),
            Shortcut::Seek(step) => {
                let length = self.playback.track().map_or(0, |track| track.duration);
                self.seek((self.position() + step).clamp(0.0, f64::from(length)));
            }
            Shortcut::Louder(step) => self.louder(step),
            Shortcut::Mute => self.toggle_mute(),
            Shortcut::Shuffle => self.toggle_shuffle(),
            Shortcut::Repeat => self.cycle_repeat(),
            Shortcut::Loop => self.mark_loop(),
        }
    }

    /// Son oturumun sırası duraklatılmış olarak gelir.
    pub fn restore(&mut self) {
        let Session { queue, position } = store::load_session();
        self.playback.queue = queue;
        self.playback.resume = position;
        let now = self.now();
        now.set_volume(self.settings.volume);
        now.set_muted(self.settings.muted);
        if self.playback.queue.current().is_some() {
            self.show_song();
            self.now().set_position(position as f32);
        }
        self.show_queue();
    }

    pub fn save_session(&mut self) {
        let session = Session { position: self.position(), queue: self.playback.queue.clone() };
        store::save_session(&session);
        self.settings.visitor = youtube::visitor();
        self.save_settings();
    }

    pub fn position(&self) -> f64 {
        match self.playback.loaded {
            Some(loaded) => self
                .player
                .position()
                .filter(|(token, _)| *token == loaded.token)
                .map_or(self.playback.resume, |(_, seconds)| seconds),
            None => self.playback.resume,
        }
    }

    /// Yeni bir şey çalar. Şarkı biliniyorsa listesi beklenmeden başlar.
    pub fn play(&mut self, target: PlayTarget, seed: Option<QueueTrack>) {
        if self.asks_room(|| Some(Act::Play { target: target.clone(), song: seed.clone() })) {
            return;
        }
        self.playback.request += 1;
        self.playback.extending = false;
        self.playback.failures = 0;
        self.playback.autoplay = None;
        self.playback.wanted = true;
        let request = self.playback.request;
        let seeded = seed.is_some();
        match seed {
            Some(track) => {
                self.playback.queue.replace(vec![track], 0);
                self.start(0.0);
            }
            None => {
                self.player.send(Command::Pause);
                self.show_playing();
                self.now().set_buffering(true);
            }
        }
        let ask = move || youtube::queue(&target);
        self.api.ask(ask, move |result| core(|core| core.queue_arrived(request, seeded, result)));
    }

    /// Hazır bir şarkı listesini baştan çalar.
    pub fn play_tracks(&mut self, tracks: Vec<QueueTrack>) {
        if !self.asks_room(|| Some(Act::PlayAll(tracks.iter().take(room::QUEUE).cloned().collect()))) {
            self.play_from(tracks, 0.0, true);
        }
    }

    pub fn play_from(&mut self, tracks: Vec<QueueTrack>, at: f64, wanted: bool) {
        self.playback.request += 1;
        self.playback.extending = false;
        self.playback.failures = 0;
        self.playback.autoplay = None;
        self.playback.wanted = wanted;
        self.playback.queue.replace(tracks, 0);
        self.playback.queue.continuation = None;
        self.start(at);
    }

    fn queue_arrived(&mut self, request: u64, seeded: bool, result: net::Result<QueuePage>) {
        if request != self.playback.request {
            return;
        }
        let page = match result {
            Ok(page) if !page.tracks.is_empty() => page,
            Ok(_) if seeded => return,
            Ok(_) => return self.give_up(lang::t("Nothing to play here")),
            Err(error) if seeded => return log::warn!("sıra alınamadı: {error}"),
            Err(error) => return self.give_up(explain(&error)),
        };
        if seeded {
            self.playback.queue.surround(page.tracks, page.selected);
        } else {
            self.playback.queue.replace(page.tracks, page.selected);
        }
        self.playback.queue.continuation = page.continuation;
        self.playback.autoplay = page.autoplay;
        if let Some(track) = self.playback.track() {
            self.playback.tabs = Some((track.video_id.clone(), page.tabs));
        }
        if seeded {
            self.show_song();
            self.queue_changed();
        } else {
            self.start(0.0);
        }
    }

    fn give_up(&mut self, reason: String) {
        self.playback.wanted = false;
        self.player.send(Command::Pause);
        self.show_playing();
        self.toast(reason);
    }

    /// Sıradaki geçerli şarkıyı baştan ya da verilen yerden yükler.
    fn start(&mut self, at: f64) {
        if let Some(id) = self.playback.queue.current().map(|entry| entry.id) {
            self.prefer_clip(id);
        }
        let Some(entry) = self.playback.queue.current() else { return };
        let (id, video_id) = (entry.id, entry.track.video_id.clone());
        let loaded = self.playback.token(id);
        self.playback.loaded = Some(loaded);
        self.playback.next = None;
        self.playback.dried = None;
        self.playback.limited_next = false;
        self.playback.resume = at;
        self.playback.asked = Instant::now();
        self.playback.started.fetch_add(1, Ordering::Relaxed);
        self.player.send(Command::Stop);
        self.show_song();
        self.show_queue();
        self.now().set_position(at as f32);
        self.now().set_buffering(true);
        self.show_playing();
        let wanted = self.playback.still_wanted();
        self.playback.streams.ask(
            move || stream::resolve(&video_id, wanted),
            move |result| {
                core(|core| core.stream_arrived(loaded, result));
            },
        );
    }

    fn stream_arrived(&mut self, loaded: Loaded, result: Result<Stream, StreamError>) {
        if self.playback.loaded != Some(loaded) {
            return;
        }
        if reluctant(&result) && self.hand_over(loaded.token) {
            return;
        }
        match result {
            Ok(stream) => {
                self.know_duration(stream.duration);
                // Adres beklenirken başka bir yere sarılmış olabilir.
                let start = self.playback.resume;
                self.player.send(Command::Load { token: loaded.token, source: stream.audio, start });
                if self.playback.wanted {
                    self.player.send(Command::Play);
                } else {
                    self.now().set_buffering(false);
                }
            }
            Err(StreamError::Net(error)) => self.interrupt(explain(&error)),
            Err(StreamError::Refused(reason)) => self.skip_broken(reason),
            Err(StreamError::Doubted) => self.skip_doubted(),
            Err(StreamError::AgeLimited) if self.drop_clip() => self.start(self.playback.resume),
            Err(StreamError::AgeLimited) => {
                if self.hand_over(loaded.token) {
                    return;
                }
                let title = self.playback.track().map(|track| track.title.clone()).unwrap_or_default();
                let text = if cfg!(windows) && !account::signed_in() {
                    "{0} is age-restricted. Sign in to play it."
                } else {
                    "{0} is age-restricted and can't be played here"
                };
                self.skip_broken(lang::with(text, &title));
            }
            Err(StreamError::NoStream) => self.skip_broken(String::new()),
        }
    }

    /// Geçerli şarkıyı bulunduğu yerden YouTube'un kendi oynatıcısına bırakır. Oturum yoksa `false`.
    fn hand_over(&mut self, token: u64) -> bool {
        let at = self.position();
        self.playback.asked = Instant::now();
        let Some(video) = self.playback.track().map(|track| track.video_id.clone()) else { return false };
        self.leave_to_site(token, &video, at, self.playback.wanted)
    }

    /// Bağlantı ya da aygıt sorunu: şarkı yerinde kalır, "çal" kaldığı yerden yeniden dener.
    pub fn interrupt(&mut self, reason: String) {
        log::warn!("çalma durdu: {reason}");
        self.lose_song(self.position());
        self.toast(reason);
    }

    /// Şarkı `at` saniyesinde durur ve elde tutulmaz.
    pub fn lose_song(&mut self, at: f64) {
        self.playback.resume = at;
        self.playback.loaded = None;
        self.playback.next = None;
        self.playback.dried = None;
        self.playback.wanted = false;
        self.player.send(Command::Stop);
        self.now().set_buffering(false);
        self.show_playing();
    }

    fn retry_later(&self) -> String {
        let title = self.playback.track().map(|track| track.title.as_str()).unwrap_or_default();
        lang::with("YouTube didn't open {0} right now. Try again in a moment.", title)
    }

    pub fn skip_doubted(&mut self) {
        self.skip_broken(self.retry_later());
    }

    pub fn skip_broken(&mut self, reason: String) {
        let title = self.playback.track().map(|track| track.title.clone()).unwrap_or_default();
        log::warn!("çalınamadı: {title}: {reason}");
        let reason = if reason.is_empty() { lang::with("{0} can't be played", &title) } else { reason };
        self.playback.failures += 1;
        if self.playback.failures == 1 {
            self.playback.first_broken = self.playback.queue.current().map(|entry| entry.id);
        }
        if self.playback.failures >= GIVE_UP_AFTER || self.playback.queue.remaining() == 0 {
            self.playback.failures = 0;
            if let Some(first) = self.playback.first_broken.take() {
                self.playback.queue.select(first);
                self.show_song();
                self.show_queue();
            }
            return self.interrupt(reason);
        }
        self.toast(reason);
        self.go_on(true);
    }

    pub fn know_duration(&mut self, seconds: f64) {
        if let Some(entry) = self.playback.queue.current_mut()
            && seconds >= 1.0
        {
            let waiting = entry.track.duration == 0;
            entry.track.duration = seconds.round() as u32;
            self.now().set_duration(seconds as f32);
            if waiting {
                self.fill_tab();
            }
        }
    }

    pub fn on_audio(&mut self, event: Event) {
        let current = self.playback.loaded.map(|loaded| loaded.token);
        match event {
            Event::Started(token) => {
                if let Some(next) = self.playback.next.filter(|next| next.token == token) {
                    self.playback.loaded = Some(next);
                    self.playback.next = None;
                    self.playback.dried = None;
                    self.playback.queue.select(next.entry);
                    self.playback.asked = Instant::now();
                    self.show_song();
                    self.show_queue();
                } else if current != Some(token) {
                    return;
                }
                self.playback.failures = 0;
                log::info!("şarkı {} ms'de duyuldu", self.playback.asked.elapsed().as_millis());
                self.now().set_buffering(false);
                self.update_media_state();
                self.announce();
                if std::mem::replace(&mut self.playback.heard, token) != token {
                    self.notify_song();
                }
                self.save_session();
                self.follow_clip();
                self.prepare_next();
                self.extend_queue();
            }
            Event::Buffering(waiting) => {
                self.note_wait(waiting);
                self.now().set_buffering(waiting);
                if waiting {
                    self.cut_short();
                }
            }
            Event::Ended(token) if current == Some(token) => self.go_on(false),
            Event::Expired(token) => self.renew(token),
            Event::Failed(token, failure) => self.failed(token, failure),
            Event::Ended(_) => {}
        }
    }

    fn failed(&mut self, token: u64, failure: Failure) {
        if self.playback.next.is_some_and(|next| next.token == token) {
            // Hazırlanamayan şarkı, sırası gelince baştan denenir.
            self.playback.next = None;
            self.player.send(Command::ClearNext);
            return;
        }
        if failure == Failure::Device {
            return self.interrupt(lang::t("The sound device couldn't be opened"));
        }
        if self.playback.loaded.is_none_or(|loaded| loaded.token != token) {
            return;
        }
        if let Some(track) = self.playback.track() {
            stream::forget(&track.video_id);
        }
        match failure {
            Failure::Network => self.interrupt(explain(&net::NetError::Offline)),
            Failure::Stream | Failure::Device => self.skip_broken(String::new()),
        }
    }

    /// Adres geri çevrildi: yenisi istenir ve şarkı kaldığı yerden sürer.
    fn renew(&mut self, token: u64) {
        let known = [self.playback.loaded, self.playback.next].into_iter().flatten().find(|l| l.token == token);
        let entry = known.and_then(|known| self.playback.queue.entries().iter().find(|entry| entry.id == known.entry));
        let Some(video_id) = entry.map(|entry| entry.track.video_id.clone()) else { return };
        let current = self.playback.token_now() == Some(token);
        let mut spent = false;
        if current {
            let (of, count, since) = &mut self.playback.renewals;
            if *of != token || since.elapsed() > RENEWALS_WITHIN {
                (*of, *count, *since) = (token, 0, Instant::now());
            }
            *count += 1;
            spent = *count > RENEWALS;
        }
        stream::reject(&video_id);
        if spent {
            return self.dry(token, None);
        }
        let wanted = self.playback.still_wanted();
        let ask = move || stream::resolve(&video_id, wanted);
        self.playback.streams.ask(ask, move |result| {
            core(|core| match result {
                // Sıradaki için ısrar edilmez, sırası gelince yeniden sorulur.
                Ok(stream)
                    if stream.shaky && (core.player.site_ready() || core.playback.token_now() != Some(token)) =>
                {
                    core.dry(token, None);
                }
                Ok(stream) => core.player.send(Command::Replace { token, source: stream.audio }),
                Err(error) => {
                    log::warn!("adres yenilenemedi: {error:?}");
                    core.dry(token, Some(error));
                }
            });
        });
    }

    /// Şarkının gerisi alınamıyor. Elde kalan ses çalınmaya devam eder.
    fn dry(&mut self, token: u64, reason: Dried) {
        if self.playback.token_now() != Some(token) {
            self.failed(token, Failure::Stream);
            self.playback.limited_next = self.player.site_ready();
            return;
        }
        self.player.warm_site();
        self.playback.dried = Some(reason);
        if self.playback.waiting.is_some() {
            self.cut_short();
        }
    }

    /// Eldeki ses de bitti: gerisini YouTube'un oynatıcısı çalar. O da yoksa şarkı kaldığı yerde bekler;
    /// sıradakiler aynı yanıtı alacağından geçilmez.
    fn cut_short(&mut self) {
        let Some(reason) = self.playback.dried.take() else { return };
        if self.playback.token_now().is_some_and(|token| self.hand_over(token)) {
            return;
        }
        self.interrupt(match reason {
            Some(StreamError::Net(error)) => explain(&error),
            Some(StreamError::Refused(reason)) if !reason.is_empty() => reason,
            _ => self.retry_later(),
        });
    }

    fn note_wait(&mut self, waiting: bool) {
        let since = std::mem::replace(&mut self.playback.waiting, waiting.then(Instant::now));
        if let Some(waited) = since.map(|since| since.elapsed()).filter(|waited| !waiting && waited.as_secs() >= 1) {
            log::warn!("ses {} ms beklendi", waited.as_millis());
        }
    }

    /// Şarkı bitti ya da geçildi.
    fn go_on(&mut self, manual: bool) {
        if !manual && self.sleeps_now() {
            if let Some(id) = self.playback.queue.upcoming(false).map(|entry| entry.id) {
                self.playback.queue.select(id);
            }
            self.playback.loaded = None;
            self.playback.resume = 0.0;
            self.playback.wanted = false;
            self.player.send(Command::Stop);
            self.show_song();
            self.show_queue();
            self.now().set_position(0.0);
            return self.show_playing();
        }
        let Some(id) = self.playback.queue.upcoming(manual).map(|entry| entry.id) else {
            if self.settings.autoplay && self.playback.extending {
                // Devamı yolda; gelince kendiliğinden başlar.
                self.playback.loaded = None;
                self.player.send(Command::Stop);
                self.now().set_buffering(true);
                return;
            }
            self.playback.loaded = None;
            self.playback.resume = 0.0;
            self.playback.wanted = false;
            self.player.send(Command::Stop);
            self.now().set_position(0.0);
            self.now().set_buffering(false);
            self.show_playing();
            return;
        };
        self.playback.queue.select(id);
        self.start(0.0);
    }

    pub fn skip(&mut self) {
        if self.asks_room(|| Some(Act::Skip)) {
            return;
        }
        if self.playback.queue.upcoming(true).is_some() || self.playback.extending {
            self.playback.failures = 0;
            self.go_on(true);
        } else {
            self.toast(lang::t("This is the end of the queue"));
        }
    }

    pub fn previous(&mut self) {
        if self.asks_room(|| Some(Act::Previous)) {
            return;
        }
        let previous = self.playback.queue.previous().map(|entry| entry.id);
        match previous {
            Some(id) if self.position() < RESTART_AFTER => {
                self.playback.queue.select(id);
                self.start(0.0);
            }
            _ => self.seek(0.0),
        }
    }

    pub fn jump(&mut self, id: u64) {
        let video_id = self.playback.queue.entries().iter().find(|entry| entry.id == id);
        let video_id = video_id.map(|entry| entry.track.video_id.clone());
        if self.asks_room(|| video_id.map(Act::Jump)) {
            return;
        }
        if self.playback.queue.select(id) {
            self.playback.failures = 0;
            self.playback.wanted = true;
            self.start(0.0);
        }
    }

    /// Aynı yerden, sıradaki kaydın şimdiki haliyle sürer.
    pub fn continue_here(&mut self) {
        let position = self.position();
        self.start(position);
    }

    pub fn toggle(&mut self) {
        if self.playback.queue.current().is_none() || self.asks_room(|| Some(Act::Toggle)) {
            return;
        }
        self.playback.wanted = !self.playback.wanted;
        if self.playback.loaded.is_none() {
            self.start(self.playback.resume);
        } else {
            self.player.send(if self.playback.wanted { Command::Play } else { Command::Pause });
        }
        self.show_playing();
        if !self.playback.wanted {
            self.save_session();
        }
        self.announce();
    }

    /// Kullanıcı uyurken ya da kapatırken: odadaysa odayı değil yalnızca burayı susturur.
    pub fn pause(&mut self) {
        if self.playback.wanted {
            if self.visiting() {
                self.leave_room();
            }
            self.toggle();
        }
    }

    pub fn seek(&mut self, seconds: f64) {
        if self.asks_room(|| Some(Act::Seek(seconds))) {
            return self.now().set_position(self.position() as f32);
        }
        self.playback.resume = seconds;
        // Baştaki ses hâlâ alınabilir; alınamazsa adres yeniden sorulur.
        self.playback.dried = None;
        self.now().set_position(seconds as f32);
        if self.playback.loaded.is_some() {
            self.player.send(Command::Seek(seconds));
        }
        self.update_media_state();
        if seconds < 1.0 {
            self.listen_again();
        }
        self.announce();
        self.show_line(seconds);
    }

    /// Sıradaki şarkıya kendiliğinden geçişi beklemeden denemek için.
    pub fn seek_near_end(&mut self) {
        let length = self.playback.track().map_or(0, |track| track.duration);
        self.seek(f64::from(length.saturating_sub(12)));
    }

    pub fn louder(&mut self, step: f32) {
        self.set_volume((self.settings.volume + step).clamp(0.0, 1.0));
    }

    fn set_volume(&mut self, volume: f32) {
        self.settings.volume = volume;
        self.settings.muted = false;
        self.volume_changed();
    }

    pub fn toggle_mute(&mut self) {
        self.settings.muted = !self.settings.muted;
        self.volume_changed();
    }

    fn volume_changed(&self) {
        let (volume, muted) = (self.settings.volume, self.settings.muted);
        self.player.send(Command::Volume(if muted { 0.0 } else { volume }));
        self.now().set_volume(volume);
        self.now().set_muted(muted);
    }

    pub fn toggle_shuffle(&mut self) {
        if self.asks_room(|| None) {
            return;
        }
        let on = !self.playback.queue.shuffled();
        self.playback.queue.set_shuffle(on, |count| fastrand::usize(..count));
        self.queue_changed();
    }

    pub fn cycle_repeat(&mut self) {
        if self.asks_room(|| None) {
            return;
        }
        self.playback.queue.repeat = self.playback.queue.repeat.next();
        self.queue_changed();
    }

    pub fn enqueue(&mut self, track: QueueTrack, next: bool) {
        if self.asks_room(|| Some(Act::Enqueue { song: track.clone(), next })) {
            return;
        }
        if self.playback.queue.current().is_none() {
            self.playback.queue.replace(vec![track], 0);
            self.playback.wanted = true;
            return self.start(0.0);
        }
        if next {
            self.playback.queue.play_next(track);
            self.toast(lang::t("Plays next"));
        } else {
            self.playback.queue.extend(vec![track]);
            self.toast(lang::t("Added to queue"));
        }
        self.queue_changed();
    }

    pub fn enqueue_all(&mut self, tracks: Vec<QueueTrack>, next: bool) {
        let count = tracks.len();
        // Sıradaki yerleri seçildikleri sıra olsun diye "sonra çal" sondan başlar; boş sırada ilki çalar.
        if next && self.playback.queue.current().is_some() {
            tracks.into_iter().rev().for_each(|track| self.enqueue(track, true));
        } else {
            tracks.into_iter().for_each(|track| self.enqueue(track, false));
        }
        if count > 1 && !self.visiting() {
            let text = if next { "Songs that play next: {0}" } else { "Songs added to queue: {0}" };
            self.toast(lang::with(text, &count.to_string()));
        }
    }

    pub fn remove_from_queue(&mut self, id: u64) {
        if self.asks_room(|| None) {
            return;
        }
        let before = self.playback.queue.clone();
        self.playback.queue.remove(id);
        self.queue_changed();
        self.offer_undo(lang::t("Removed from queue"), Undo::Queue(Box::new(before)));
    }

    pub fn move_in_queue(&mut self, id: u64, to: usize) {
        if self.asks_room(|| None) {
            return;
        }
        self.playback.queue.move_to(id, to);
        self.queue_changed();
    }

    /// Sıra düzenlendi: hazırlanan sonraki şarkı artık başka biri olabilir.
    pub fn queue_changed(&mut self) {
        self.show_queue();
        self.prepare_next();
        self.extend_queue();
    }

    pub fn prepare_next(&mut self) {
        if self.playback.loaded.is_none() {
            return;
        }
        if self.sleep.after_song {
            self.playback.next = None;
            return self.player.send(Command::ClearNext);
        }
        if let Some(id) = self.playback.queue.upcoming(false).map(|entry| entry.id) {
            self.prefer_clip(id);
        }
        let upcoming = self.playback.queue.upcoming(false).map(|entry| (entry.id, entry.track.video_id.clone()));
        if upcoming.as_ref().map(|(id, _)| *id) == self.playback.next.map(|next| next.entry) {
            return;
        }
        self.playback.next = None;
        self.playback.limited_next = false;
        self.player.send(Command::ClearNext);
        let Some((id, video_id)) = upcoming else { return };
        let next = self.playback.token(id);
        self.playback.next = Some(next);
        let wanted = self.playback.still_wanted();
        self.playback.streams.ask(
            move || stream::resolve(&video_id, wanted),
            move |result| {
                core(|core| {
                    if core.playback.next != Some(next) {
                        return;
                    }
                    if reluctant(&result) && core.player.site_ready() {
                        core.playback.next = None;
                        core.playback.limited_next = true;
                        return;
                    }
                    match result {
                        Ok(stream) => core.player.send(Command::Preload { token: next.token, source: stream.audio }),
                        // Nedeni, sırası gelip gerçekten çalınamayınca söylenir.
                        Err(error) => {
                            log::info!("sonraki hazırlanamadı: {error:?}");
                            core.playback.next = None;
                            core.playback.limited_next = matches!(error, StreamError::AgeLimited);
                        }
                    }
                });
            },
        );
    }

    /// Sıranın sonuna yaklaşınca devamını, o da yoksa benzer şarkıları getirir.
    pub fn extend_queue(&mut self) {
        let visiting = self.visiting();
        let playback = &mut self.playback;
        let looping = playback.queue.repeat != Repeat::Off;
        // Konuğun sırası odadan gelir.
        if visiting
            || playback.extending
            || looping
            || playback.queue.remaining() >= KEEP_AHEAD
            || playback.loaded.is_none()
        {
            return;
        }
        let token = playback.queue.continuation.take();
        let Some(track) = playback.queue.entries().last().map(|entry| entry.track.video_id.clone()) else { return };
        if token.is_none() && !self.settings.autoplay {
            return;
        }
        let radio = playback.autoplay.take().unwrap_or_else(|| PlayTarget {
            playlist_id: Some(format!("RDAMVM{track}")),
            video_id: Some(track),
            ..Default::default()
        });
        playback.extending = true;
        let request = playback.request;
        let ask = move || match token {
            Some(token) => youtube::queue_continuation(&token),
            None => youtube::queue(&radio),
        };
        self.api.ask(ask, move |result| core(|core| core.extension_arrived(request, result)));
    }

    fn extension_arrived(&mut self, request: u64, result: net::Result<QueuePage>) {
        if request != self.playback.request {
            return;
        }
        self.playback.extending = false;
        let waiting = self.playback.wanted && self.playback.loaded.is_none();
        match result {
            Ok(page) => {
                let queue = &mut self.playback.queue;
                let known = |track: &QueueTrack| queue.entries().iter().any(|e| e.track.video_id == track.video_id);
                let fresh: Vec<QueueTrack> = page.tracks.into_iter().filter(|track| !known(track)).collect();
                let added = !fresh.is_empty();
                queue.extend(fresh);
                queue.continuation = page.continuation.filter(|_| added);
                if added && !waiting {
                    self.queue_changed();
                }
            }
            Err(error) => log::warn!("sıranın devamı alınamadı: {error}"),
        }
        if waiting {
            self.go_on(true);
        }
    }

    fn show_song(&mut self) {
        let Some(track) = self.playback.track().cloned() else { return };
        let now = self.now();
        let changed = now.get_video_id() != track.video_id.as_str();
        now.set_available(true);
        now.set_title(track.title.as_str().into());
        now.set_artist(track.artist_line().into());
        now.set_album(track.album.as_ref().map(|album| album.name.as_str()).unwrap_or_default().into());
        now.set_cover(track.thumbnail.as_deref().unwrap_or_default().into());
        now.set_video_id(track.video_id.as_str().into());
        if changed || now.get_duration() < 1.0 {
            now.set_duration(track.duration as f32);
        }
        if changed {
            now.set_position(0.0);
            self.clear_loop();
            self.clear_lyrics();
            self.show_mood(track.thumbnail.clone().unwrap_or_default());
            self.update_media();
        }
        self.look_at_rating();
        self.fill_tab();
    }

    /// Medya kartındaki şarkı.
    pub fn update_media(&self) {
        let (Some(card), Some(track)) = (&self.media, self.playback.track()) else { return };
        card.show(&Song {
            title: &track.title,
            artist: &track.artist_line(),
            album: track.album.as_ref().map(|album| album.name.as_str()).unwrap_or_default(),
            cover: &covers::sized(track.thumbnail.as_deref().unwrap_or_default(), 544),
            duration: track.duration,
        });
        self.update_media_state();
    }

    fn update_media_state(&self) {
        if let Some(card) = &self.media {
            let position = self.position();
            self.playback.told.set((Instant::now(), position));
            card.state(self.playback.wanted, position, f64::from(self.now().get_duration()));
        }
    }

    /// Ses beklenince, başa dönünce ya da hız değişince kartın saydığı yer gerçeğinden ayrılır.
    fn correct_media(&self, position: f64) {
        let (at, told) = self.playback.told.get();
        if (told + at.elapsed().as_secs_f64() - position).abs() > CARD_DRIFT {
            self.update_media_state();
        }
    }

    fn show_queue(&self) {
        let queue = &self.playback.queue;
        let playing = queue.current().map(|entry| entry.id);
        let rows: Vec<QueueRow> = queue
            .entries()
            .iter()
            .map(|entry| QueueRow {
                id: entry.id as i32,
                title: entry.track.title.as_str().into(),
                artist: entry.track.artist_line().into(),
                cover: entry.track.thumbnail.as_deref().unwrap_or_default().into(),
                duration: if entry.track.duration > 0 { clock(entry.track.duration as f32) } else { String::new() }
                    .into(),
                playing: Some(entry.id) == playing,
            })
            .collect();
        // Değişmeyen satırlar yerinde kalır; kapaklar yeniden belirmez.
        let model = &self.playback.rows;
        for (index, row) in rows.iter().enumerate() {
            match model.row_data(index) {
                Some(old) if old == *row => {}
                Some(_) => model.set_row_data(index, row.clone()),
                None => model.push(row.clone()),
            }
        }
        while model.row_count() > rows.len() {
            model.remove(model.row_count() - 1);
        }
        let now = self.now();
        now.set_queue_index(queue.index() as i32);
        now.set_shuffled(queue.shuffled());
        now.set_repeat(queue.repeat as i32);
        self.share_queue();
    }

    /// Çalıyor görünümü ve konum saati. Müzik dururken saat de durur.
    pub fn show_playing(&mut self) {
        self.now().set_playing(self.playback.wanted);
        self.update_tray();
        self.update_media_state();
        if self.playback.wanted {
            self.playback.tick = Duration::ZERO;
            self.tick();
        } else {
            self.ticker.stop();
        }
    }

    fn tick(&mut self) {
        self.count_listening();
        self.share();
        self.follow();
        self.update_clip_visibility();
        let position = self.position();
        self.correct_media(position);
        let left = f64::from(self.now().get_duration()) - position;
        if self.playback.limited_next && left < WARM_BEFORE {
            self.playback.limited_next = false;
            self.player.warm_site();
        }
        let main = self.ui.window();
        let drawing = self.mini_open() || (main.is_visible() && !main.is_minimized());
        if drawing {
            let now = self.now();
            // Süre çubuğu tam genişliktedir; her sözcük adımında değil, gözün seçtiği sıklıkta ilerler.
            // Akış gelmeden önceki an başa dönmüş gibi görünmesin.
            if self.playback.loaded.is_some() && (f64::from(now.get_position()) - position).abs() >= BAR_STEP {
                now.set_position(position as f32);
            }
            self.show_line(position);
            if self.settings.ambient {
                self.paint_ambient();
            }
        }
        let lyrics = drawing && self.lyrics_open() && !self.playback.words.lines.is_empty();
        let pace = if lyrics { self.lyrics_pace() } else { Duration::from_millis(if drawing { 400 } else { 1000 }) };
        let pace = self.ambient_pace().filter(|_| drawing && self.settings.ambient).map_or(pace, |step| pace.min(step));
        if pace != self.playback.tick {
            self.playback.tick = pace;
            self.ticker.start(TimerMode::Repeated, pace, || core(Core::tick));
        }
    }

    /// Hangi pencerede olursa olsun şu an görünen sekme.
    fn open_tab(&self) -> Option<Tab> {
        if self.mini_open() {
            return match self.mini_panel() {
                MiniPanel::Lyrics => Some(Tab::Lyrics),
                MiniPanel::None | MiniPanel::Queue => None,
            };
        }
        let shell = self.ui.global::<Shell>();
        shell.get_player_open().then(|| shell.get_tab())
    }

    fn lyrics_open(&self) -> bool {
        self.open_tab() == Some(Tab::Lyrics)
    }

    fn show_mood(&self, cover: String) {
        if cover.is_empty() {
            return;
        }
        let key = Key::new(cover.as_str(), 120, Outline::Square);
        self.playback.streams.ask(
            move || covers::fetch(&key).map(|cover| covers::mood(&cover)),
            move |mood| {
                core(|core| {
                    if let Some(mood) = mood
                        && core.now().get_cover() == cover.as_str()
                    {
                        core.mood_arrived(mood);
                    }
                });
            },
        );
    }

    fn mood_arrived(&mut self, mood: Mood) {
        self.show_tones(mood.tones);
        self.cover_accent_changed(mood.accent);
    }

    pub fn clear_lyrics(&mut self) {
        self.playback.words = Words::default();
        self.playback.related_of.clear();
        let now = self.now();
        now.set_line(-1);
        now.set_lines(ModelRc::default());
        now.set_lyrics_state(LyricsState::Loading);
        self.show_related(None);
    }

    /// Sözler ve benzerler yalnızca sekmesi açıkken istenir.
    pub fn fill_tab(&mut self) {
        self.update_clip_visibility();
        let Some(tab) = self.open_tab() else { return };
        self.look_for_clip();
        let Some(track) = self.playback.track().cloned() else { return };
        let id = track.video_id.clone();
        let tabs = self.playback.tabs.as_ref().filter(|(of, _)| *of == id).map(|(_, tabs)| tabs.clone());
        match tab {
            Tab::Queue => {}
            Tab::Lyrics if self.playback.words.of == id => {}
            // Zamanlı söz süreye göre aranır; akış gelince öğrenilir ve yeniden bakılır.
            Tab::Lyrics if track.duration == 0 && self.playback.wanted => {}
            Tab::Lyrics => {
                self.playback.words.of.clone_from(&id);
                self.now().set_lyrics_state(LyricsState::Loading);
                let synced = self.settings.synced_lyrics;
                let ask = move || words::find(&track, tabs, synced);
                self.api.ask(ask, move |found| core(|core| core.lyrics_arrived(&id, found)));
                // Sözler için saat sıklaşır.
                self.playback.tick = Duration::ZERO;
            }
            Tab::Related if self.playback.related_of == id => {}
            Tab::Related => {
                self.playback.related_of.clone_from(&id);
                let ask = move || {
                    let tabs = tabs.map_or_else(|| youtube::track_tabs(&track.video_id), Ok)?;
                    tabs.related.map(|related| youtube::page(&related, None)).transpose()
                };
                self.api.ask(ask, move |result| core(|core| core.related_arrived(&id, result)));
            }
        }
    }

    fn related_arrived(&mut self, id: &str, result: net::Result<Option<Page>>) {
        if self.playback.related_of != id {
            return;
        }
        match result {
            Ok(page) => {
                if page.is_none() {
                    self.toast(lang::t("No related content"));
                }
                self.show_related(page);
            }
            Err(error) => {
                self.playback.related_of.clear();
                self.toast(explain(&error));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_match_the_site() {
        let right = SharedString::from(Keyboard::RightArrow);
        assert_eq!(shortcut(" ", false), Some(Shortcut::Toggle));
        assert_eq!(shortcut(&right, true), Some(Shortcut::Next));
        assert_eq!(shortcut(&right, false), Some(Shortcut::Seek(5.0)));
        assert_eq!(shortcut("x", false), None);
    }
}
