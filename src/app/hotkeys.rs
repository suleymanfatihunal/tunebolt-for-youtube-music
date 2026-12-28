//! Uygulama arkadayken de çalışan kısayol tuşları.

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use slint::ComponentHandle;

use super::{Core, core};
use crate::{Prefs, lang};

/// Seçilebilen ön tuşlar; sıra ayarlardaki ve ekrandaki sıradır.
const PREFIXES: [Modifiers; 3] = [
    Modifiers::CONTROL.union(Modifiers::ALT),
    Modifiers::CONTROL.union(Modifiers::SHIFT),
    Modifiers::CONTROL.union(Modifiers::ALT).union(Modifiers::SHIFT),
];

type Act = fn(&mut Core);

const ACTIONS: [(Code, Act); 7] = [
    (Code::Space, Core::toggle),
    (Code::ArrowRight, Core::skip),
    (Code::ArrowLeft, Core::previous),
    (Code::ArrowUp, |core| core.louder(0.05)),
    (Code::ArrowDown, |core| core.louder(-0.05)),
    (Code::KeyM, Core::toggle_mute),
    (Code::KeyO, Core::show_main),
];

#[derive(Default)]
pub struct Hotkeys {
    manager: Option<GlobalHotKeyManager>,
    registered: Vec<HotKey>,
}

/// Olaylar başka iş parçacığından gelebilir.
pub fn listen() {
    GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
        if event.state != HotKeyState::Pressed {
            return;
        }
        let _ = slint::invoke_from_event_loop(move || {
            core(|core| {
                let at = core.hotkeys.registered.iter().position(|key| key.id() == event.id);
                if let Some((_, act)) = at.and_then(|at| ACTIONS.get(at)) {
                    act(core);
                }
            });
        });
    }));
}

impl Hotkeys {
    /// Hepsi alınabildiyse `true`. Biri bile başka programdaysa hiçbiri tutulmaz; yarısı çalışan kısayol yanıltır.
    fn set(&mut self, prefix: Option<Modifiers>) -> bool {
        if let Some(manager) = &self.manager {
            for key in self.registered.drain(..) {
                let _ = manager.unregister(key);
            }
        }
        let Some(prefix) = prefix else { return true };
        if self.manager.is_none() {
            self.manager = GlobalHotKeyManager::new().inspect_err(|error| log::warn!("kısayollar: {error}")).ok();
        }
        let Some(manager) = &self.manager else { return false };
        for (code, _) in ACTIONS {
            let key = HotKey::new(Some(prefix), code);
            if let Err(error) = manager.register(key) {
                log::warn!("kısayol alınamadı: {error}");
                self.set(None);
                return false;
            }
            self.registered.push(key);
        }
        true
    }
}

impl Core {
    pub fn apply_hotkeys(&mut self) {
        let prefix = PREFIXES[self.settings.hotkey_prefix.min(PREFIXES.len() - 1)];
        if !self.hotkeys.set(self.settings.hotkeys.then_some(prefix)) {
            self.settings.hotkeys = false;
            self.save_settings();
            self.ui.global::<Prefs>().set_hotkeys(false);
            self.toast(lang::t("Another app is using these keys"));
        }
    }

    pub fn hotkeys_changed(&mut self) {
        let prefs = self.ui.global::<Prefs>();
        self.settings.hotkeys = prefs.get_hotkeys();
        self.settings.hotkey_prefix = prefs.get_hotkey_prefix().max(0) as usize;
        self.save_settings();
        self.apply_hotkeys();
    }
}
