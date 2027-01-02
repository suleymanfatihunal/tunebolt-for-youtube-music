//! Arayüz ile motorun birleştiği yer. Buradaki her şey arayüzün iş parçacığında çalışır.

mod account;
mod ambient;
mod clip;
mod finder;
mod gallery;
mod hotkeys;
mod import;
mod listened;
mod lists;
mod mini;
mod pages;
mod playback;
mod prefs;
mod speaker;
mod timer;
mod together;
mod trial;
mod updates;
mod window;
mod words;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Image, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::audio::{self, Player};
use crate::covers::{self, Covers, Key, Outline, Pixels};
use crate::jobs::Pool;
use crate::net::NetError;
use crate::services::{Keys, Services};
use crate::store::{self, Settings};
use crate::system::{self, MediaAction, MediaCard};
use crate::youtube;
use crate::{App, Lang, MenuEntry, Mini, Page as PageState, Shape, Shell, Tray, lang};
use pages::Pages;
use playback::Playback;
use speaker::Speaker;

pub struct Core {
    ui: App,
    /// Kullanıcının beklediği istekler
    api: Pool,
    /// Dakikalarca sürebilen, kimsenin beklemediği işler
    slow: Pool,
    settings: Settings,
    player: Speaker,
    pages: Pages,
    playback: Playback,
    menu: Option<Menu>,
    menu_place: (f32, f32),
    mini: Option<Mini>,
    /// Yukarı doğru açılan küçük pencerenin ineceği yer
    mini_raised: Option<i32>,
    tray: Option<Tray>,
    media: Option<MediaCard>,
    clip: clip::ClipState,
    finder: finder::FinderState,
    account: account::AccountData,
    sleep: timer::Sleep,
    looped: timer::Loop,
    services: Services,
    keys: Keys,
    listening: listened::Listening,
    hotkeys: hotkeys::Hotkeys,
    ambient: ambient::Ambient,
    gallery: gallery::Gallery,
    import: import::Importing,
    updates: updates::Updates,
    together: Option<together::Together>,
    /// Şimdiye dek girilen oda sayısı
    rooms: u64,
    /// Linux'ta panodaki yazı, onu koyan program elinde tuttukça durur.
    clipboard: Option<arboard::Clipboard>,
    /// Geri alınabilen son iş ve kesinleşeceği an
    undoing: Option<lists::Undo>,
    settling: Timer,
    toast: Timer,
    ticker: Timer,
    saver: Timer,
    launched: Instant,
}

/// Açık sağ tık menüsünün neye ait olduğu.
enum Menu {
    Item((i32, i32), Box<youtube::content::Item>),
    Sort(i32),
    Queued(u64),
    Account,
    Sleep,
}

thread_local! {
    static CORE: RefCell<Option<Core>> = const { RefCell::new(None) };
    static COVERS: RefCell<Option<Covers>> = const { RefCell::new(None) };
}

/// Çekirdeğe erişir. İç içe çağrı olmaz: arayüz geri çağrıları ve iş sonuçları sırayla gelir.
fn core(work: impl FnOnce(&mut Core)) {
    CORE.with(|core| match core.try_borrow_mut() {
        Ok(mut core) => {
            if let Some(core) = core.as_mut() {
                work(core);
                core.mirror();
            }
        }
        Err(_) => log::error!("çekirdek meşgulken çağrıldı"),
    });
}

/// İkinci kez açılmak istenince; başka bir iş parçacığından gelir.
pub fn reopen() {
    let _ = slint::invoke_from_event_loop(|| core(Core::show_main));
}

pub fn run() -> Result<(), slint::PlatformError> {
    let launched = Instant::now();
    let mut settings = store::load_settings();
    // Deneme hiçbir zaman duyulmaz.
    settings.muted |= trial::on();
    let (language, country) = lang::choose(&settings.language);
    lang::load(language);
    youtube::configure(language.at_google(), &country, settings.visitor.clone());

    if !trial::on() {
        system::prepare(include_bytes!("../../assets/128x128.png"));
    }
    window::prepare(settings.appearance, settings.graphics)?;
    #[cfg(target_os = "macos")]
    system::answer_dock(reopen, settle);
    if cfg!(target_os = "linux") {
        // Masaüstü, pencereyi bu adla kurulu simge ve adla eşleştirir.
        slint::set_xdg_app_id("com.unalsoftware.TuneBolt")?;
    }
    let ui = App::new()?;
    let pool = Pool::quiet("kapak", 4);
    COVERS.with(|covers| *covers.borrow_mut() = Some(Covers::new(pool.clone())));
    connect_basics(&ui);
    prefs::show(&ui, &settings);

    let player = Player::start(|event| {
        let _ = slint::invoke_from_event_loop(move || core(|core| core.on_audio(event)));
    });
    let api = Pool::new("istek", 3);
    // Deneme kimsenin hesabına dinleme yazmaz.
    let keys = if trial::on() { Keys::default() } else { store::load_keys() };
    let blocks = Rc::new(VecModel::default());
    ui.global::<PageState>().set_blocks(ModelRc::from(Rc::clone(&blocks)));
    let mut state = Core {
        pages: Pages::new(blocks),
        playback: Playback::new(&ui),
        ui: ui.clone_strong(),
        api,
        slow: Pool::new("uzun iş", 1),
        player: Speaker::new(player),
        menu: None,
        menu_place: (0.0, 0.0),
        mini: None,
        mini_raised: None,
        tray: None,
        media: None,
        clip: clip::ClipState::default(),
        finder: finder::FinderState::default(),
        account: account::AccountData::default(),
        sleep: timer::Sleep::default(),
        looped: timer::Loop::default(),
        services: Services::start(keys.clone(), settings.discord && !trial::on()),
        keys,
        listening: listened::Listening::default(),
        hotkeys: hotkeys::Hotkeys::default(),
        ambient: ambient::Ambient::default(),
        gallery: gallery::Gallery::load(),
        import: import::Importing::default(),
        updates: updates::Updates::default(),
        together: None,
        rooms: 0,
        clipboard: None,
        undoing: None,
        settling: Timer::default(),
        toast: Timer::default(),
        ticker: Timer::default(),
        saver: Timer::default(),
        launched,
        settings,
    };
    state.dress();
    state.player.send(audio::Command::Device(state.settings.device.clone()));
    state.apply_sound();
    state.restore();
    state.open_section(0);
    state.show_account();
    state.show_links();
    state.saver.start(TimerMode::Repeated, Duration::from_secs(20), || core(|core| core.save_session()));
    CORE.with(|core| *core.borrow_mut() = Some(state));
    pages::connect(&ui);
    playback::connect(&ui.global(), &ui.global());
    mini::connect(&ui);
    clip::connect(&ui);
    words::connect(&ui.global());
    timer::connect(&ui.global());
    listened::connect(&ui.global());
    finder::connect(&ui);
    account::connect(&ui);
    import::connect(&ui);
    together::connect(&ui);
    gallery::connect(&ui);
    lists::connect(&ui);
    prefs::connect(&ui);
    updates::connect(&ui);

    pool.run(covers::clean_disk);
    // Windows açılınca başlatıldıysa yalnızca tepside belirir.
    let quiet = std::env::args().any(|argument| argument == "--tray");
    if !quiet || trial::on() {
        ui.show()?;
    }
    log::info!("pencere {} ms'de hazır", launched.elapsed().as_millis());
    if trial::on() {
        trial::schedule();
    } else {
        youtube::account::look_after(|| {
            let _ = slint::invoke_from_event_loop(|| core(Core::account_returned));
        });
        // İlk görüntüyü geciktirmesin diye pencereden sonra.
        Timer::single_shot(Duration::from_millis(1), || {
            core(|core| {
                // Pencerenin gerçek boyu ancak şimdi bellidir.
                core.paint_ambient();
                core.open_tray();
                core.open_media_card();
                hotkeys::listen();
                if core.settings.hotkeys {
                    core.apply_hotkeys();
                }
                core.begin_updates();
            });
        });
    }
    slint::run_event_loop_until_quit()?;
    settle();
    ui.hide()?;
    core(Core::finish_update);
    Ok(())
}

/// Kapanmadan önce yarım kalan ne varsa bitirilir.
fn settle() {
    core(Core::save_session);
    core(Core::settle_now);
    core(|core| {
        // Konuklar odanın kapandığını öğrensin.
        if core.together.take().is_some() {
            std::thread::sleep(Duration::from_millis(300));
        }
    });
}

/// Her pencerenin kendi genel nesneleri vardır; ortak olanlar burada bağlanır.
fn connect_basics<W>(ui: &W)
where
    W: ComponentHandle + 'static,
    for<'a> Lang<'a>: slint::Global<'a, W>,
    for<'a> Shell<'a>: slint::Global<'a, W>,
    for<'a> crate::Covers<'a>: slint::Global<'a, W>,
{
    let words = ui.global::<Lang>();
    words.on_keys(|text| lang::keys(&text).into());
    words.on_lookup(|key| lang::t(&key).into());
    words.on_lookup_with(|key, value| lang::with(&key, &value).into());
    ui.global::<Shell>().on_clock(|seconds| clock(seconds).into());
    let weak = ui.as_weak();
    ui.global::<crate::Covers>().on_fetch(move |url, size, shape| {
        let scale = weak.upgrade().map_or(1.0, |ui| ui.window().scale_factor());
        let outline = match shape {
            Shape::Circle => Outline::Circle,
            Shape::Wide => Outline::Wide,
            Shape::Rounded => Outline::Rounded,
            Shape::Square => Outline::Square,
        };
        if url.is_empty() || size <= 0.0 {
            return Image::default();
        }
        let key = Key::new(url, covers::step(size * scale), outline);
        COVERS.with(|covers| {
            covers.borrow_mut().as_mut().map(|covers| covers.get(key, cover_arrived)).unwrap_or_default()
        })
    });
}

fn cover_arrived(key: Key, pixels: Option<Pixels>) {
    let Some(pixels) = pixels else { return };
    COVERS.with(|covers| {
        if let Some(covers) = covers.borrow_mut().as_mut() {
            covers.put(key, pixels);
        }
    });
    core(|core| core.covers_changed());
}

pub fn clock(seconds: f32) -> String {
    let total = seconds.max(0.0) as u32;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// Ağ hatasının kullanıcıya söylenecek hali.
fn explain(error: &NetError) -> String {
    match error {
        NetError::Offline => lang::t("No internet connection. You can continue once you're back online."),
        NetError::Status(_) | NetError::Unexpected => lang::t("YouTube Music sent an unexpected response"),
    }
}

impl Core {
    fn now(&self) -> crate::Now<'_> {
        self.ui.global()
    }

    fn covers_changed(&self) {
        let covers = self.ui.global::<crate::Covers>();
        covers.set_revision((covers.get_revision() + 1) & 0xff_ffff);
    }

    fn toast(&mut self, text: impl Into<SharedString>) {
        self.toast_with(text, String::new(), Duration::from_millis(3200));
    }

    /// `action` boş değilse iletinin yanında o adla bir düğme durur.
    fn toast_with(&mut self, text: impl Into<SharedString>, action: String, time: Duration) {
        let shell = self.ui.global::<Shell>();
        shell.set_toast(text.into());
        shell.set_toast_action(action.into());
        shell.set_toast_visible(true);
        self.toast.start(TimerMode::SingleShot, time, || {
            core(|core| core.ui.global::<Shell>().set_toast_visible(false));
        });
    }

    fn hide_undo(&self) {
        let shell = self.ui.global::<Shell>();
        if !shell.get_toast_action().is_empty() {
            shell.set_toast_visible(false);
        }
    }

    fn show_menu(&mut self, menu: Menu, entries: Vec<MenuEntry>, x: f32, y: f32) {
        self.menu = Some(menu);
        let shell = self.ui.global::<Shell>();
        shell.set_menu(ModelRc::new(VecModel::from(entries)));
        shell.set_menu_x(x);
        shell.set_menu_y(y);
        shell.set_menu_open(true);
    }

    fn open_media_card(&mut self) {
        self.media = MediaCard::new(self.ui.window(), |action| {
            let _ = slint::invoke_from_event_loop(move || core(|core| core.media_action(action)));
        });
        self.update_media();
    }

    fn media_action(&mut self, action: MediaAction) {
        match action {
            MediaAction::Toggle => self.toggle(),
            MediaAction::Play if !self.now().get_playing() => self.toggle(),
            MediaAction::Pause if self.now().get_playing() => self.toggle(),
            MediaAction::Play | MediaAction::Pause => {}
            MediaAction::Next => self.skip(),
            MediaAction::Previous => self.previous(),
            MediaAction::Seek(seconds) => self.seek(seconds),
        }
    }

    fn copy(&mut self, text: String, message: String) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().inspect_err(|error| log::warn!("pano yok: {error}")).ok();
        }
        match self.clipboard.as_mut().map(|clipboard| clipboard.set_text(text)) {
            Some(Ok(())) => self.toast(message),
            Some(Err(error)) => log::warn!("panoya yazılamadı: {error}"),
            None => {}
        }
    }

    /// Bağlantıyı ya da dosyayı sistemin kendi programında açar.
    fn open_in_browser(&mut self, target: &str) {
        let opener = if cfg!(windows) {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        if let Err(error) = std::process::Command::new(opener).arg(target).spawn() {
            log::warn!("açılamadı: {error}");
            self.toast(target);
        }
    }

    fn save_settings(&self) {
        store::save_settings(&self.settings);
    }

    /// Birlikte dinlerken hız odanındır.
    fn send_speed(&self) {
        if !self.visiting() {
            let settings = &self.settings;
            let bend = if settings.keep_pitch { 1.0 } else { settings.speed };
            let pitch = bend * 2f32.powf(settings.semitones as f32 / 12.0);
            self.player.send(audio::Command::Speed(settings.speed, pitch));
        }
    }

    fn apply_sound(&self) {
        let settings = &self.settings;
        self.player.send(audio::Command::Volume(if settings.muted { 0.0 } else { settings.volume }));
        self.send_speed();
        self.player.send(audio::Command::Normalize(settings.normalize));
        self.player.send(audio::Command::Equalizer(settings.equalizer.clone()));
    }
}
