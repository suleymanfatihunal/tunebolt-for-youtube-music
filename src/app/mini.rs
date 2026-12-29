//! Küçük pencere, tepsi simgesi ve aralarındaki geçiş. Aynı anda yalnızca bir pencere görünür.

use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::dpi::PhysicalPosition;
use slint::{ComponentHandle, Timer};
use std::time::Duration;

use super::{Core, core, playback};
use crate::{App, Lang, Mini, MiniPanel, Motion, Now, Prefs, Shell, Theme, Tray, lang};

/// Görev çubuğuna ve ekranın kenarına değmesin.
const MARGIN: i32 = 24;
const TASKBAR: i32 = 48;

pub fn connect(ui: &App) {
    // Müzik dururken de arka plan yeni boya göre boyansın.
    ui.global::<Shell>().on_resized(|| core(Core::paint_ambient));
    ui.global::<Shell>().on_open_mini(|| {
        core(|core| {
            if let Err(error) = core.open_mini() {
                log::error!("küçük pencere açılamadı: {error}");
            }
        });
    });
    ui.window().on_close_requested(|| {
        core(Core::leave);
        // Gizlemeye `leave` karar verdi.
        slint::CloseRequestResponse::KeepWindowShown
    });
}

impl Core {
    fn open_mini(&mut self) -> Result<(), slint::PlatformError> {
        if self.mini.is_none() {
            let mini = Mini::new()?;
            super::connect_basics(&mini);
            playback::connect(&mini.global::<Now>(), &mini.global::<Shell>());
            mini.set_pinned(self.settings.mini_on_top);
            mini.on_restore(|| core(Core::show_main));
            mini.on_leave(|| core(Core::leave));
            mini.on_pin_changed(|| {
                core(|core| {
                    if let Some(mini) = &core.mini {
                        core.settings.mini_on_top = mini.get_pinned();
                        core.save_settings();
                    }
                });
            });
            mini.on_panel_changed(|| {
                core(Core::fill_tab);
                // Yeni yükseklik bir sonraki turda uygulanır.
                Timer::single_shot(Duration::from_millis(1), || core(|core| core.place_mini()));
            });
            mini.window().on_close_requested(|| {
                core(Core::leave);
                slint::CloseRequestResponse::KeepWindowShown
            });
            self.mini = Some(mini);
        }
        self.mirror_always();
        self.place_mini();
        let Some(mini) = &self.mini else { return Ok(()) };
        // Önce yenisi çizilip gösterilir, sonra eskisi kalkar; arada boş ekran ya da ikinci geçiş olmaz.
        mini.show()?;
        self.place_mini();
        self.paint_ambient();
        self.ui.hide()?;
        self.fill_tab();
        Ok(())
    }

    pub fn mini_open(&self) -> bool {
        self.mini.as_ref().is_some_and(|mini| mini.window().is_visible())
    }

    pub fn mini_panel(&self) -> MiniPanel {
        self.mini.as_ref().filter(|_| self.mini_open()).map_or(MiniPanel::None, Mini::get_panel)
    }

    pub fn show_main(&mut self) {
        self.remember_mini();
        if let Err(error) = self.ui.show() {
            log::error!("pencere açılamadı: {error}");
            return;
        }
        self.ui.window().set_minimized(false);
        self.ui.window().with_winit_window(|window| window.focus_window());
        if let Some(mini) = &self.mini {
            let _ = mini.hide();
        }
        self.show_playing();
    }

    /// Pencere kapatıldı: müzik tepside sürer ya da uygulama biter.
    pub fn leave(&mut self) {
        if !self.settings.tray || self.tray.is_none() {
            let _ = slint::quit_event_loop();
            return;
        }
        self.remember_mini();
        self.save_session();
        let _ = self.ui.hide();
        if let Some(mini) = &self.mini {
            let _ = mini.hide();
        }
    }

    fn remember_mini(&mut self) {
        if let Some(mini) = self.mini.as_ref().filter(|_| self.mini_open()) {
            let place = mini.window().position();
            let raised = self.mini_raised.take().unwrap_or(place.y);
            self.settings.mini_place = Some((place.x, raised));
        }
    }

    /// Son bırakıldığı yer; yoksa ya da ekran değiştiyse sağ alt köşe.
    fn place_mini(&mut self) {
        let Some(mini) = &self.mini else { return };
        let visible = self.mini_open();
        let screen = [mini.window(), self.ui.window()].into_iter().find_map(|window| {
            let monitor = window.with_winit_window(|window| window.current_monitor()).flatten()?;
            let (at, size) = (monitor.position(), monitor.size());
            Some((at.x, at.y, at.x + size.width as i32, at.y + size.height as i32, monitor.scale_factor()))
        });
        let Some((left, top, right, bottom, scale)) = screen else { return };
        let scaled = |value: i32| (f64::from(value) * scale) as i32;
        let height = (f64::from(mini.get_tall()) * scale) as i32;
        let (width, lowest) = (scaled(392), bottom - scaled(TASKBAR));
        let inside = |(x, y): &(i32, i32)| *x > left - width / 2 && *x < right - width / 2 && *y >= top && *y < lowest;
        let current = mini.window().position();
        let wanted = if visible { Some((current.x, current.y)) } else { self.settings.mini_place };
        let (x, y) =
            wanted.filter(inside).unwrap_or((right - width - scaled(MARGIN), lowest - scaled(142) - scaled(MARGIN)));
        let deepest = (lowest - height - scaled(8)).max(top);
        let (target, raised) = settle(y, self.mini_raised, mini.get_panel() == MiniPanel::None, deepest);
        self.mini_raised = raised;
        if (x, target) != (current.x, current.y) {
            mini.window().set_position(slint::PhysicalPosition::new(x, target));
        }
    }

    /// Küçük pencerenin kendi durumu yoktur; ana pencereninkini gösterir.
    pub fn mirror(&self) {
        if self.mini_open() {
            self.mirror_always();
        }
    }

    fn mirror_always(&self) {
        let Some(mini) = &self.mini else { return };
        let (from, to) = (self.ui.global::<Now>(), mini.global::<Now>());
        to.set_available(from.get_available());
        to.set_title(from.get_title());
        to.set_artist(from.get_artist());
        to.set_cover(from.get_cover());
        to.set_playing(from.get_playing());
        to.set_buffering(from.get_buffering());
        to.set_position(from.get_position());
        to.set_duration(from.get_duration());
        to.set_volume(from.get_volume());
        to.set_muted(from.get_muted());
        to.set_queue(from.get_queue());
        to.set_queue_index(from.get_queue_index());
        to.set_rating(from.get_rating());
        to.set_video(from.get_video());
        to.set_frame(from.get_frame());
        to.set_lines(from.get_lines());
        to.set_meaning(from.get_meaning());
        to.set_reading(from.get_reading());
        to.set_lyrics_shift(from.get_lyrics_shift());
        to.set_line(from.get_line());
        to.set_word(from.get_word());
        to.set_sung(from.get_sung());
        to.set_lyrics_state(from.get_lyrics_state());
        to.set_plain_lyrics(from.get_plain_lyrics());
        to.set_lyrics_source(from.get_lyrics_source());
        let signed_in = self.ui.global::<crate::Account>().get_signed_in();
        mini.global::<crate::Account>().set_signed_in(signed_in);
        let theme = self.ui.global::<Theme>();
        mini.global::<Theme>().set_look(theme.get_look());
        mini.global::<Theme>().set_cover_accent(theme.get_cover_accent());
        mini.global::<Theme>().set_mode(self.settings.appearance as i32);
        mini.global::<Motion>().set_enabled(self.settings.motion);
        mini.global::<Prefs>().set_ambient(self.settings.ambient);
        mini.global::<Lang>().set_revision(self.ui.global::<Lang>().get_revision());
        mini.global::<crate::Covers>().set_revision(self.ui.global::<crate::Covers>().get_revision());
    }

    pub fn open_tray(&mut self) {
        let tray = match Tray::new() {
            Ok(tray) => tray,
            Err(error) => return log::warn!("tepsi simgesi yok: {error}"),
        };
        if cfg!(target_os = "macos") {
            tray.set_name("".into());
        }
        tray.on_open(|| core(Core::show_main));
        tray.on_toggle(|| core(Core::toggle));
        tray.on_next(|| core(Core::skip));
        tray.on_previous(|| core(Core::previous));
        tray.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
        self.tray = Some(tray);
        self.update_tray();
    }

    pub fn update_tray(&self) {
        let Some(tray) = &self.tray else { return };
        let now = self.ui.global::<Now>();
        tray.set_show_label(lang::t("Show window").into());
        tray.set_toggle_label(lang::t(if now.get_playing() { "Pause" } else { "Play" }).into());
        tray.set_next_label(lang::t("Next").into());
        tray.set_previous_label(lang::t("Previous").into());
        tray.set_quit_label(lang::t("Quit").into());
        tray.set_available(now.get_available());
        tray.set_hint(if now.get_available() {
            slint::format!("{} • {}", now.get_title(), now.get_artist())
        } else {
            "TuneBolt".into()
        });
    }
}

/// Denemede ekran dışında kalan pencerenin yeri değiştirilmez.
pub const OFFSCREEN: PhysicalPosition<i32> = PhysicalPosition::new(-9000, -9000);

/// Pencerenin üst kenarı ve yukarı kaydıysa döneceği yer. Ekranın altına sığmıyorsa yukarı doğru açılır,
/// panel kapanınca sığdığı kadar eski yerine iner. `deepest` sığdığı en alt yerdir.
fn settle(y: i32, raised: Option<i32>, closed: bool, deepest: i32) -> (i32, Option<i32>) {
    let home = raised.filter(|_| closed).unwrap_or(y);
    if home > deepest { (deepest, raised.or(Some(home))) } else { (home, raised.filter(|_| !closed)) }
}

#[cfg(test)]
mod tests {
    use super::settle;

    #[test]
    fn a_tall_window_stays_on_the_screen() {
        // Panel açılıp kapanır.
        assert_eq!(settle(796, None, false, 454), (454, Some(796)));
        assert_eq!(settle(454, Some(796), false, 454), (454, Some(796)));
        assert_eq!(settle(454, Some(796), true, 812), (796, None));
        // Kliple açılır; ikinci kez yerleştirmek onu aşağı itmez.
        assert_eq!(settle(796, None, true, 596), (596, Some(796)));
        assert_eq!(settle(596, Some(796), true, 596), (596, Some(796)));
        assert_eq!(settle(300, None, true, 596), (300, None));
    }
}
