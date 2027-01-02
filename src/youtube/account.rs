//! Kullanıcının oturumu: sitenin çerezleri ve isteklere eklenen imza.

use std::sync::mpsc::{self, Sender};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha1_smol::Sha1;

use super::ORIGIN;
use crate::net::{self, NetError};
use crate::store;

/// Sitenin açık duran sayfası oturumu bu adresten, bu kadar arayla (saniye) tazeler. Tazelenmeyen oturum bir süre
/// sonra tanınmaz olur; uygulamanın açık duran bir sayfası olmadığından bunu kendisi yapar.
const ROTATE: &str = "https://accounts.youtube.com/RotateCookies";
const ROTATE_ORIGIN: &str = "https://accounts.youtube.com";
const ROTATE_EVERY: u64 = 600;
/// Site oturumu tanımayınca beklemeden tazelenir; aynı anda gelen yanıtlar bunu yinelemesin.
const ROTATE_AGAIN: u64 = 30;
/// Tanınmayan oturum bu kadar saniye sonra yeniden sorulur; sonrakiler altı saatte bir.
const ASK_AGAIN: [u64; 3] = [30, 300, 3600];
/// Bu kadar saniyedir tanınmayan oturum artık saklanmaz.
const GIVE_UP: u64 = 30 * 24 * 3600;
/// Oturum açılırken henüz olmayıp sonradan gelebilen çerezler. Ötekilerin yalnızca değeri yenilenir.
const LATER: [&str; 8] = [
    "SIDCC",
    "__Secure-1PSIDCC",
    "__Secure-3PSIDCC",
    "__Secure-1PSIDTS",
    "__Secure-3PSIDTS",
    "__Secure-1PSIDRTS",
    "__Secure-3PSIDRTS",
    "LOGIN_INFO",
];

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SignedIn {
    /// Oturumun açıldığı tarayıcının adı; site aynı oturumun aynı adla sürmesini bekler.
    pub agent: String,
    pub cookies: Vec<(String, String)>,
    /// En son ne zaman tazelendiği (1970'ten beri saniye)
    #[serde(default)]
    pub renewed: u64,
    /// Sitenin tanımamaya başladığı an; 0 ise oturum geçerli.
    #[serde(default)]
    pub refused: u64,
}

#[derive(Default)]
struct Held {
    account: Option<SignedIn>,
    /// Sitenin tanımadığı oturum. Bu bazen geçicidir; kullanıcıdan yeniden oturum açması istenir ama eskisi bir
    /// süre daha denenir.
    parked: Option<SignedIn>,
    /// Her oturum açma ve kapamada artar.
    turn: u64,
    /// Site oturumu tanımadı; kullanıcı yeniden açmalı.
    expired: bool,
    /// Son tazeleme denemesi
    tried: u64,
    /// YouTube'un kendi sayfası açık; oturumu o tazeler.
    lent: bool,
}

static HELD: LazyLock<Mutex<Held>> = LazyLock::new(|| {
    let stored = store::load_account();
    let (account, parked) = stored.map_or((None, None), |stored| match stored.refused {
        0 => (Some(stored), None),
        _ => (None, Some(stored)),
    });
    Mutex::new(Held { account, parked, ..Held::default() })
});
/// Aynı anda tek yazma; her yazan o andaki son hali yazar.
static SAVING: Mutex<()> = Mutex::new(());
/// Aynı anda tek tazeleme
static ROTATING: Mutex<()> = Mutex::new(());
static KEEPER: OnceLock<Sender<()>> = OnceLock::new();

fn held<T>(work: impl FnOnce(&mut Held) -> T) -> T {
    work(&mut lock(&HELD))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn save() {
    let _one = lock(&SAVING);
    let account = held(|held| held.account.as_ref().or(held.parked.as_ref()).cloned());
    store::save_account(account.as_ref());
}

pub fn signed_in() -> bool {
    held(|held| held.account.is_some())
}

/// Geçerli oturumun çerezleri ve sırası
pub fn cookies() -> Option<(u64, Vec<(String, String)>)> {
    held(|held| Some((held.turn, held.account.as_ref()?.cookies.clone())))
}

/// YouTube'un kendi sayfası `turn` sırasındaki oturumun çerezlerini yenilemiş olabilir.
pub fn keep(turn: u64, cookies: Vec<(String, String)>) {
    let cookies: Vec<_> = cookies.into_iter().map(|(name, value)| format!("{name}={value}")).collect();
    renew(turn, &cookies);
}

/// YouTube'un kendi sayfası açıldı ya da kapandı.
pub fn lend(on: bool) {
    held(|held| held.lent = on);
}

pub fn set(account: Option<SignedIn>) {
    held(|held| *held = Held { account, turn: held.turn + 1, ..Held::default() });
    save();
    if let Some(keeper) = KEEPER.get() {
        let _ = keeper.send(());
    }
}

/// Oturumun düştüğünü bir kez bildirir.
pub fn take_expired() -> bool {
    held(|held| std::mem::take(&mut held.expired))
}

/// İsteğin gönderildiği andaki oturum
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Moment {
    turn: u64,
    renewed: u64,
}

pub(super) fn moment() -> Moment {
    held(|held| Moment { turn: held.turn, renewed: held.account.as_ref().map_or(0, |account| account.renewed) })
}

/// Site o andaki oturumu tanımadı. Arada yeniden oturum açıldıysa yenisine dokunulmaz.
pub(super) fn expire(asked: Moment) {
    let dropped = held(|held| {
        let dropped = held.account.take_if(|_| held.turn == asked.turn);
        let dropped = dropped.map(|account| SignedIn { refused: now(), ..account });
        held.expired |= dropped.is_some();
        let any = dropped.is_some();
        held.parked = dropped.or(held.parked.take());
        any
    });
    if dropped {
        log::warn!("site oturumu tanımadı; yeniden denenmek üzere bir süre saklanıyor");
        save();
    }
}

/// Geçerli oturumun sırası ve isteğe eklenecekler
pub(super) fn headers() -> Option<(u64, [(&'static str, String); 5])> {
    held(|held| Some((held.turn, held.account.as_ref()?.headers(now())?)))
}

/// Sunucu oturum çerezlerini zaman zaman yeniler; eskisi bir süre sonra geçmez olur.
pub(super) fn renew(turn: u64, set_cookies: &[String]) {
    let renew = |held: &mut Held| held.account.as_mut().is_some_and(|account| account.renew(set_cookies, now()));
    if held(|held| held.turn == turn && renew(held)) {
        save();
    }
}

/// Oturum açık kaldıkça onu tazeler, sitenin tanımadığını ara sıra yeniden sorar. Geri gelirse `returned` çağrılır.
pub fn look_after(returned: impl Fn() + Send + 'static) {
    let (keeper, woken) = mpsc::channel();
    if KEEPER.set(keeper).is_err() {
        return;
    }
    let work = move || {
        let hours = |since: u64| now().saturating_sub(since) / 3600;
        match held(|held| (held.account.clone(), held.parked.clone())) {
            (Some(account), _) if account.renewed == 0 => log::info!("oturum açık, henüz tazelenmemiş"),
            (Some(account), _) => log::info!("oturum açık, {} saat önce tazelendi", hours(account.renewed)),
            (None, Some(parked)) => log::info!("site oturumu {} saattir tanımıyor", hours(parked.refused)),
            (None, None) => log::info!("oturum açılmamış"),
        }
        let mut asked = 0;
        // Açılışta tanınmayan oturum hemen sorulur.
        let mut ask_at = 0;
        loop {
            if !held(|held| held.lent) {
                rotate_if_due(ROTATE_EVERY);
            }
            if held(|held| held.parked.is_none()) {
                (asked, ask_at) = (0, now() + ASK_AGAIN[0]);
            } else if now() >= ask_at {
                ask_at = now() + ASK_AGAIN.get(asked).copied().unwrap_or(6 * 3600);
                asked += 1;
                if ask_parked() {
                    returned();
                }
            }
            if let Err(mpsc::RecvTimeoutError::Disconnected) = woken.recv_timeout(Duration::from_secs(ASK_AGAIN[0])) {
                return;
            }
        }
    };
    if let Err(error) = std::thread::Builder::new().name("oturum".into()).spawn(work) {
        log::error!("oturum iş parçacığı: {error}");
    }
}

/// Site o andaki oturumu tanımadı: çerezlerin süresi geçmiş olabilir, tazelenir. İstek yoldayken tazelendiyse hemen
/// yeniden sorulur; tazelenemiyorsa kısa bir süre beklenir.
pub(super) fn freshen(asked: Moment) {
    if moment() == asked {
        rotate_if_due(ROTATE_AGAIN);
    }
    if moment() == asked {
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn rotate_if_due(every: u64) {
    let _one = lock(&ROTATING);
    let now = now();
    let due = held(|held| {
        let account = held.account.as_ref()?;
        // Saat geri alınmış olabilir.
        let waited = now.abs_diff(account.renewed).min(now.abs_diff(held.tried));
        (waited >= every).then(|| (held.turn, account.clone()))
    });
    let Some((turn, account)) = due else { return };
    let result = account.rotate();
    // Ağ yokken yapılan deneme sayılmaz; birazdan yinelenir.
    if !matches!(result, Err(NetError::Offline)) {
        held(|held| held.tried = now);
    }
    match result {
        Ok(cookies) => {
            if account.renewed.abs_diff(now) > 2 * ROTATE_EVERY {
                log::info!("oturum tazelendi ({} çerez)", cookies.len());
            }
            held(|held| {
                if let Some(account) = held.account.as_mut().filter(|_| held.turn == turn) {
                    account.renew(&cookies, now);
                    account.renewed = now;
                }
            });
            save();
        }
        // Çok sık sorulunca 429 gelir; oturum tazedir.
        Err(NetError::Status(429)) => {}
        Err(error) => log::warn!("oturum tazelenemedi: {error}"),
    }
}

/// Sitenin tanımadığı oturumu yeniden sorar; tanıyorsa geri koyar.
fn ask_parked() -> bool {
    let _one = lock(&ROTATING);
    let Some((turn, mut account)) = held(|held| Some((held.turn, held.parked.clone()?))) else { return false };
    if now().saturating_sub(account.refused) > GIVE_UP {
        held(|held| held.parked = None);
        save();
        return false;
    }
    if let Ok(cookies) = account.rotate() {
        account.renew(&cookies, now());
        account.renewed = now();
    }
    let known = account.headers(now()).is_some_and(|headers| matches!(super::knows(&headers), Ok(true)));
    let returned = held(|held| {
        if held.turn != turn || held.parked.is_none() {
            return false;
        }
        if known {
            account.refused = 0;
            *held = Held { account: Some(account), turn: turn + 1, tried: held.tried, ..Held::default() };
        } else {
            held.parked = Some(account);
        }
        known
    });
    save();
    if returned {
        log::info!("site oturumu yeniden tanıdı");
    }
    returned
}

impl SignedIn {
    fn cookie(&self, name: &str) -> Option<&str> {
        self.cookies.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
    }

    /// Sitenin kendi sayfasının gönderdiği imza: zaman, gizli çerez ve adresin özeti.
    fn headers(&self, now: u64) -> Option<[(&'static str, String); 5]> {
        let sign = |label: &str, secret: &str| {
            format!("{label} {now}_{}", Sha1::from(format!("{now} {secret} {ORIGIN}")).digest())
        };
        let main = self.cookie("SAPISID").or(self.cookie("__Secure-3PAPISID"))?;
        let others = [("SAPISID1PHASH", "__Secure-1PAPISID"), ("SAPISID3PHASH", "__Secure-3PAPISID")];
        let others = others.iter().filter_map(|(label, name)| Some(sign(label, self.cookie(name)?)));
        let signature = std::iter::once(sign("SAPISIDHASH", main)).chain(others).collect::<Vec<_>>().join(" ");
        let cookies = self.cookies.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>();
        Some([
            ("Authorization", signature),
            ("Cookie", cookies.join("; ")),
            ("User-Agent", self.agent.clone()),
            ("X-Goog-AuthUser", "0".into()),
            ("X-Origin", ORIGIN.into()),
        ])
    }

    fn renew(&mut self, set_cookies: &[String], now: u64) -> bool {
        let mut changed = false;
        for text in set_cookies {
            let Some((name, value)) = text.split(';').next().and_then(|pair| pair.split_once('=')) else { continue };
            let name = name.trim();
            // Boş değer silme isteğidir; oturum gerçekten düştüyse sonraki yanıttan anlaşılır.
            if value.is_empty() || value == "EXPIRED" {
                continue;
            }
            match self.cookies.iter_mut().find(|(old, _)| old == name) {
                Some((_, old)) if old == value => continue,
                Some((_, old)) => *old = value.into(),
                None if LATER.contains(&name) => self.cookies.push((name.into(), value.into())),
                None => continue,
            }
            changed = true;
            // Tazelendiği bundan anlaşılır; kimin tazelediği önemsizdir.
            if name.ends_with("PSIDTS") {
                self.renewed = now;
            }
        }
        changed
    }

    /// Sitenin yenilediği çerezleri verir. Gövde, sitenin "elimde bir şey yok" demek için gönderdiğidir.
    fn rotate(&self) -> net::Result<Vec<String>> {
        let cookies = self.cookies.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>();
        let headers = [
            ("Cookie", cookies.join("; ")),
            ("User-Agent", self.agent.clone()),
            ("Origin", ROTATE_ORIGIN.into()),
            ("Content-Type", "application/json".into()),
        ];
        let headers = headers.each_ref().map(|(name, value)| (*name, value.as_str()));
        net::post_for_cookies_only(&net::service("ROTATE", ROTATE), &headers, "[000,\"-0000000000000000000\"]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> SignedIn {
        let pairs = [("SAPISID", "abc/def"), ("__Secure-1PAPISID", "abc/def"), ("SID", "x")];
        SignedIn {
            agent: "A".into(),
            cookies: pairs.map(|(name, value)| (name.into(), value.into())).to_vec(),
            ..SignedIn::default()
        }
    }

    #[test]
    fn requests_are_signed_like_the_site_does() {
        let headers = account().headers(1_700_000_000).unwrap_or_default();
        let hash = Sha1::from("1700000000 abc/def https://music.youtube.com").digest();
        assert_eq!(headers[0].1, format!("SAPISIDHASH 1700000000_{hash} SAPISID1PHASH 1700000000_{hash}"));
        assert_eq!(headers[1].1, "SAPISID=abc/def; __Secure-1PAPISID=abc/def; SID=x");
        assert!(SignedIn::default().headers(0).is_none());
    }

    #[test]
    fn renewed_cookies_replace_the_old_ones() {
        let mut account = account();
        let sent = ["SID=y; Path=/; Secure", "SAPISID=; Max-Age=0", "OTHER=1", "bozuk"].map(String::from);
        assert!(account.renew(&sent, 50));
        assert_eq!((account.cookie("SID"), account.cookie("SAPISID")), (Some("y"), Some("abc/def")));
        assert!(account.cookie("OTHER").is_none());
        assert!(!account.renew(&sent, 60));
        assert_eq!(account.renewed, 0);
    }

    #[test]
    fn a_cookie_that_comes_after_signing_in_is_kept() {
        let mut account = account();
        let sent = ["__Secure-1PSIDTS=sidts-1; Domain=.youtube.com; Path=/".to_owned()];
        assert!(account.renew(&sent, 50));
        assert_eq!((account.cookie("__Secure-1PSIDTS"), account.renewed), (Some("sidts-1"), 50));
        assert!(!account.renew(&sent, 90), "aynı değer yeni sayılmaz");
        assert_eq!(account.renewed, 50);
    }

    #[test]
    fn a_session_stored_by_an_older_version_still_opens() {
        let stored = r#"{"agent":"A","cookies":[["SID","x"]]}"#;
        let account: SignedIn = serde_json::from_str(stored).unwrap_or_default();
        assert_eq!((account.cookie("SID"), account.renewed, account.refused), (Some("x"), 0, 0));
    }
}
