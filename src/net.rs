//! Ortak HTTP istemcisi. Bağlantılar yeniden kullanılır, hata türleri arayüzün anlayacağı kadar yalındır.

use std::fmt;
use std::sync::LazyLock;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const AGENT_NAME: &str = concat!("TuneBolt/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    /// Sunucuya hiç ulaşılamadı.
    Offline,
    Status(u16),
    /// Yanıt geldi ama beklenen biçimde değil.
    Unexpected,
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offline => f.write_str("bağlantı yok"),
            Self::Status(code) => write!(f, "sunucu {code} döndürdü"),
            Self::Unexpected => f.write_str("beklenmeyen yanıt"),
        }
    }
}

impl From<ureq::Error> for NetError {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(code) => Self::Status(code),
            ureq::Error::Json(_) | ureq::Error::BodyExceedsLimit(_) => Self::Unexpected,
            _ => Self::Offline,
        }
    }
}

pub type Result<T> = std::result::Result<T, NetError>;

static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder()
        .tls_config(tls)
        .user_agent(AGENT_NAME)
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(25)))
        .max_idle_connections(12)
        .max_idle_connections_per_host(6)
        .build()
        .new_agent()
});

pub fn get(url: &str, limit: u64) -> Result<Vec<u8>> {
    Ok(AGENT.get(url).call()?.body_mut().with_config().limit(limit).read_to_vec()?)
}

pub fn get_json<T: DeserializeOwned>(url: &str, query: &[(&str, &str)]) -> Result<T> {
    let request = AGENT.get(url).query_pairs(query.iter().copied());
    Ok(request.call()?.body_mut().read_json()?)
}

pub fn get_json_with<T: DeserializeOwned>(url: &str, headers: &[(&str, &str)]) -> Result<T> {
    let request = headers.iter().fold(AGENT.get(url), |request, (name, value)| request.header(*name, *value));
    Ok(request.call()?.body_mut().read_json()?)
}

/// Yanıtın içeriği önemsizse.
pub fn visit(url: &str, headers: &[(&str, &str)]) -> Result<()> {
    let request = headers.iter().fold(AGENT.get(url), |request, (name, value)| request.header(*name, *value));
    request.call()?;
    Ok(())
}

pub fn post_form<T: DeserializeOwned>(url: &str, fields: &[(String, String)]) -> Result<T> {
    let fields = fields.iter().map(|(name, value)| (name.as_str(), value.as_str()));
    Ok(AGENT.post(url).send_form(fields)?.body_mut().read_json()?)
}

/// Akış parçasının yanıtı bu sürede başlamazsa yeni bağlantı denenir; şarkının önündeki ses bitmeden yetişir.
const PART_STARTS_WITHIN: Duration = Duration::from_secs(6);

/// `start..=end` baytlarını ister. Sunucu aralığı yok sayarsa fazlası atılır.
pub fn get_range(url: &str, start: u64, end: u64, agent: &str) -> Result<Vec<u8>> {
    let request = AGENT.get(url).config().timeout_recv_response(Some(PART_STARTS_WITHIN)).build();
    let mut response = request.header("Range", format!("bytes={start}-{end}")).header("User-Agent", agent).call()?;
    let wanted = (end - start + 1) as usize;
    if response.status().as_u16() == 206 {
        let body = response.body_mut().with_config().limit(wanted as u64 + 1).read_to_vec()?;
        return if body.len() == wanted { Ok(body) } else { Err(NetError::Offline) };
    }
    let body = response.body_mut().with_config().limit(end + 1).read_to_vec().unwrap_or_default();
    body.get(start as usize..=end as usize).map(<[u8]>::to_vec).ok_or(NetError::Unexpected)
}

pub fn post_json<B: Serialize, T: DeserializeOwned>(url: &str, headers: &[(&str, &str)], body: &B) -> Result<T> {
    Ok(post_for_cookies(url, headers, body)?.0)
}

/// Yanıtla birlikte sunucunun yenilediği çerezleri de verir.
pub fn post_for_cookies<B: Serialize, T: DeserializeOwned>(
    url: &str,
    headers: &[(&str, &str)],
    body: &B,
) -> Result<(T, Vec<String>)> {
    let mut request = AGENT.post(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request.send_json(body)?;
    let cookies = set_cookies(&response);
    Ok((response.body_mut().with_config().limit(32 << 20).read_json()?, cookies))
}

/// Yalnızca sunucunun yenilediği çerezler gereken istek
pub fn post_for_cookies_only(url: &str, headers: &[(&str, &str)], body: &str) -> Result<Vec<String>> {
    let request = headers.iter().fold(AGENT.post(url), |request, (name, value)| request.header(*name, *value));
    Ok(set_cookies(&request.send(body)?))
}

fn set_cookies(response: &ureq::http::Response<ureq::Body>) -> Vec<String> {
    let cookies = response.headers().get_all("set-cookie").iter();
    cookies.filter_map(|cookie| Some(cookie.to_str().ok()?.to_owned())).collect()
}

/// Kısa kesintilerde birkaç kez dener. Sunucunun kesin yanıtları (403 gibi) yeniden denenmez.
pub fn retry<T>(attempts: u32, mut work: impl FnMut() -> Result<T>) -> Result<T> {
    let mut wait = Duration::from_millis(300);
    for _ in 1..attempts {
        match work() {
            Err(NetError::Offline | NetError::Status(500..)) => std::thread::sleep(wait),
            result => return result,
        }
        wait *= 2;
    }
    work()
}

/// Bir hizmetin adresi. Geliştirme derlemesinde `TUNEBOLT_<AD>` ile yerel bir taklit sunucu gösterilebilir.
pub fn service(name: &str, address: &'static str) -> std::borrow::Cow<'static, str> {
    #[cfg(debug_assertions)]
    if let Ok(address) = std::env::var(format!("TUNEBOLT_{name}")) {
        return address.into();
    }
    let _ = name;
    address.into()
}
