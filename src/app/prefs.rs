//! Ayarlar sayfası: ekrandaki değerler ile `Settings` arasındaki köprü.

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::{Core, core};
use crate::audio::dsp::{BAND_RANGE, Equalizer};
use crate::audio::{self, Command};
use crate::store::{Appearance, FOLDER, Settings};
use crate::{App, Choice, Lang, Prefs, lang, system, update, youtube};

const NOTICES: &str = include_str!("../../THIRD_PARTY.txt");

pub const PRESETS: [(&str, [f32; 10]); 9] = [
    ("Flat", [0.0; 10]),
    ("Bass boost", [5.5, 5.0, 3.5, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Clear vocals", [-2.5, -2.0, -1.0, 0.5, 2.0, 3.0, 3.0, 2.0, 0.5, 0.0]),
    ("Bright", [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 1.5, 3.0, 4.5, 5.0]),
    ("Pop", [-1.0, 1.0, 2.0, 2.0, 0.5, -0.5, 0.5, 1.5, 2.0, 2.0]),
    ("Rock", [4.0, 3.0, 1.5, 0.0, -1.0, -0.5, 1.0, 2.5, 3.0, 3.0]),
    ("Electronic", [5.0, 4.0, 1.0, -0.5, -1.5, 0.5, 0.5, 1.5, 3.5, 4.0]),
    ("Acoustic", [2.5, 2.5, 2.0, 1.0, 1.0, 1.0, 2.0, 2.0, 1.5, 1.0]),
    ("Small speakers", [-6.0, -2.0, 3.5, 3.0, 1.0, 0.0, 0.5, 1.5, 2.5, 2.0]),
];

pub fn show(ui: &App, settings: &Settings) {
    super::words::show(ui, settings.lyrics_meaning, settings.lyrics_reading);
    let prefs = ui.global::<Prefs>();
    prefs.set_appearance(settings.appearance as i32);
    prefs.set_motion(settings.motion);
    prefs.set_lyrics_size(settings.lyrics_size);
    prefs.set_synced_lyrics(settings.synced_lyrics);
    prefs.set_autoplay(settings.autoplay);
    prefs.set_tray(settings.tray);
    prefs.set_autostart(settings.autostart);
    prefs.set_notifications(settings.notifications);
    prefs.set_graphics(settings.graphics);
    prefs.set_hotkeys(settings.hotkeys);
    prefs.set_hotkey_prefix(settings.hotkey_prefix as i32);
    prefs.set_normalize(settings.normalize);
    prefs.set_speed(settings.speed);
    prefs.set_keep_pitch(settings.keep_pitch);
    prefs.set_semitones(settings.semitones);
    show_languages(ui, &settings.language);
    prefs.set_updates(settings.updates);
    prefs.set_version(update::CURRENT.into());
    prefs.set_device(settings.device.as_deref().unwrap_or_default().into());
    show_equalizer(ui, settings);
}

fn show_languages(ui: &App, setting: &str) {
    let prefs = ui.global::<Prefs>();
    let system = Choice { id: SharedString::new(), label: lang::t("Same as system").into() };
    let own = lang::LANGUAGES.iter().map(|language| Choice { id: language.code.into(), label: language.name.into() });
    prefs.set_languages(ModelRc::new(VecModel::from_iter(std::iter::once(system).chain(own))));
    prefs.set_language(setting.into());
    prefs.set_language_name(lang::choose(setting).0.name.into());
}

fn show_equalizer(ui: &App, settings: &Settings) {
    let prefs = ui.global::<Prefs>();
    let equalizer = &settings.equalizer;
    prefs.set_equalizer(equalizer.enabled);
    prefs.set_preamp(equalizer.preamp);
    prefs.set_bands(ModelRc::new(VecModel::from(equalizer.bands.to_vec())));
    let names = PRESETS.iter().map(|(name, _)| *name).chain(settings.presets.iter().map(|(name, _)| name.as_str()));
    prefs.set_presets(ModelRc::new(VecModel::from(names.map(SharedString::from).collect::<Vec<_>>())));
    prefs.set_preset(matching(settings).unwrap_or_default().into());
}

/// Çubukların şu anki hali hangi hazır ayara denk geliyor.
fn matching(settings: &Settings) -> Option<&str> {
    let current = &settings.equalizer;
    let own = settings.presets.iter().find(|(_, saved)| saved.bands == current.bands && saved.preamp == current.preamp);
    let ready = PRESETS.iter().find(|(_, bands)| *bands == current.bands && current.preamp == 0.0);
    own.map(|(name, _)| name.as_str()).or(ready.map(|(name, _)| *name))
}

pub fn connect(ui: &App) {
    let prefs = ui.global::<Prefs>();
    prefs.on_changed_any(|| core(Core::prefs_changed));
    prefs.on_set_band(|index, gain| {
        core(|core| {
            if let Some(band) = core.settings.equalizer.bands.get_mut(index as usize) {
                *band = (gain * 2.0).round() / 2.0;
            }
            core.equalizer_changed();
        });
    });
    prefs.on_set_preamp(|gain| {
        core(|core| {
            core.settings.equalizer.preamp = ((gain * 2.0).round() / 2.0).clamp(-BAND_RANGE, BAND_RANGE);
            core.equalizer_changed();
        });
    });
    prefs.on_choose_preset(|name| core(|core| core.choose_preset(&name)));
    prefs.on_save_preset(|| core(Core::save_preset));
    prefs.on_choose_device(|id| {
        core(|core| {
            core.settings.device = Some(id.to_string()).filter(|id| !id.is_empty());
            core.player.send(Command::Device(core.settings.device.clone()));
            core.ui.global::<Prefs>().set_device(id);
            core.save_settings();
        });
    });
    prefs.on_choose_language(|language| core(|core| core.choose_language(&language)));
    prefs.on_autostart_changed(|| {
        core(|core| {
            let wanted = core.ui.global::<Prefs>().get_autostart();
            if system::set_autostart(wanted) {
                core.settings.autostart = wanted;
                core.save_settings();
            } else {
                core.ui.global::<Prefs>().set_autostart(!wanted);
                core.toast(lang::t("This setting couldn't be changed"));
            }
        });
    });
    prefs.on_hotkeys_changed(|| core(Core::hotkeys_changed));
    prefs.on_open_link(|_| core(Core::show_notices));
    prefs.on_section_shown(|section| {
        if section == 2 {
            core(|core| core.list_devices());
        }
    });
}

impl Core {
    pub fn prefs_changed(&mut self) {
        let prefs = self.ui.global::<Prefs>();
        let settings = &mut self.settings;
        let (synced, autoplay) = (settings.synced_lyrics, settings.autoplay);
        settings.appearance = match prefs.get_appearance() {
            1 => Appearance::Light,
            2 => Appearance::System,
            _ => Appearance::Dark,
        };
        settings.ambient = prefs.get_ambient();
        settings.motion = prefs.get_motion();
        settings.lyrics_size = prefs.get_lyrics_size();
        settings.synced_lyrics = prefs.get_synced_lyrics();
        settings.autoplay = prefs.get_autoplay();
        settings.tray = prefs.get_tray();
        settings.notifications = prefs.get_notifications();
        settings.updates = prefs.get_updates();
        settings.graphics = prefs.get_graphics();
        settings.normalize = prefs.get_normalize();
        settings.equalizer.enabled = prefs.get_equalizer();
        settings.speed = prefs.get_speed();
        settings.keep_pitch = prefs.get_keep_pitch();
        settings.semitones = prefs.get_semitones();
        self.player.send(Command::Vocals(prefs.get_vocals()));
        self.apply_sound();
        self.dress();
        self.save_settings();
        if autoplay != self.settings.autoplay {
            self.extend_queue();
        }
        if synced != self.settings.synced_lyrics {
            self.lyrics_setting_changed();
        }
    }

    /// Çubuğa dokunmak ekolayzeri de açar; kapalıyken oynatmak hiçbir şey duyurmazdı.
    fn equalizer_changed(&mut self) {
        self.settings.equalizer.enabled = true;
        self.player.send(Command::Equalizer(self.settings.equalizer.clone()));
        let prefs = self.ui.global::<Prefs>();
        let equalizer = &self.settings.equalizer;
        prefs.set_equalizer(true);
        prefs.set_preamp(equalizer.preamp);
        let bands = prefs.get_bands();
        for (index, gain) in equalizer.bands.iter().enumerate() {
            slint::Model::set_row_data(&bands, index, *gain);
        }
        prefs.set_preset(matching(&self.settings).unwrap_or_default().into());
        self.save_settings();
    }

    pub fn choose_preset(&mut self, name: &str) {
        let own = self.settings.presets.iter().find(|(saved, _)| saved == name).map(|(_, equalizer)| equalizer.clone());
        let ready = PRESETS.iter().find(|(ready, _)| *ready == name);
        let ready = ready.map(|(_, bands)| Equalizer { enabled: true, preamp: 0.0, bands: *bands });
        if let Some(chosen) = own.or(ready) {
            self.settings.equalizer = chosen;
            self.equalizer_changed();
        }
    }

    fn save_preset(&mut self) {
        if matching(&self.settings).is_some() {
            return self.toast(lang::t("This setting is already in the list"));
        }
        let mut number = self.settings.presets.len() + 1;
        let name = loop {
            let name = lang::with("My setting {0}", &number.to_string());
            if !self.settings.presets.iter().any(|(saved, _)| *saved == name) {
                break name;
            }
            number += 1;
        };
        self.settings.presets.push((name, self.settings.equalizer.clone()));
        self.save_settings();
        show_equalizer(&self.ui, &self.settings);
    }

    pub fn list_devices(&self) {
        // Aygıtları saymak bazı sürücülerde yavaştır; arayüz beklemez.
        self.api.ask(audio::devices, |found| {
            core(|core| {
                let system = Choice { id: SharedString::new(), label: lang::t("System default").into() };
                let found = found.into_iter().map(|(id, label)| Choice { id: id.into(), label: label.into() });
                let devices: Vec<Choice> = std::iter::once(system).chain(found).collect();
                core.ui.global::<Prefs>().set_devices(ModelRc::new(VecModel::from(devices)));
            });
        });
    }

    fn choose_language(&mut self, language: &str) {
        self.settings.language = language.into();
        self.save_settings();
        let (chosen, country) = lang::choose(language);
        lang::load(chosen);
        youtube::configure(chosen.at_google(), &country, youtube::visitor());
        show_languages(&self.ui, language);
        let words = self.ui.global::<Lang>();
        words.set_revision(words.get_revision() + 1);
        self.update_tray();
        self.forget_pages();
    }

    /// Lisans metinleri uygulamanın içindedir; Windows'un metin görüntüleyicisinde açılır.
    fn show_notices(&mut self) {
        let path = FOLDER.join("licenses.txt");
        let written = std::fs::create_dir_all(&*FOLDER).and_then(|()| std::fs::write(&path, NOTICES));
        if let Err(error) = written {
            log::warn!("lisanslar yazılamadı: {error}");
        }
        self.open_in_browser(&path.display().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_recognised() {
        let mut settings = Settings::default();
        assert_eq!(matching(&settings), Some("Flat"));
        settings.equalizer.bands = PRESETS[1].1;
        assert_eq!(matching(&settings), Some("Bass boost"));
        settings.equalizer.preamp = -2.0;
        assert_eq!(matching(&settings), None);
        settings.presets.push(("Benim".into(), settings.equalizer.clone()));
        assert_eq!(matching(&settings), Some("Benim"));
        assert!(PRESETS.iter().all(|(_, bands)| bands.iter().all(|gain| gain.abs() <= BAND_RANGE)));
    }
}
