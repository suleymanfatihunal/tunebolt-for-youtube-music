//! Kullanıcının oturumu: sitenin çerezleri ve isteklere eklenen imza.

use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha1_smol::Sha1;

use super::ORIGIN;
use crate::store;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SignedIn {
    /// Oturumun açıldığı tarayıcının adı; site aynı oturumun aynı adla sürmesini bekler.
    pub agent: String,
    pub cookies: Vec<(String, String)>,
}

#[derive(Default)]
struct Held {
    account: Option<SignedIn>,
    /// Her oturum açma ve kapamada artar.
    turn: u64,
    /// Site oturumu tanımadı; kullanıcı yeniden açmalı.
    expired: bool,
}

static HELD: LazyLock<Mutex<Held>> =
    LazyLock::new(|| Mutex::new(Held { account: store::load_account(), turn: 0, expired: false }));

fn held<T>(work: impl FnOnce(&mut Held) -> T) -> T {
    work(&mut HELD.lock().unwrap_or_else(PoisonError::into_inner))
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
    if held(|held| held.turn) == turn {
        renew(&cookies.into_iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>());
    }
}

pub fn set(account: Option<SignedIn>) {
    store::save_account(account.as_ref());
    held(|held| *held = Held { account, turn: held.turn + 1, expired: false });
}

/// Oturumun düştüğünü bir kez bildirir.
pub fn take_expired() -> bool {
    held(|held| std::mem::take(&mut held.expired))
}

pub(super) fn turn() -> u64 {
    held(|held| held.turn)
}

/// Site `turn` sırasındaki oturumu tanımadı. O arada yeniden oturum açıldıysa yenisine dokunulmaz.
pub(super) fn expire(turn: u64) {
    let dropped = held(|held| {
        let dropped = held.turn == turn && held.account.take().is_some();
        held.expired |= dropped;
        dropped
    });
    if dropped {
        log::warn!("site oturumu tanımadı");
        store::save_account(None);
    }
}

pub(super) fn headers() -> Option<[(&'static str, String); 5]> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    held(|held| held.account.as_ref()?.headers(now))
}

/// Sunucu oturum çerezlerini zaman zaman yeniler; eskisi bir süre sonra geçmez olur.
pub(super) fn renew(set_cookies: &[String]) {
    let changed = held(|held| {
        let account = held.account.as_mut()?;
        account.renew(set_cookies).then(|| account.clone())
    });
    if let Some(account) = changed {
        store::save_account(Some(&account));
    }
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

    fn renew(&mut self, set_cookies: &[String]) -> bool {
        let mut changed = false;
        for text in set_cookies {
            let Some((name, value)) = text.split(';').next().and_then(|pair| pair.split_once('=')) else { continue };
            // Boş değer silme isteğidir; oturum gerçekten düştüyse sonraki yanıttan anlaşılır.
            let Some((_, old)) = self.cookies.iter_mut().find(|(old, _)| old == name.trim()) else { continue };
            if !value.is_empty() && value != "EXPIRED" && old != value {
                *old = value.into();
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> SignedIn {
        let pairs = [("SAPISID", "abc/def"), ("__Secure-1PAPISID", "abc/def"), ("SID", "x")];
        SignedIn { agent: "A".into(), cookies: pairs.map(|(name, value)| (name.into(), value.into())).to_vec() }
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
        assert!(account.renew(&sent));
        assert_eq!((account.cookie("SID"), account.cookie("SAPISID")), (Some("y"), Some("abc/def")));
        assert!(account.cookie("OTHER").is_none());
        assert!(!account.renew(&sent));
    }
}
