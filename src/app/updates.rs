//! Yeni sürümün aranması, indirilmesi ve kurulması.

use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};

use super::{Core, core};
use crate::update::{self, Release, UpdateError};
use crate::{App, Prefs, UpdateState, lang};

/// Açılışı yavaşlatmasın diye ilk arama biraz bekler.
const FIRST_LOOK: Duration = Duration::from_secs(8);
const LOOK_AGAIN: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Default)]
pub struct Updates {
    found: Option<Release>,
    clock: Timer,
    /// Kapanırken yeni sürüm açılsın; değer, müzik çalıyor muydu.
    restart: Option<bool>,
}

pub fn connect(ui: &App) {
    let prefs = ui.global::<Prefs>();
    prefs.on_check_updates(|| core(|core| core.look_for_update(true)));
    prefs.on_install_update(|| core(Core::install_update));
    prefs.on_show_release(|| core(|core| core.open_in_browser(update::PAGE)));
}

impl Core {
    pub fn begin_updates(&mut self) {
        if let Some(playing) = update::just_updated() {
            #[cfg(windows)]
            crate::system::note_version(update::CURRENT);
            self.toast(lang::with("TuneBolt was updated to version {0}", update::CURRENT));
            if playing {
                self.toggle();
            }
        }
        Timer::single_shot(FIRST_LOOK, || {
            core(|core| {
                core.slow.run(update::clean);
                core.look_for_update(false);
            });
        });
        self.updates.clock.start(TimerMode::Repeated, LOOK_AGAIN, || core(|core| core.look_for_update(false)));
    }

    fn update_state(&self, state: UpdateState) {
        self.ui.global::<Prefs>().set_update_state(state);
    }

    /// `asked`: kullanıcı düğmeye bastı; sonuç ne olursa olsun söylenir.
    fn look_for_update(&mut self, asked: bool) {
        let state = self.ui.global::<Prefs>().get_update_state();
        if (!asked && !self.settings.updates) || matches!(state, UpdateState::Checking | UpdateState::Loading) {
            return;
        }
        if asked {
            self.update_state(UpdateState::Checking);
        }
        self.api.ask(update::check, move |result| {
            core(|core| match result {
                Ok(Some(release)) => {
                    log::info!("yeni sürüm: {}", release.version);
                    core.ui.global::<Prefs>().set_update_version(release.version.as_str().into());
                    core.updates.found = Some(release);
                    core.update_state(UpdateState::Available);
                }
                Ok(None) if asked => core.update_state(UpdateState::Current),
                Ok(None) => {}
                Err(error) => {
                    log::warn!("güncelleme aranamadı: {error}");
                    if asked {
                        core.update_state(UpdateState::Failed);
                    }
                }
            });
        });
    }

    fn install_update(&mut self) {
        if self.ui.global::<Prefs>().get_update_state() != UpdateState::Available {
            return;
        }
        let Some(release) = self.updates.found.clone() else { return };
        let Some(file) = release.file else { return self.open_in_browser(update::PAGE) };
        self.ui.global::<Prefs>().set_update_part(0.0);
        self.update_state(UpdateState::Loading);
        let progress = |part| {
            let show = move || core(|core| core.ui.global::<Prefs>().set_update_part(part));
            let _ = slint::invoke_from_event_loop(show);
        };
        let work = move || {
            let content = update::download(&file, &release.version, progress)?;
            update::install(&content, &file, &release.version)
        };
        self.api.ask(work, |result| {
            core(|core| match result {
                Ok(()) => {
                    core.updates.restart = Some(core.now().get_playing());
                    let _ = slint::quit_event_loop();
                }
                Err(error) => {
                    log::error!("güncelleme kurulamadı: {error}");
                    core.update_state(UpdateState::Available);
                    core.toast(match error {
                        UpdateError::Denied => lang::t("The update needs administrator permission"),
                        _ => lang::t("The update couldn't be installed"),
                    });
                    // Program klasörüne yazılamıyorsa kullanıcı yeni sürümü sayfadan kendisi alabilir.
                    if matches!(error, UpdateError::Disk(_)) {
                        core.open_in_browser(update::PAGE);
                    }
                }
            });
        });
    }

    /// Her şey kaydedildikten sonra, programın son işi olarak.
    pub fn finish_update(&mut self) {
        if let Some(playing) = self.updates.restart.take() {
            update::start_new(playing);
        }
    }
}
