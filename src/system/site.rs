//! YouTube Music'in kendi oynatıcısı. Yaş sınırlı şarkıların akışını YouTube yalnızca oturum açılmış kendi
//! sayfasına verir; o sayfa programın ayrı bir kopyasında (`site_window.rs`), görünmeyen bir pencerede açılır.
//! Kimin neyi dinleyebileceğine böylece YouTube karar verir. Sayfayı tutan bileşen yalnızca Windows'ta var.

use std::io::{BufRead, BufReader, Error, ErrorKind, Result, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use super::site_words::{Opening, Order, PageWord, SiteNews, State, Word};
use crate::store::FOLDER;

/// Bu programın YouTube sayfası olarak açıldığını belirten sözcük
#[cfg(windows)]
pub const HELPER: &str = "--site-player";
/// İşi biten sayfa, hemen ardından yine gerekir diye bu kadar tutulur.
const IDLE: Duration = Duration::from_secs(30);

type News = Arc<dyn Fn(u64, SiteNews) + Send + Sync>;
/// Yenilenen çerezler, çalan şarkı değişmiş olsa da oturuma yazılır.
type Keep = fn(u64, Vec<(String, String)>);

/// Sayfanın uzaktan kumandası; süreci kendi iş parçacığı açar ve kapatır.
pub struct SitePlayer {
    orders: Sender<Order>,
}

impl SitePlayer {
    /// Sayfayı açacak bileşen kurulu değilse yoktur.
    pub fn new(keep: Keep, news: impl Fn(u64, SiteNews) + Send + Sync + 'static) -> Option<Self> {
        helper()?;
        let (orders, inbox) = mpsc::channel();
        let started =
            std::thread::Builder::new().name("site".into()).spawn(move || run(&inbox, keep, &(Arc::new(news) as News)));
        started.inspect_err(|error| log::error!("site iş parçacığı: {error}")).ok()?;
        Some(Self { orders })
    }

    pub fn open(&self, opening: Opening) {
        let _ = self.orders.send(Order::Open(Box::new(opening)));
    }

    pub fn change(&self, token: u64, state: State) {
        let _ = self.orders.send(Order::Change(token, state));
    }

    /// Az sonra gerekecek; kullanılmazsa kendiliğinden kapanır.
    pub fn warm(&self) {
        let _ = self.orders.send(Order::Warm);
    }

    /// Susturur; süreç az sonra kendiliğinden kapanır.
    pub fn rest(&self) {
        let _ = self.orders.send(Order::Rest);
    }

    /// Hesap değişti: eski oturumun sayfası hemen kapanır.
    pub fn close(&self) {
        let _ = self.orders.send(Order::Close);
    }
}

fn helper() -> Option<Command> {
    // Deneme derlemesinde sayfayı başka bir program tutabilir.
    #[cfg(debug_assertions)]
    if let Some(program) = std::env::var_os("TUNEBOLT_SITE_HELPER") {
        return Some(Command::new(program));
    }
    #[cfg(windows)]
    {
        super::webview::find_runtime()?;
        let mut command = Command::new(std::env::current_exe().ok()?);
        command.arg(HELPER);
        Some(command)
    }
    #[cfg(not(windows))]
    None
}

fn run(orders: &Receiver<Order>, keep: Keep, news: &News) {
    let mut helper: Option<Helper> = None;
    let mut resting = true;
    loop {
        let order = if helper.is_some() && resting {
            match orders.recv_timeout(IDLE) {
                Ok(order) => order,
                Err(RecvTimeoutError::Timeout) => Order::Close,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            let Ok(order) = orders.recv() else { return };
            order
        };
        match &order {
            Order::Open(opening) => {
                resting = false;
                let sent = helper.as_mut().is_some_and(|helper| helper.tell(&order).is_ok());
                if sent {
                    continue;
                }
                helper = Helper::start(keep, Arc::clone(news))
                    .and_then(|mut helper| helper.tell(&order).map(|()| helper))
                    .inspect_err(|error| {
                        log::warn!("YouTube sayfası açılamadı: {error}");
                        news(opening.token, SiteNews::Lost);
                    })
                    .ok();
            }
            Order::Warm if helper.is_none() => {
                helper = Helper::start(keep, Arc::clone(news))
                    .and_then(|mut helper| helper.tell(&order).map(|()| helper))
                    .inspect_err(|error| log::warn!("YouTube sayfası hazırlanamadı: {error}"))
                    .ok();
            }
            Order::Warm => {}
            Order::Change(..) => {
                if let Some(helper) = &mut helper {
                    let _ = helper.tell(&order);
                }
            }
            Order::Rest => {
                resting = true;
                if let Some(helper) = &mut helper {
                    let _ = helper.tell(&order);
                }
            }
            Order::Close => {
                resting = true;
                helper = None;
            }
        }
    }
}

struct Helper {
    process: Child,
    orders: ChildStdin,
    /// Sayfada açık olan şarkı
    token: Arc<AtomicU64>,
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Helper {
    fn start(keep: Keep, news: News) -> Result<Self> {
        let mut process = helper()
            .ok_or(ErrorKind::NotFound)?
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .current_dir(&*FOLDER)
            .spawn()?;
        let missing = || Error::from(ErrorKind::BrokenPipe);
        let orders = process.stdin.take().ok_or_else(missing)?;
        let words = BufReader::new(process.stdout.take().ok_or_else(missing)?);
        let token = Arc::new(AtomicU64::new(0));
        let current = Arc::clone(&token);
        std::thread::spawn(move || {
            for line in words.lines().map_while(Result::ok) {
                match serde_json::from_str(&line) {
                    Ok(Word::Note(text)) => log::info!("YouTube sayfası: {text}"),
                    Ok(Word::Trouble(text)) => log::warn!("YouTube sayfası: {text}"),
                    Ok(Word::Cookies(turn, cookies)) => keep(turn, cookies),
                    Ok(Word::Closed(token)) => news(token, SiteNews::Closed),
                    Ok(Word::Page(PageWord { token, news: word })) => news(token, SiteNews::Page(word)),
                    // İçinde çerez olabilir; kendisi yazılmaz.
                    Err(_) => log::warn!("YouTube sayfasının bir sözü anlaşılmadı"),
                }
            }
            news(current.load(Ordering::Relaxed), SiteNews::Lost);
        });
        Ok(Self { process, orders, token })
    }

    fn tell(&mut self, order: &Order) -> Result<()> {
        if let Order::Open(opening) = order {
            self.token.store(opening.token, Ordering::Relaxed);
        }
        let line = serde_json::to_string(order)?;
        writeln!(self.orders, "{line}")?;
        self.orders.flush()
    }
}
