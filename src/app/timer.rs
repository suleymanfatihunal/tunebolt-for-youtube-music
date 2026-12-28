//! Uyku zamanlayıcısı ve şarkının bir bölümünü döngüye alma.

use std::time::{Duration, Instant};

use slint::{ComponentHandle, Timer, TimerMode};

use super::{Core, Menu, core};
use crate::audio::Command;
use crate::{Icons, MenuEntry, Now, lang};

/// Müzik durmadan önce bu kadar sürede kısılır.
const FADE: Duration = Duration::from_secs(12);
pub const MINUTES: [i32; 5] = [15, 30, 45, 60, 90];
const AFTER_SONG: i32 = 1;
const OFF: i32 = 2;

#[derive(Default)]
pub struct Sleep {
    until: Option<Instant>,
    pub after_song: bool,
    clock: Timer,
}

/// Döngünün işaretlenen uçları (saniye).
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Loop {
    #[default]
    Off,
    From(f64),
    Between(f64, f64),
}

/// Bundan kısa bölüm döngüye alınmaz.
const SHORTEST: f64 = 1.0;

pub fn connect(now: &Now) {
    now.on_sleep_menu(|x, y| core(|core| core.sleep_menu(x, y)));
}

impl Core {
    pub fn sleep_menu(&mut self, x: f32, y: f32) {
        let icon = self.ui.global::<Icons>().get_sleep();
        let mut entries: Vec<MenuEntry> = MINUTES
            .iter()
            .map(|minutes| MenuEntry {
                id: *minutes,
                icon: icon.clone(),
                label: lang::with("{0} minutes", &minutes.to_string()).into(),
            })
            .collect();
        entries.push(MenuEntry { id: AFTER_SONG, icon, label: lang::t("When this song ends").into() });
        if self.sleep.until.is_some() || self.sleep.after_song {
            let icon = self.ui.global::<Icons>().get_close();
            entries.push(MenuEntry { id: OFF, icon, label: lang::t("Turn off the timer").into() });
        }
        self.show_menu(Menu::Sleep, entries, x, y);
    }

    pub fn sleep_chosen(&mut self, id: i32) {
        self.sleep.until = None;
        self.sleep.after_song = false;
        match id {
            OFF => self.toast(lang::t("Sleep timer is off")),
            AFTER_SONG => {
                self.sleep.after_song = true;
                self.toast(lang::t("Music will stop when this song ends"));
            }
            minutes => {
                self.sleep.until = Some(Instant::now() + Duration::from_secs(minutes as u64 * 60));
                self.toast(lang::with("Music will stop in {0} minutes", &minutes.to_string()));
            }
        }
        self.apply_sound();
        self.prepare_next();
        self.show_sleep();
    }

    fn show_sleep(&mut self) {
        let Some(until) = self.sleep.until else {
            self.sleep.clock.stop();
            let text = if self.sleep.after_song { lang::t("Song end") } else { String::new() };
            return self.now().set_sleep(text.into());
        };
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.sleep.until = None;
            self.pause();
            self.apply_sound();
            return self.show_sleep();
        }
        let minutes = left.as_secs().div_ceil(60);
        self.now().set_sleep(lang::with("{0} min", &minutes.to_string()).into());
        if left < FADE && !self.settings.muted {
            let share = left.as_secs_f32() / FADE.as_secs_f32();
            self.player.send(Command::Volume(self.settings.volume * share));
        }
        // Geri sayım seyrek, son saniyelerdeki kısılma sık adımlarla.
        let pace = if left < FADE { Duration::from_millis(200) } else { Duration::from_secs(5).min(left - FADE) };
        let pace = pace.max(Duration::from_millis(50));
        self.sleep.clock.start(TimerMode::SingleShot, pace, || core(Core::show_sleep));
    }

    /// Şarkı bitti: zamanlayıcı bunu bekliyorsa sıradaki şarkı hazır durur ama çalmaz.
    pub fn sleeps_now(&mut self) -> bool {
        let sleeps = std::mem::take(&mut self.sleep.after_song);
        if sleeps {
            self.show_sleep();
        }
        sleeps
    }

    /// Üç adım: başlangıç, bitiş, kapat.
    pub fn mark_loop(&mut self) {
        if self.playback.token_now().is_none() {
            return;
        }
        let here = self.position();
        self.looped = match self.looped {
            Loop::Off => {
                self.toast(lang::t("Loop starts here. Mark its end the same way."));
                Loop::From(here)
            }
            Loop::From(start) if (here - start).abs() < SHORTEST => {
                return self.toast(lang::t("The part is too short"));
            }
            Loop::From(start) => {
                self.toast(lang::t("This part repeats"));
                Loop::Between(start.min(here), start.max(here))
            }
            Loop::Between(..) => {
                self.toast(lang::t("Loop is off"));
                Loop::Off
            }
        };
        self.show_loop();
        let part = if let Loop::Between(start, end) = self.looped { Some((start, end)) } else { None };
        self.player.send(Command::Loop(part));
    }

    pub fn clear_loop(&mut self) {
        self.looped = Loop::Off;
        self.show_loop();
    }

    pub fn loop_label(&self) -> &'static str {
        match self.looped {
            Loop::Off => "Loop from here",
            Loop::From(_) => "Loop until here",
            Loop::Between(..) => "Stop the loop",
        }
    }

    fn show_loop(&self) {
        let (start, end) = match self.looped {
            Loop::Off => (-1.0, -1.0),
            Loop::From(start) => (start, start),
            Loop::Between(start, end) => (start, end),
        };
        self.now().set_loop_start(start as f32);
        self.now().set_loop_end(end as f32);
    }
}
