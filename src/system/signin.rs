//! Google ile oturum açma (Windows). Pencere bu programın ayrı bir kopyasında açılır: sayfayı gösteren WebView2
//! çökse bile müzik ve uygulama sürer, bellek de pencereyle birlikte geri verilir.

use std::io::{BufRead, BufReader, Error, ErrorKind, Result, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

use super::SignIn;
use crate::store::FOLDER;

/// Bu programın oturum penceresi olarak açıldığını belirten sözcük
pub const HELPER: &str = "--sign-in";
/// Önceden hazırlanan pencere bu süre içinde istenmezse kapatılır.
const UNUSED: Duration = Duration::from_secs(20);

/// Pencerenin uygulamaya yazdığı satırlar
#[derive(Serialize, Deserialize)]
pub enum Word {
    Note(String),
    Trouble(String),
    /// Oturum verisi diske yazılıyor; pencere kapanınca silinmeli.
    OnDisk,
    End(SignIn),
}

/// Pencerenin beklediği tek istek; hazır bekleyen sayfa görünür olur.
pub const SHOW: &str = "show";

struct Helper {
    process: Child,
    orders: ChildStdin,
    words: BufReader<ChildStdout>,
    started: Instant,
}

static READY: Mutex<Option<Helper>> = Mutex::new(None);

fn ready() -> std::sync::MutexGuard<'static, Option<Helper>> {
    READY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Düğmenin üstüne gelinince çağrılır: Google'ın sayfası görünmeyen bir pencerede yüklenmeye başlar.
pub fn prepare_sign_in(title: String, wait: String) {
    std::thread::spawn(move || {
        let started = {
            let mut held = ready();
            if held.is_some() {
                return;
            }
            let Ok(helper) = Helper::start(&title, &wait) else { return };
            held.insert(helper).started
        };
        std::thread::sleep(UNUSED);
        let unused = ready().take_if(|helper| helper.started == started);
        if let Some(helper) = unused {
            helper.end();
        }
    });
}

/// Sonuç bir kez, kendi iş parçacığından gelir.
pub fn sign_in(title: String, wait: String, done: impl FnOnce(SignIn) + Send + 'static) {
    std::thread::spawn(move || {
        let helper = ready().take().map_or_else(|| Helper::start(&title, &wait), Ok);
        let (result, on_disk) = match helper {
            Ok(helper) => helper.wait(),
            Err(error) => {
                log::warn!("oturum penceresi açılamadı: {error}");
                (SignIn::Unavailable, false)
            }
        };
        done(result);
        if on_disk {
            forget();
        }
    });
}

/// Oturum sayfasının diskte kalan verisini siler. Bileşen kapanınca dosyalarını birkaç saniye daha tutabilir.
fn forget() {
    // "signin" ilk sürümlerin klasörüdür; onlar çerezleri diske yazardı.
    for folder in [FOLDER.join("browser"), FOLDER.join("signin")] {
        for _ in 0..20 {
            if !folder.exists() || std::fs::remove_dir_all(&folder).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

impl Helper {
    fn start(title: &str, wait: &str) -> Result<Self> {
        if FOLDER.join("signin").exists() {
            forget();
        }
        let started = Instant::now();
        let mut process = Command::new(std::env::current_exe()?)
            .args([HELPER, title, wait])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            // Uygulamanın açılış klasörü (ör. taşınabilir bellek) pencere yüzünden meşgul kalmasın.
            .current_dir(&*FOLDER)
            .spawn()?;
        let missing = || Error::from(ErrorKind::BrokenPipe);
        let orders = process.stdin.take().ok_or_else(missing)?;
        let words = BufReader::new(process.stdout.take().ok_or_else(missing)?);
        Ok(Self { process, orders, words, started })
    }

    /// Pencereyi gösterir ve kapanmasını bekler. Oturum verisi diske yazıldıysa ikinci değer doğrudur.
    fn wait(mut self) -> (SignIn, bool) {
        let mut on_disk = false;
        let mut result = SignIn::Broken;
        // SAFETY: Süreç numarası yeterli; öne gelme hakkı kullanıcının tıkladığı bu uygulamadan devredilir.
        let _ = unsafe { AllowSetForegroundWindow(self.process.id()) };
        let _ = writeln!(self.orders, "{SHOW}");
        let mut line = String::new();
        while self.words.read_line(&mut line).is_ok_and(|length| length > 0) {
            let word = serde_json::from_str(&line);
            line.clear();
            match word {
                Ok(Word::Note(text)) => log::info!("oturum penceresi: {text}"),
                Ok(Word::Trouble(text)) => log::warn!("oturum penceresi: {text}"),
                Ok(Word::OnDisk) => on_disk = true,
                Ok(Word::End(end)) => {
                    result = end;
                    break;
                }
                Err(_) => {}
            }
        }
        if result == SignIn::Broken {
            let code = self.process.wait().ok().and_then(|status| status.code()).unwrap_or_default();
            log::warn!("oturum penceresi beklenmedik biçimde kapandı: {code:#x}");
        } else {
            self.end();
        }
        (result, on_disk)
    }

    fn end(mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
