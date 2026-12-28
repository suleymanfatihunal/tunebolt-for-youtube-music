//! Sessiz deneme. `TUNEBOLT_TRIAL=1` ile açılınca pencere ekranın dışında durur, odak almaz, ses çıkarmaz;
//! uygulama bir şarkıyı kendisi çalar, veri klasörüne günlük ve ekran görüntüsü bırakıp kapanır.

use std::time::{Duration, Instant};

use slint::{ComponentHandle, Timer};

use super::{Core, core};
use crate::store::FOLDER;
use crate::system::{self, SignIn};
use crate::{Now, Shell, Tab};

pub fn on() -> bool {
    std::env::var_os("TUNEBOLT_TRIAL").is_some()
}

type Step = (u64, fn(&mut Core));

const STEPS: [Step; 9] = [
    (5, |core| core.play_first()),
    (15, |core| core.report("çalıyor")),
    (16, |core| {
        core.snapshot("ana-sayfa");
        core.open_lyrics();
    }),
    (24, |core| core.snapshot("sozler")),
    (25, |core| {
        core.ui.global::<Shell>().set_player_open(false);
        core.seek_near_end();
    }),
    (50, |core| core.report("sonraki şarkı")),
    (51, |core| {
        core.ui.global::<Shell>().set_player_open(true);
        core.choose_video(true);
    }),
    (64, |core| {
        core.report("klip");
        core.snapshot("klip");
        core.choose_video(false);
        // Yalnızca Google sayfasının açılabildiğine bakılır; pencere görünmez, oturum açılmaz.
        system::sign_in(String::new(), String::new(), |result| {
            let done = matches!(result, SignIn::Done { .. });
            log::info!("deneme: oturum penceresi kapandı, oturum açıldı: {done}");
        });
    }),
    (80, |core| {
        core.report("bitti");
        let _ = slint::quit_event_loop();
    }),
];

pub fn schedule() {
    for (second, step) in STEPS {
        Timer::single_shot(Duration::from_secs(second), move || core(step));
    }
}

impl Core {
    fn report(&self, step: &str) {
        let now = self.ui.global::<Now>();
        log::info!(
            "deneme: {step}: {} ({:.1}/{:.0} sn, çalıyor: {}, bekliyor: {}, sıra: {})",
            now.get_title(),
            now.get_position(),
            now.get_duration(),
            now.get_playing(),
            now.get_buffering(),
            self.playback.queue.entries().len(),
        );
    }

    fn snapshot(&self, name: &str) {
        let started = Instant::now();
        match self.ui.window().take_snapshot() {
            Ok(picture) => {
                let path = FOLDER.join(name).with_extension("png");
                let (width, height) = (picture.width(), picture.height());
                let saved =
                    image::save_buffer(&path, picture.as_bytes(), width, height, image::ExtendedColorType::Rgba8);
                log::info!("deneme: görüntü {name} {width}x{height} {:?} {saved:?}", started.elapsed());
            }
            Err(error) => log::warn!("deneme: görüntü alınamadı: {error}"),
        }
    }

    fn open_lyrics(&self) {
        let shell = self.ui.global::<Shell>();
        shell.set_tab(Tab::Lyrics);
        shell.set_player_open(true);
    }
}
