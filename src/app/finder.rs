//! Ctrl+K penceresi: komutlar anında, şarkılar yazmaya ara verince gelir.

use std::time::Duration;

use any_ascii::any_ascii_char;
use slint::{ComponentHandle, Image, ModelRc, Timer, TimerMode, VecModel};

use super::{Core, core, pages, prefs, timer};
use crate::youtube::account;
use crate::youtube::content::{ItemKind, PageLink, PlayTarget, QueueTrack, TextRun};
use crate::{App, Finder, FinderRow, Icons, Prefs, Shell, Tab, Theme, lang, spotify, youtube};

#[derive(Default)]
pub struct FinderState {
    actions: Vec<Action>,
    found: Vec<Found>,
    asking: Timer,
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    Section(i32),
    Back,
    Refresh,
    Toggle,
    Next,
    Previous,
    Shuffle,
    Repeat,
    Mute,
    Mini,
    Video,
    ShowTab(i32),
    Settings(i32),
    Theme(i32),
    Design(String),
    Preset(&'static str),
    SingMode,
    Speed(u32),
    Sleep(i32),
    Loop,
    Import(String),
    Together,
    Quit,
    SearchFor(String),
    Open(usize),
}

#[derive(Debug, Clone)]
struct Found {
    track: Option<QueueTrack>,
    link: Option<PageLink>,
    title: String,
    detail: String,
    cover: String,
}

pub fn connect(ui: &App) {
    let finder = ui.global::<Finder>();
    finder.on_typed(|text| core(|core| core.find(&text)));
    finder.on_run(|index| core(|core| core.run_found(index as usize)));
}

/// Paletten aranabilen ayarlar: bulunduğu bölüm ve adı
const SETTINGS: [(i32, &str); 24] = [
    (6, "Sign in with Google"),
    (6, "Add what I play to my YouTube history"),
    (0, "Theme"),
    (0, "Accent color"),
    (0, "Colors"),
    (0, "Background from the cover"),
    (0, "Animations"),
    (1, "Keep playing similar songs"),
    (1, "Playback speed"),
    (1, "Keep the pitch"),
    (1, "Pitch"),
    (2, "Even out loudness"),
    (2, "Sing mode"),
    (2, "Equalizer"),
    (2, "Output device"),
    (3, "Synced lyrics"),
    (3, "Text size"),
    (5, "Language"),
    (5, "Keep running when closed"),
    (5, "Open when the computer starts"),
    (5, "Draw with the graphics card"),
    (5, "Tell me the song when it changes"),
    (8, "Control the music from anywhere"),
    (4, "Licenses"),
];

/// Aksanlar, noktalı ve noktasız harfler, büyük küçük ayrımı aramayı bozmaz.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{300}'..='\u{36f}' => {}
            '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}' => out.push_str(any_ascii_char(c)),
            'ά' | 'Ά' => out.push('α'),
            'έ' | 'Έ' => out.push('ε'),
            'ή' | 'Ή' => out.push('η'),
            'ί' | 'ϊ' | 'ΐ' | 'Ί' => out.push('ι'),
            'ό' | 'Ό' => out.push('ο'),
            'ύ' | 'ϋ' | 'ΰ' | 'Ύ' => out.push('υ'),
            'ώ' | 'Ώ' => out.push('ω'),
            'ς' => out.push('σ'),
            'ё' | 'Ё' => out.push('е'),
            other => out.push(other),
        }
    }
    out.to_lowercase()
}

/// Çince, Japonca ve Korece yazıda sözcükler boşlukla ayrılmayabilir.
fn unspaced(word: &str) -> bool {
    word.chars().any(|c| c >= '\u{2e80}')
}

/// Yazılan her sözcük, komutun bir sözcüğünün başında geçmelidir.
fn matches(query: &str, label: &str) -> bool {
    let label = plain(label);
    let found = |word: &str| match unspaced(word) {
        true => label.contains(word),
        false => label.split_whitespace().any(|part| part.trim_start_matches(['“', '(', '«']).starts_with(word)),
    };
    plain(query).split_whitespace().all(found)
}

impl Core {
    fn commands(&self) -> Vec<(Action, Image, String, String, &'static str)> {
        let icons = self.ui.global::<Icons>();
        let settings = lang::t("Settings");
        let only = self.ui.global::<Finder>().get_settings_only();
        let mut commands = Vec::new();
        let mut add = |action, icon: Image, label: String, detail: String, keys| {
            commands.push((action, icon, label, detail, keys));
        };
        let none = String::new;
        let playing = self.playback.queue.current().is_some();
        if playing {
            let resumed = self.now().get_playing();
            add(Action::Toggle, icons.get_play(), lang::t(if resumed { "Pause" } else { "Play" }), none(), "Space");
            add(Action::Next, icons.get_next(), lang::t("Next song"), none(), "Ctrl →");
            add(Action::Previous, icons.get_previous(), lang::t("Previous song"), none(), "Ctrl ←");
        }
        add(Action::Section(0), icons.get_home(), lang::t("Home"), none(), "");
        add(Action::Section(1), icons.get_explore(), lang::t("Explore"), none(), "");
        add(Action::Section(2), icons.get_library(), lang::t("Library"), none(), "");
        if account::signed_in() {
            add(Action::Section(4), icons.get_history(), lang::t("History"), none(), "");
        }
        if playing {
            add(Action::ShowTab(1), icons.get_lyrics(), lang::t("Lyrics"), none(), "");
            add(Action::ShowTab(0), icons.get_queue(), lang::t("Up next"), none(), "");
            add(Action::Mini, icons.get_mini(), lang::t("Miniplayer"), none(), "");
            add(Action::Video, icons.get_movie(), lang::t("Video"), none(), "");
            add(Action::Shuffle, icons.get_shuffle(), lang::t("Shuffle"), none(), "S");
            add(Action::Repeat, icons.get_repeat(), lang::t("Change repeat"), none(), "R");
            add(Action::Loop, icons.get_repeat(), lang::t(self.loop_label()), none(), "B");
            for minutes in timer::MINUTES {
                let time = lang::with("{0} minutes", &minutes.to_string());
                add(
                    Action::Sleep(minutes),
                    icons.get_sleep(),
                    format!("{}: {time}", lang::t("Sleep timer")),
                    none(),
                    "",
                );
            }
        }
        add(Action::Mute, icons.get_volume_off(), lang::t("Mute or unmute"), none(), "M");
        add(Action::SingMode, icons.get_mic(), lang::t("Sing mode"), lang::t("Sound"), "");
        add(Action::Import(String::new()), icons.get_link(), lang::t("Import a Spotify playlist"), none(), "");
        add(Action::Together, icons.get_group(), lang::t("Listen together"), none(), "");
        add(Action::Refresh, icons.get_refresh(), lang::t("Refresh"), none(), "");
        add(Action::Back, icons.get_back(), lang::t("Back"), none(), "");
        for (index, name, icon) in [
            (6, "Account", icons.get_account()),
            (0, "Appearance", icons.get_palette()),
            (1, "Playback", icons.get_play()),
            (2, "Sound", icons.get_equalizer()),
            (3, "Lyrics", icons.get_lyrics()),
            (7, "Connections", icons.get_link()),
            (8, "Shortcuts", icons.get_keyboard()),
            (5, "App", icons.get_mini()),
            (4, "About", icons.get_info()),
        ] {
            let section = lang::t(name);
            let label = if only { section.clone() } else { format!("{settings}: {section}") };
            add(Action::Settings(index), icon.clone(), label, none(), "");
            let missing = if account::signed_in() { SETTINGS[0].1 } else { SETTINGS[1].1 };
            for (_, setting) in SETTINGS.iter().filter(|(own, name)| *own == index && *name != missing) {
                add(Action::Settings(index), icon.clone(), lang::t(setting), format!("{settings} › {section}"), "");
            }
        }
        for design in self.gallery.all() {
            let label = format!("{}: {}", lang::t("Theme"), lang::t(&design.name));
            add(Action::Design(design.id.clone()), icons.get_palette(), label, none(), "");
        }
        if !self.ui.global::<Theme>().get_look().custom {
            for (index, name) in ["Dark", "Light", "Same as system"].into_iter().enumerate() {
                let label = format!("{}: {}", lang::t("Colors"), lang::t(name));
                add(Action::Theme(index as i32), icons.get_palette(), label, none(), "");
            }
        }
        for (name, _) in prefs::PRESETS {
            let label = format!("{}: {}", lang::t("Equalizer"), lang::t(name));
            add(Action::Preset(name), icons.get_equalizer(), label, none(), "");
        }
        for percent in [50, 75, 100, 125, 150, 200] {
            let label = format!("{}: {}×", lang::t("Playback speed"), percent as f32 / 100.0);
            add(Action::Speed(percent), icons.get_play(), label, none(), "");
        }
        add(Action::Quit, icons.get_close(), lang::t("Quit"), none(), "");
        commands
    }

    fn find(&mut self, text: &str) {
        let text = text.trim().to_owned();
        self.finder.found.clear();
        self.show_found(&text);
        self.finder.asking.stop();
        if text.chars().count() < 2 || self.ui.global::<Finder>().get_settings_only() {
            return;
        }
        self.finder.asking.start(TimerMode::SingleShot, Duration::from_millis(220), move || {
            let text = text.clone();
            let (query, text) = (text.clone(), text.clone());
            core(|this| {
                this.api.ask(move || search(&query), move |found| core(|this| this.songs_found(&text, found)));
            });
        });
    }

    fn songs_found(&mut self, text: &str, found: Vec<Found>) {
        if self.finder.actions.last() == Some(&Action::SearchFor(text.to_owned())) {
            self.finder.found = found;
            self.show_found(text);
        }
    }

    fn show_found(&mut self, text: &str) {
        let only = self.ui.global::<Finder>().get_settings_only();
        let limit = match text.is_empty() {
            _ if only => usize::MAX,
            true => 8,
            false => 5,
        };
        let (mut actions, mut rows) = (Vec::new(), Vec::new());
        for (action, icon, label, detail, keys) in self.commands() {
            if only && !matches!(action, Action::Settings(_)) {
                continue;
            }
            if rows.len() < limit && matches(text, &format!("{label} {detail}")) {
                actions.push(action);
                rows.push(FinderRow {
                    icon,
                    title: label.into(),
                    detail: detail.into(),
                    keys: lang::keys(&lang::t(keys)).into(),
                    ..Default::default()
                });
            }
        }
        if spotify::link(text).is_some() {
            actions.push(Action::Import(text.to_owned()));
            rows.push(FinderRow {
                icon: self.ui.global::<Icons>().get_link(),
                title: lang::t("Import a Spotify playlist").into(),
                detail: text.into(),
                ..Default::default()
            });
        }
        for (index, found) in self.finder.found.iter().enumerate() {
            actions.push(Action::Open(index));
            rows.push(FinderRow {
                icon: self.ui.global::<Icons>().get_note(),
                title: found.title.as_str().into(),
                detail: found.detail.as_str().into(),
                cover: found.cover.as_str().into(),
                ..Default::default()
            });
        }
        if !text.is_empty() && !only {
            actions.push(Action::SearchFor(text.to_owned()));
            rows.push(FinderRow {
                icon: self.ui.global::<Icons>().get_search(),
                title: lang::with("Search for “{0}”", text).into(),
                ..Default::default()
            });
        }
        self.finder.actions = actions;
        self.ui.global::<Finder>().set_rows(ModelRc::new(VecModel::from(rows)));
    }

    fn run_found(&mut self, index: usize) {
        let Some(action) = self.finder.actions.get(index).cloned() else { return };
        let shell = self.ui.global::<Shell>();
        match action {
            Action::Section(section) => self.open_section(section),
            Action::Back => self.travel(-1),
            Action::Refresh => self.reload(),
            Action::Toggle => self.toggle(),
            Action::Next => self.skip(),
            Action::Previous => self.previous(),
            Action::Shuffle => self.toggle_shuffle(),
            Action::Repeat => self.cycle_repeat(),
            Action::Mute => self.toggle_mute(),
            Action::Mini => shell_later(|shell| shell.invoke_open_mini()),
            Action::Video => {
                shell.set_player_open(true);
                let on = !self.video_on();
                self.choose_video(on);
            }
            Action::ShowTab(tab) => {
                shell.set_tab(if tab == 1 { Tab::Lyrics } else { Tab::Queue });
                shell.set_player_open(true);
                self.fill_tab();
            }
            Action::Settings(section) => {
                shell.set_player_open(false);
                shell.set_settings_open(true);
                let prefs = self.ui.global::<Prefs>();
                prefs.set_section(section);
                if section == 2 {
                    self.list_devices();
                }
            }
            Action::Theme(mode) => {
                self.ui.global::<Prefs>().set_appearance(mode);
                self.prefs_changed();
            }
            Action::Design(id) => self.choose_design(&id),
            Action::Preset(name) => self.choose_preset(name),
            Action::SingMode => {
                let prefs = self.ui.global::<Prefs>();
                prefs.set_vocals(if prefs.get_vocals() < 1.0 { 1.0 } else { 0.15 });
                self.prefs_changed();
            }
            Action::Speed(percent) => {
                self.ui.global::<Prefs>().set_speed(percent as f32 / 100.0);
                self.prefs_changed();
            }
            Action::Sleep(minutes) => self.sleep_chosen(minutes),
            Action::Loop => self.mark_loop(),
            Action::Import(link) => {
                // Palet kapanırken odağı geri alır; pencere ondan sonra açılmalı.
                Timer::single_shot(Duration::from_millis(30), move || core(|core| core.open_import(&link)));
            }
            Action::Together => {
                Timer::single_shot(Duration::from_millis(30), || core(Core::open_together));
            }
            Action::Quit => {
                let _ = slint::quit_event_loop();
            }
            Action::SearchFor(text) => self.search(&text),
            Action::Open(index) => {
                let Some(found) = self.finder.found.get(index).cloned() else { return };
                if let Some(track) = found.track {
                    let target = PlayTarget { video_id: Some(track.video_id.clone()), ..Default::default() };
                    self.play(target, Some(track));
                } else if let Some(link) = found.link {
                    self.browse(&link.browse_id, link.params);
                }
            }
        }
    }
}

/// Çekirdek serbest kaldıktan sonra çağrılması gereken geri çağrılar için.
fn shell_later(work: impl FnOnce(Shell) + 'static) {
    Timer::single_shot(Duration::ZERO, move || {
        let mut window = None;
        core(|core| window = Some(core.ui.clone_strong()));
        if let Some(ui) = window {
            work(ui.global());
        }
    });
}

fn detail(columns: &[Vec<TextRun>]) -> String {
    let column = |runs: &Vec<TextRun>| runs.iter().map(|run| run.text.as_str()).collect::<String>();
    columns.iter().map(column).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" • ")
}

fn search(text: &str) -> Vec<Found> {
    let page = youtube::search(text, None).unwrap_or_else(|error| {
        log::info!("arama: {error}");
        Default::default()
    });
    let items = page.shelves.into_iter().flat_map(|shelf| shelf.items);
    items
        .filter(|item| item.kind != ItemKind::Button)
        .take(6)
        .map(|item| Found {
            track: pages::track_of(&item, None),
            detail: detail(&item.columns),
            title: item.title,
            cover: item.thumbnail.unwrap_or_default(),
            link: item.link,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_without_turkish_letters_still_finds() {
        assert!(matches("gorunum", "Ayarlar: Görünüm"));
        assert!(matches("ayar ses", "Ayarlar: Ses"));
        assert!(matches("SIRA", "Sıradaki"));
        assert!(matches("", "Ana Sayfa"));
        assert!(!matches("sayfa x", "Ana Sayfa"));
        assert!(matches("ekolayzer", "Ekolayzer") && matches("prehrav", "Rychlost přehrávání"));
        assert!(matches("γλωσσα", "Γλώσσα") && matches("тема", "Тёмная тема"));
        assert!(matches("設定", "ライブラリの設定") && matches("테마", "내 테마"));
    }
}
