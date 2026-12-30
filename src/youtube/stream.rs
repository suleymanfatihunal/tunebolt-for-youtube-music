//! Şarkının ses ve görüntü akışının adresi. Yalnızca YouTube'un şifresiz ve DRM'siz verdiği akışlar kullanılır;
//! korumalı bir akış gelirse çalınmaz.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;

use super::locale;
use crate::audio::Source;
use crate::net::{self, NetError};

const URL: &str = "https://music.youtube.com/youtubei/v1/player?prettyPrint=false";

/// Akış adresini açık (imzasız) veren istemci kimlikleri, deneme sırasıyla. Kaynak: yt-dlp'nin istemci tablosu.
struct Client {
    name: &'static str,
    number: &'static str,
    version: &'static str,
    model: &'static str,
    system: &'static str,
    system_version: &'static str,
    agent: &'static str,
}

const CLIENTS: [Client; 2] = [
    Client {
        name: "VISIONOS",
        number: "101",
        version: "1.02",
        model: "RealityDevice17,1",
        system: "visionOS",
        system_version: "26.5.23O471",
        agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) \
                Version/26.0 Safari/605.1.15",
    },
    Client {
        name: "IOS_PRODUCER",
        number: "92",
        version: "0.147.945",
        model: "iPhone16,2",
        system: "iPhone",
        system_version: "18.3.2.22D82",
        agent: "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
    },
];

#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub audio: Source,
    /// H.264 görüntü; yalnızca kliplerde anlamlıdır.
    pub video: Vec<VideoStream>,
    pub duration: f64,
    /// Bu adresi veren istemcininkiler az önce yarıda geri çevrildi; bu da kesilebilir.
    pub shaky: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoStream {
    pub url: String,
    pub agent: String,
    pub header_end: u64,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamError {
    Net(NetError),
    /// YouTube şarkıyı vermedi; nedeni kullanıcının dilinde.
    Refused(String),
    /// YouTube oturumsuz isteği doğrulamak istedi. Aynı istek birazdan çoğu zaman geçer.
    Doubted,
    /// Yaş sınırı var; akışı yalnızca oturum açılmış tarayıcıya verilir.
    AgeLimited,
    /// Açık akış yok (korumalı ya da canlı yayın).
    NoStream,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Response {
    playability_status: Playability,
    streaming_data: Streaming,
    player_config: PlayerConfig,
    video_details: Details,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Playability {
    status: String,
    reason: String,
    desktop_legacy_age_gate_reason: u32,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Streaming {
    expires_in_seconds: String,
    adaptive_formats: Vec<Format>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Format {
    itag: u32,
    url: Option<String>,
    mime_type: String,
    height: u32,
    index_range: Option<ByteRange>,
    loudness_db: Option<f32>,
    drm_families: Vec<String>,
}

#[derive(Deserialize)]
struct ByteRange {
    end: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PlayerConfig {
    audio_config: AudioConfig,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AudioConfig {
    loudness_db: Option<f32>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Details {
    length_seconds: String,
}

struct Kept {
    until: Instant,
    client: usize,
    stream: Stream,
}

type Cache = Mutex<HashMap<String, Kept>>;
static CACHE: LazyLock<Cache> = LazyLock::new(Cache::default);

/// Adresi süresi dolmadan geri çevrilen istemciler ve ne zamana kadar sona bırakılacakları.
type Shunned = [Option<Instant>; CLIENTS.len()];
static SHUNNED: Mutex<Shunned> = Mutex::new([None; CLIENTS.len()]);
const SHUN: Duration = Duration::from_secs(30 * 60);

/// Doğrulama istenince aynı isteğin yinelenmesinden önceki beklemeler (ms).
const WAITS: [u64; 3] = [700, 1500, 3000];

/// Akış adresini getirir; süresi dolmamış olan yeniden istenmez.
/// Uzun sürerse `wanted` arada bir sorulur: kullanıcı başka şarkıya geçtiyse bırakılır.
pub fn resolve(video_id: &str, wanted: impl Fn() -> bool) -> Result<Stream, StreamError> {
    // Yalnızca geliştirme derlemesinde: YouTube'a ulaşılamayan makinede "adres|başlık sonu" ile denenir.
    #[cfg(debug_assertions)]
    if let Some((url, header_end)) = sample("TUNEBOLT_STREAM") {
        let audio = Source { url, agent: String::new(), header_end, gain: 0.0 };
        let video = sample("TUNEBOLT_VIDEO").map(|(url, header_end)| VideoStream {
            url,
            agent: String::new(),
            header_end,
            height: 720,
        });
        return Ok(Stream { audio, video: video.into_iter().collect(), duration: 0.0, shaky: false });
    }
    resolve_real(video_id, wanted)
}

#[cfg(debug_assertions)]
fn sample(name: &str) -> Option<(String, u64)> {
    let (url, end) = std::env::var(name).ok()?.split_once('|').map(|(url, end)| (url.to_owned(), end.parse().ok()))?;
    Some((url, end?))
}

fn resolve_real(video_id: &str, wanted: impl Fn() -> bool) -> Result<Stream, StreamError> {
    if let Some(kept) = cache().get(video_id).filter(|kept| kept.until > Instant::now()) {
        return Ok(kept.stream.clone());
    }
    // Oturumsuz kimlik olmadan YouTube akış vermiyor; açılışta ilk şarkı ana sayfadan önce istenebilir.
    super::ensure_visitor().map_err(StreamError::Net)?;
    insist(&WAITS, wanted, || ask_all(video_id))
}

/// Doğrulama istenen isteği kısa aralarla yineler; öteki yanıtlar kesindir.
fn insist<T>(
    waits: &[u64],
    wanted: impl Fn() -> bool,
    mut ask: impl FnMut() -> Result<T, StreamError>,
) -> Result<T, StreamError> {
    for wait in waits {
        match ask() {
            Err(StreamError::Doubted) if wanted() => {
                log::info!("YouTube doğrulama istedi, {wait} ms sonra yeniden sorulacak");
                std::thread::sleep(Duration::from_millis(*wait));
            }
            result => return result,
        }
        if !wanted() {
            return Err(StreamError::Doubted);
        }
    }
    ask()
}

fn cache() -> MutexGuard<'static, HashMap<String, Kept>> {
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn shunned() -> MutexGuard<'static, Shunned> {
    SHUNNED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ask_all(video_id: &str) -> Result<Stream, StreamError> {
    let now = Instant::now();
    let late = shunned().map(|until| until.is_some_and(|until| until > now));
    let (client, mut stream, lifetime) = pick(late, |client| ask(&CLIENTS[client], video_id))?;
    stream.shaky = late[client];
    // Kesilebilecek adres saklanmaz: birazdan sağlamı alınabilir.
    if !stream.shaky {
        let mut cache = cache();
        cache.retain(|_, kept| kept.until > now);
        cache.insert(video_id.into(), Kept { until: now + lifetime, client, stream: stream.clone() });
    }
    Ok(stream)
}

/// Adresi veren ilk istemciyi seçer; `late` olanlar en sona kalır.
fn pick<T>(
    late: [bool; CLIENTS.len()],
    mut ask: impl FnMut(usize) -> Result<(T, Duration), StreamError>,
) -> Result<(usize, T, Duration), StreamError> {
    let mut order = [0, 1];
    order.sort_by_key(|client| late[*client]);
    let mut failure = StreamError::NoStream;
    for client in order {
        match ask(client) {
            Ok((stream, lifetime)) => return Ok((client, stream, lifetime)),
            Err(error @ StreamError::Net(NetError::Offline)) => return Err(error),
            // İlk istemcinin nedeni daha açıklayıcı; ikincisi yalnızca yedektir.
            Err(error) if failure == StreamError::NoStream => failure = error,
            Err(_) => {}
        }
    }
    Err(failure)
}

/// Sunucu adresi geri çevirdi. Süresi dolmadan geri çevrildiyse onu veren istemci bir süre sona bırakılır;
/// hep aynısı sorulursa yanıt değişmez, YouTube da bir süre sonra hiçbir şarkıyı vermez.
pub fn reject(video_id: &str) {
    let Some(kept) = cache().remove(video_id).filter(|kept| kept.until > Instant::now()) else { return };
    let url = &kept.stream.audio.url;
    let network = if url.contains("ip=") && url.contains("%3A") { "IPv6" } else { "IPv4" };
    let limited = if url.contains("52227522") { ", kısıtlama denemesinde" } else { "" };
    log::warn!("{} adresi geri çevrildi ({network}{limited})", CLIENTS[kept.client].name);
    shunned()[kept.client] = Some(Instant::now() + SHUN);
    cache().retain(|_, other| other.client != kept.client);
}

/// Akış bozuk çıktı; bir dahaki sefere adresi yeniden istensin.
pub fn forget(video_id: &str) {
    cache().remove(video_id);
}

fn ask(client: &Client, video_id: &str) -> Result<(Stream, Duration), StreamError> {
    let locale = locale();
    let body = json!({
        "context": { "client": {
            "clientName": client.name,
            "clientVersion": client.version,
            "deviceMake": "Apple",
            "deviceModel": client.model,
            "osName": client.system,
            "osVersion": client.system_version,
            "hl": locale.language,
            "gl": locale.country,
            "visitorData": locale.visitor,
        }},
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    let headers = [
        ("X-Goog-Visitor-Id", locale.visitor.as_deref().unwrap_or_default()),
        ("User-Agent", client.agent),
        ("X-Youtube-Client-Name", client.number),
        ("X-Youtube-Client-Version", client.version),
    ];
    let url = net::service("PLAYER", URL);
    let response: Response = net::retry(3, || net::post_json(&url, &headers, &body)).map_err(StreamError::Net)?;
    let lifetime = response.streaming_data.expires_in_seconds.parse::<u64>().unwrap_or(3600);
    // Uzun bir şarkının ortasında dolmasın diye yarım saat pay bırakılır.
    Ok((choose(response, client.agent)?, Duration::from_secs(lifetime.saturating_sub(1800).max(60))))
}

fn choose(response: Response, agent: &str) -> Result<Stream, StreamError> {
    let Playability { status, reason, desktop_legacy_age_gate_reason: age } = response.playability_status;
    match status.as_str() {
        "OK" => {}
        "AGE_VERIFICATION_REQUIRED" | "AGE_CHECK_REQUIRED" => return Err(StreamError::AgeLimited),
        "LOGIN_REQUIRED" if age != 0 => return Err(StreamError::AgeLimited),
        "LOGIN_REQUIRED" => return Err(StreamError::Doubted),
        _ => {
            log::info!("YouTube vermedi: {status}");
            return Err(StreamError::Refused(reason));
        }
    }
    let open =
        |format: &&Format| format.url.is_some() && format.index_range.is_some() && format.drm_families.is_empty();
    let place = |format: &Format| Some((format.url.clone()?, format.index_range.as_ref()?.end.parse::<u64>().ok()?));
    let formats = &response.streaming_data.adaptive_formats;
    // 141: 256 kbit/sn (Premium), 140: 128 kbit/sn AAC.
    let audio = [141, 140]
        .into_iter()
        .find_map(|itag| formats.iter().filter(open).find(|format| format.itag == itag))
        .ok_or(StreamError::NoStream)?;
    let (url, header_end) = place(audio).ok_or(StreamError::NoStream)?;
    let loudness = audio.loudness_db.or(response.player_config.audio_config.loudness_db).unwrap_or(0.0);
    let mut video: Vec<VideoStream> = formats
        .iter()
        .filter(open)
        .filter(|format| format.mime_type.contains("avc1"))
        .filter_map(|format| {
            let (url, header_end) = place(format)?;
            Some(VideoStream { url, agent: agent.into(), header_end, height: format.height })
        })
        .collect();
    video.sort_by_key(|stream| stream.height);
    Ok(Stream {
        // Hedeften kısık şarkılar en çok 6 dB yükseltilir; daha fazlası gürültüyü öne çıkarır.
        audio: Source { url, agent: agent.into(), header_end, gain: (-loudness).clamp(-24.0, 6.0) },
        video,
        duration: response.video_details.length_seconds.parse().unwrap_or(0.0),
        shaky: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(value: serde_json::Value) -> Response {
        serde_json::from_value(value).unwrap_or_default()
    }

    fn format(itag: u32, mime: &str, height: u32) -> serde_json::Value {
        json!({ "itag": itag, "url": format!("https://x/{itag}"), "mimeType": mime, "height": height,
                "indexRange": { "start": "10", "end": "99" }, "loudnessDb": 3.5 })
    }

    #[test]
    fn picks_the_best_open_audio_and_sorts_the_clips() {
        let formats = [
            format(137, "video/mp4; codecs=\"avc1.640028\"", 1080),
            format(134, "video/mp4; codecs=\"avc1.4D401E\"", 360),
            format(313, "video/webm; codecs=\"vp9\"", 2160),
            format(140, "audio/mp4", 0),
        ];
        let found = choose(
            response(json!({ "playabilityStatus": { "status": "OK" }, "streamingData": { "adaptiveFormats": formats },
                             "videoDetails": { "lengthSeconds": "213" } })),
            "a",
        );
        let Ok(stream) = found else { unreachable!("{found:?}") };
        assert_eq!((stream.audio.url.as_str(), stream.audio.header_end), ("https://x/140", 99));
        assert!((stream.audio.gain + 3.5).abs() < 1e-6);
        assert_eq!(stream.video.iter().map(|video| video.height).collect::<Vec<_>>(), [360, 1080]);
        assert_eq!(stream.duration, 213.0);
    }

    #[test]
    fn protected_streams_are_never_used() {
        let mut protected = format(140, "audio/mp4", 0);
        protected["drmFamilies"] = json!(["WIDEVINE"]);
        let found = choose(
            response(json!({ "playabilityStatus": { "status": "OK" },
                             "streamingData": { "adaptiveFormats": [protected] } })),
            "a",
        );
        assert_eq!(found, Err(StreamError::NoStream));
    }

    #[test]
    fn a_refusal_carries_its_reason() {
        let refused = json!({ "playabilityStatus": { "status": "UNPLAYABLE", "reason": "Ülkende yok" } });
        assert_eq!(choose(response(refused), "a"), Err(StreamError::Refused("Ülkende yok".into())));
    }

    #[test]
    fn sign_in_demands_are_told_apart() {
        let doubted = json!({ "playabilityStatus": { "status": "LOGIN_REQUIRED", "reason": "Sign in" } });
        assert_eq!(choose(response(doubted), "a"), Err(StreamError::Doubted));
        let aged = json!({ "playabilityStatus": { "status": "LOGIN_REQUIRED", "desktopLegacyAgeGateReason": 1 } });
        assert_eq!(choose(response(aged), "a"), Err(StreamError::AgeLimited));
    }

    #[test]
    fn a_client_whose_addresses_are_turned_back_is_asked_last() {
        let choose = |late, answers: [Result<u8, StreamError>; 2]| {
            let mut asked = Vec::new();
            let found = pick(late, |client| {
                asked.push(client);
                answers[client].clone().map(|stream| (stream, Duration::ZERO))
            });
            (found.map(|(client, stream, _)| (client, stream)), asked)
        };
        let refused = |reason: &str| Err(StreamError::Refused(reason.into()));
        assert_eq!(choose([false, false], [Ok(1), Ok(2)]), (Ok((0, 1)), vec![0]));
        assert_eq!(choose([true, false], [Ok(1), Ok(2)]), (Ok((1, 2)), vec![1]));
        assert_eq!(choose([true, false], [Ok(1), refused("b")]), (Ok((0, 1)), vec![1, 0]));
        assert_eq!(choose([true, true], [Ok(1), Ok(2)]), (Ok((0, 1)), vec![0]));
        assert_eq!(choose([false, false], [refused("a"), refused("b")]).0, Err(StreamError::Refused("a".into())));
    }

    #[test]
    fn a_doubted_request_is_repeated_until_it_passes() {
        let tries = |answers: &[Result<u8, StreamError>], wanted: bool| {
            let mut left = answers.iter().cloned();
            let mut count = 0;
            let result = insist(
                &[0, 0],
                || wanted,
                || {
                    count += 1;
                    left.next().unwrap_or(Err(StreamError::NoStream))
                },
            );
            (result, count)
        };
        let doubted = || Err(StreamError::Doubted);
        assert_eq!(tries(&[doubted(), Ok(7)], true), (Ok(7), 2));
        assert_eq!(tries(&[doubted(), doubted(), doubted()], true), (doubted(), 3));
        assert_eq!(tries(&[Err(StreamError::AgeLimited), Ok(7)], true), (Err(StreamError::AgeLimited), 1));
        assert_eq!(tries(&[doubted(), Ok(7)], false), (doubted(), 1));
    }
}
