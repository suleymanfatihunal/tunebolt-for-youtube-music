//! Klibin görüntüsü. Sesin saatine bakar: her kare, müziğin o saniyesi duyulurken gösterilir.
//! Duraklatma ve sarma için ayrıca komut gerekmez, konum değişince görüntü ona uyar.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::Duration;

use openh264::OpenH264API;
use openh264::decoder::{DecodeOptions, Decoder, DecoderConfig, Flush};
use openh264::formats::YUVSource;

use crate::audio::Player;
use crate::audio::mp4::{self, Codec, Init, Sample};
use crate::covers::Pixels;
use crate::net;
use crate::youtube::stream::VideoStream;

/// Bundan geç kalan kare gösterilmeden atlanır.
const LATE: f64 = 0.09;
/// Görüntü bu kadar geride kalırsa çözmekle uğraşılmaz, doğrudan şimdiki yere atlanır.
const LOST: f64 = 1.5;
const MAX_HEIGHT: u32 = 720;

/// Çalan klip; bırakılınca durur.
pub struct Clip {
    stop: Arc<AtomicBool>,
    shown: Arc<AtomicBool>,
}

impl Clip {
    /// `show` klibin iş parçacığında çağrılır.
    pub fn start(source: VideoStream, player: Player, token: u64, show: impl Fn(Pixels) + Send + 'static) -> Self {
        let clip = Self { stop: Arc::default(), shown: Arc::new(AtomicBool::new(true)) };
        let (stop, shown) = (Arc::clone(&clip.stop), Arc::clone(&clip.shown));
        let run = move || {
            if let Err(error) = play(source, &player, token, &stop, &shown, show) {
                log::warn!("klip: {error}");
            }
        };
        if let Err(error) = std::thread::Builder::new().name("klip".into()).spawn(run) {
            log::error!("klip başlatılamadı: {error}");
        }
        clip
    }

    /// Görünmeyen klip ne indirilir ne çözülür.
    pub fn set_shown(&self, shown: bool) {
        self.shown.store(shown, Ordering::Relaxed);
    }
}

impl Drop for Clip {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Ekrana yetecek en iyi görüntü.
pub fn choose(streams: &[VideoStream]) -> Option<VideoStream> {
    let fitting = streams.iter().filter(|stream| stream.height <= MAX_HEIGHT).max_by_key(|stream| stream.height);
    fitting.or_else(|| streams.iter().min_by_key(|stream| stream.height)).cloned()
}

/// H.264 çözücü ve karelerin zamanı. Kareler çözülme sırasıyla girer, gösterilme sırasıyla çıkar.
struct Pictures {
    decoder: Decoder,
    parameters: Vec<u8>,
    length_size: usize,
    times: BinaryHeap<Reverse<u64>>,
    packet: Vec<u8>,
    fresh: bool,
}

impl Pictures {
    fn new(codec: &Codec) -> Result<Self, String> {
        let Codec::Avc { parameters, length_size } = codec else { return Err("görüntü değil".into()) };
        let config = DecoderConfig::new();
        Ok(Self {
            decoder: Decoder::with_api_config(OpenH264API::from_source(), config).map_err(|e| e.to_string())?,
            parameters: parameters.clone(),
            length_size: *length_size,
            times: BinaryHeap::new(),
            packet: Vec::new(),
            fresh: true,
        })
    }

    /// Bir kareyi çözer. Hazır kare varsa ve `wanted` onu isterse renge çevrilip döner.
    fn decode(&mut self, data: &[u8], time: u64, wanted: impl Fn(u64) -> bool) -> Option<(u64, Option<Pixels>)> {
        self.packet.clear();
        if std::mem::take(&mut self.fresh) {
            self.packet.extend_from_slice(&self.parameters);
        }
        let mut rest = data;
        while let Some((length, after)) = rest.split_at_checked(self.length_size) {
            let size = length.iter().fold(0, |size, byte| size << 8 | usize::from(*byte));
            let Some((unit, next)) = after.split_at_checked(size) else { break };
            self.packet.extend_from_slice(&[0, 0, 0, 1]);
            self.packet.extend_from_slice(unit);
            rest = next;
        }
        self.times.push(Reverse(time));
        let picture = match self
            .decoder
            .decode_with_options(&self.packet, DecodeOptions::new().flush_after_decode(Flush::NoFlush))
        {
            Ok(picture) => picture?,
            Err(error) => {
                log::debug!("bozuk kare: {error}");
                return None;
            }
        };
        let Reverse(time) = self.times.pop()?;
        if !wanted(time) {
            return Some((time, None));
        }
        let (width, height) = picture.dimensions();
        let mut pixels = Pixels::new(width as u32, height as u32);
        picture.write_rgba8(pixels.make_mut_bytes());
        Some((time, Some(pixels)))
    }
}

struct Piece {
    data: Vec<u8>,
    samples: VecDeque<Sample>,
}

type Fetched = (u32, net::Result<Vec<u8>>);

/// Parçalar ayrı iş parçacığında iner; indirme sırasında görüntü takılmaz.
fn fetcher(source: VideoStream) -> (SyncSender<(u32, u64, u64)>, Receiver<Fetched>) {
    let (ask, asked) = mpsc::sync_channel::<(u32, u64, u64)>(4);
    let (give, given) = mpsc::channel();
    let run = move || {
        for (round, start, end) in asked {
            let result = net::retry(4, || net::get_range(&source.url, start, end, &source.agent));
            if give.send((round, result)).is_err() {
                return;
            }
        }
    };
    if let Err(error) = std::thread::Builder::new().name("klip-ağ".into()).spawn(run) {
        log::error!("klip indirilemiyor: {error}");
    }
    (ask, given)
}

fn play(
    source: VideoStream,
    player: &Player,
    token: u64,
    stop: &AtomicBool,
    shown: &AtomicBool,
    show: impl Fn(Pixels),
) -> Result<(), String> {
    let header = net::retry(4, || net::get_range(&source.url, 0, source.header_end, &source.agent));
    let init: Init = mp4::parse_init(&header.map_err(|error| error.to_string())?).ok_or("başlık okunamadı")?;
    let (ask, given) = fetcher(source);
    let mut pictures = Pictures::new(&init.codec)?;
    let mut pieces: VecDeque<Piece> = VecDeque::new();
    let mut ready: Option<(f64, Pixels)> = None;
    // `round`, sarmadan önce istenmiş parçaları ayırt eder.
    let (mut round, mut segment, mut waiting) = (0, 0, false);
    let mut last = f64::NEG_INFINITY;
    let mut lost = true;
    while !stop.load(Ordering::Relaxed) {
        if !shown.load(Ordering::Relaxed) {
            lost = true;
            std::thread::sleep(Duration::from_millis(150));
            continue;
        }
        let Some(position) = player.position().filter(|(playing, _)| *playing == token).map(|(_, at)| at) else {
            std::thread::sleep(Duration::from_millis(40));
            continue;
        };
        let behind = last.is_finite() && last < position - LOST && init.segment_at(position) >= segment;
        if lost || position < last - 0.4 || behind {
            pictures = Pictures::new(&init.codec)?;
            pieces.clear();
            ready = None;
            round += 1;
            segment = init.segment_at(position);
            (waiting, lost, last) = (false, false, f64::NEG_INFINITY);
        }
        if !waiting
            && pieces.len() < 2
            && let Some(next) = init.segments.get(segment)
        {
            waiting = ask.try_send((round, next.offset, next.offset + u64::from(next.size) - 1)).is_ok();
            segment += usize::from(waiting);
        }
        // Gösterecek bir şey yokken indirilen beklenir, yoksa yalnızca bakılır.
        let idle = pieces.is_empty() && ready.is_none();
        match given.recv_timeout(Duration::from_millis(if idle { 60 } else { 0 })) {
            Ok((of, result)) if of == round => {
                waiting = false;
                let data = result.map_err(|error| error.to_string())?;
                let samples = mp4::parse_segment(&init, &data).ok_or("parça okunamadı")?.into();
                pieces.push_back(Piece { data, samples });
                continue;
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err("indirme durdu".into()),
        }
        if let Some((time, picture)) = ready.take() {
            if time > position {
                let wait = (time - position).min(0.03);
                ready = Some((time, picture));
                std::thread::sleep(Duration::from_secs_f64(wait));
            } else {
                show(picture);
            }
            continue;
        }
        let Some(piece) = pieces.front_mut() else { continue };
        if let Some(sample) = piece.samples.pop_front() {
            let time = sample.decode_time.saturating_add_signed(sample.offset.into());
            let wanted = |time| init.seconds(time) >= position - LATE;
            if let Some((time, picture)) = pictures.decode(&piece.data[sample.data], time, wanted) {
                last = init.seconds(time);
                ready = picture.map(|picture| (last, picture));
            }
        }
        if piece.samples.is_empty() {
            pieces.pop_front();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_come_out_in_the_order_they_are_shown() {
        let file = include_bytes!("../tests/fixtures/clip.mp4");
        let Some(init) = mp4::parse_init(file) else { unreachable!() };
        let Ok(mut pictures) = Pictures::new(&init.codec) else { unreachable!() };
        let mut times = Vec::new();
        for segment in &init.segments {
            let data = &file[segment.offset as usize..][..segment.size as usize];
            for sample in mp4::parse_segment(&init, data).unwrap_or_default() {
                let time = sample.decode_time.saturating_add_signed(sample.offset.into());
                if let Some((time, Some(picture))) = pictures.decode(&data[sample.data], time, |_| true) {
                    assert_eq!((picture.width(), picture.height()), (320, 180));
                    times.push(init.seconds(time));
                }
            }
        }
        assert!(times.len() > 90, "{}", times.len());
        assert!(times.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn picks_what_fits_the_screen() {
        let stream = |height| VideoStream { url: String::new(), agent: String::new(), header_end: 0, height };
        let chosen =
            |heights: &[u32]| choose(&heights.iter().copied().map(stream).collect::<Vec<_>>()).map(|s| s.height);
        assert_eq!(chosen(&[144, 360, 720, 1080]), Some(720));
        assert_eq!(chosen(&[1080, 2160]), Some(1080));
        assert_eq!(chosen(&[]), None);
    }
}
