//! Günlük. Sorun bildirildiğinde bakılacak küçük bir dosya; şarkı akış adresi ya da kişisel bilgi yazılmaz.

use std::fs::{self, File};
use std::io::Write;
use std::sync::{Mutex, PoisonError};

use log::{LevelFilter, Log, Metadata, Record};

use crate::store::FOLDER;

struct Journal(Mutex<(Option<File>, String)>);

impl Log for Journal {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.target().starts_with("tunebolt")
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let text = record.args().to_string();
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Bazı ses sürücüleri aynı uyarıyı saniyede yüzlerce kez verir.
        if held.1 == text {
            return;
        }
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let line = format!("{} {} {}\n", since.as_secs(), record.level(), text);
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        if let Some(file) = held.0.as_mut() {
            let _ = file.write_all(line.as_bytes());
        }
        held.1 = text;
    }

    fn flush(&self) {}
}

/// Her açılışta yeni günlük başlar, bir önceki saklanır.
pub fn start() {
    let path = FOLDER.join("tunebolt.log");
    let _ = fs::create_dir_all(&*FOLDER);
    let _ = fs::rename(&path, path.with_extension("old.log"));
    let journal = Journal(Mutex::new((File::create(&path).ok(), String::new())));
    if log::set_boxed_logger(Box::new(journal)).is_ok() {
        log::set_max_level(if cfg!(debug_assertions) { LevelFilter::Debug } else { LevelFilter::Info });
    }
    log::info!("{} {}", crate::net::AGENT_NAME, std::env::consts::OS);
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |fault| {
        // İletinin kendisi şarkı adı gibi bir metin taşıyabilir; yalnızca yeri yazılır.
        let place = fault.location().map(|place| format!("{}:{}", place.file(), place.line())).unwrap_or_default();
        log::error!("beklenmeyen hata, uygulama kapanıyor: {place}");
        usual(fault);
    }));
}
