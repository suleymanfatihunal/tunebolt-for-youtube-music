//! Motorun tamamı, yerel bir sunucudan gerçek AAC akışıyla. Ses kartının yerini testin kendisi alır.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use super::*;

const TONE: &[u8] = include_bytes!("../../tests/fixtures/tone.mp4");
const RATE: u32 = 48000;

/// Aralık isteklerine yanıt verir ve onları sayar; `/dead` hep 403 döner.
fn serve(count: Arc<AtomicUsize>) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            count.fetch_add(1, Ordering::Relaxed);
            let mut buffer = [0; 2048];
            let length = stream.read(&mut buffer).unwrap_or(0);
            let head = String::from_utf8_lossy(&buffer[..length]).to_lowercase();
            let range = head.split("range: bytes=").nth(1).and_then(|rest| rest.lines().next()?.split_once('-'));
            let range = range.and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?)));
            let body = range.and_then(|(start, end)| TONE.get(start..=end)).unwrap_or_default();
            let status = if head.starts_with("get /dead") { "403 Forbidden" } else { "206 Partial Content" };
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body));
        }
    });
    Ok(address)
}

struct Speaker(Sender<Tap>);

impl Output for Speaker {
    fn open(&mut self, _: Option<&str>, make: &mut dyn FnMut(u32) -> Tap) -> Result<(), String> {
        self.0.send(make(RATE)).map_err(|error| error.to_string())
    }
    fn run(&mut self, _: bool) {}
}

struct Rig {
    player: Player,
    events: Receiver<Event>,
    taps: Receiver<Tap>,
    tap: Option<Tap>,
    url: String,
    requests: Arc<AtomicUsize>,
}

impl Rig {
    fn new() -> Self {
        let (events, inbox) = mpsc::channel();
        let (taps, opened) = mpsc::channel();
        let player = Player::with_output(
            move |event| {
                let _ = events.send(event);
            },
            |_| Box::new(Speaker(taps)),
        );
        let requests = Arc::new(AtomicUsize::new(0));
        let url = serve(Arc::clone(&requests)).unwrap_or_default();
        Self { player, events: inbox, taps: opened, tap: None, url, requests }
    }

    fn source(&self, path: &str) -> Source {
        let header_end = TONE.windows(4).position(|w| w == b"moof").unwrap_or(4) as u64 - 5;
        Source { url: format!("{}{path}", self.url), agent: "test".into(), header_end, gain: 0.0 }
    }

    /// Verilen süreyi (saniye) dinler; veri gelmedikçe bekler.
    fn listen(&mut self, seconds: f32) -> Vec<f32> {
        if self.tap.is_none() {
            self.tap = self.taps.recv_timeout(Duration::from_secs(5)).ok();
        }
        let Some(tap) = &mut self.tap else { return Vec::new() };
        let wanted = (seconds * RATE as f32) as usize;
        let mut heard = Vec::with_capacity(wanted);
        let begin = Instant::now();
        while heard.len() < wanted && begin.elapsed() < Duration::from_secs(10) {
            // Yavaş makinede halka yarım doluyken okumak sesin ortasına boşluk koyardı.
            let patience = Instant::now();
            while tap.ready() < 480 && patience.elapsed() < Duration::from_millis(300) {
                std::thread::sleep(Duration::from_millis(1));
            }
            let before = self.player.clock.gate.heard();
            let mut block = Vec::new();
            tap.fill(|_, frame| block.push(frame[0]), 480);
            block.truncate((self.player.clock.gate.heard() - before) as usize);
            if block.is_empty() {
                std::thread::sleep(Duration::from_millis(2));
            }
            heard.extend(block);
        }
        heard
    }

    fn wait(&mut self, wanted: &Event) -> bool {
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(5) {
            if self.events.recv_timeout(Duration::from_millis(20)).as_ref() == Ok(wanted) {
                return true;
            }
        }
        false
    }

    fn seconds(&self) -> f64 {
        self.player.position().map_or(-1.0, |(_, seconds)| seconds)
    }
}

/// Sıfır geçişlerinden frekans.
fn frequency(samples: &[f32]) -> f32 {
    let samples = &samples[samples.len() / 4..];
    let crossings = samples.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    crossings as f32 * RATE as f32 / samples.len() as f32
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < b * 0.02
}

#[test]
fn reads_the_stream_header() {
    let Some(init) = mp4::parse_init(TONE) else { unreachable!("başlık okunamadı") };
    assert!((init.duration() - 12.0).abs() < 0.2, "{}", init.duration());
    assert_eq!(init.segments.len(), 6);
    let last = init.segments[5];
    // Dosyanın sonunda çalınmayan bir mfra kutusu var.
    let end = TONE.windows(4).position(|w| w == b"mfra").map(|at| at as u64 - 4);
    assert_eq!(Some(last.offset + u64::from(last.size)), end);
    assert_eq!(init.segment_at(0.0), 0);
    assert_eq!(init.segment_at(5.0), 2);
    assert_eq!(init.segment_at(99.0), 5);
}

#[test]
fn plays_seeks_and_moves_to_the_next_song_without_a_gap() {
    let mut rig = Rig::new();
    rig.player.send(Command::Load { token: 1, source: rig.source("/a"), start: 0.0 });
    rig.player.send(Command::Preload { token: 2, source: rig.source("/b") });
    rig.player.send(Command::Play);
    assert!(close(frequency(&rig.listen(1.0)), 440.0));
    assert!(rig.wait(&Event::Started(1)));
    assert!((rig.seconds() - 1.0).abs() < 0.05, "{}", rig.seconds());

    rig.player.send(Command::Seek(8.0));
    std::thread::sleep(Duration::from_millis(150));
    assert!(close(frequency(&rig.listen(1.0)), 880.0));
    assert!((rig.seconds() - 9.0).abs() < 0.05, "{}", rig.seconds());

    // Kalan ~3 saniye ve ikinci şarkının başı kesintisiz gelir.
    let tail = rig.listen(3.5);
    let quiet = tail.chunks(480).filter(|c| c.iter().all(|s| s.abs() < 1e-3)).count();
    assert!(quiet <= 8, "arada {} ms sessizlik", quiet * 10);
    assert!(rig.wait(&Event::Started(2)));
    assert!((rig.seconds() - 0.5).abs() < 0.15, "{}", rig.seconds());
}

/// Sessiz geçen en uzun süre (ms).
fn longest_silence(samples: &[f32]) -> usize {
    let quiet = samples.chunks(48).map(|chunk| chunk.iter().all(|sample| sample.abs() < 1e-3));
    quiet.fold((0, 0), |(longest, now), quiet| (longest.max(now), if quiet { now + 1 } else { 0 })).0
}

#[test]
fn sound_settings_never_interrupt_the_song() {
    let mut rig = Rig::new();
    rig.player.send(Command::Load { token: 1, source: rig.source("/a"), start: 0.0 });
    rig.player.send(Command::Play);
    rig.listen(1.0);
    let requests = rig.requests.load(Ordering::Relaxed);
    for level in [0.1, 1.0, 0.4, 0.0] {
        rig.player.send(Command::Vocals(level));
        rig.player.send(Command::Equalizer(Equalizer::default()));
        rig.player.send(Command::Normalize(true));
        rig.player.send(Command::Device(None));
        let heard = rig.listen(0.3);
        assert!(longest_silence(&heard) < 5, "{level}: {} ms sessizlik", longest_silence(&heard));
    }
    assert!((rig.seconds() - 2.2).abs() < 0.05, "{}", rig.seconds());
    assert!(rig.taps.try_recv().is_err(), "kart yeniden açıldı");
    assert_eq!(rig.requests.load(Ordering::Relaxed), requests);
}

#[test]
fn what_was_downloaded_is_used_again() {
    let mut rig = Rig::new();
    rig.player.send(Command::Load { token: 1, source: rig.source("/a"), start: 0.0 });
    rig.player.send(Command::Preload { token: 2, source: rig.source("/b") });
    rig.player.send(Command::Play);
    rig.listen(1.0);
    std::thread::sleep(Duration::from_millis(200));
    let requests = rig.requests.load(Ordering::Relaxed);
    // İleri, biraz geri, hız ve aygıt değişimi: hepsi eldeki sesle sürer.
    for (wanted, tone) in [(8.0, 880.0), (7.0, 880.0), (9.3, 880.0)] {
        rig.player.send(Command::Seek(wanted));
        std::thread::sleep(Duration::from_millis(100));
        assert!(close(frequency(&rig.listen(0.5)), tone), "{wanted}");
        assert!((rig.seconds() - wanted - 0.5).abs() < 0.05, "{wanted}: {}", rig.seconds());
    }
    rig.player.send(Command::Speed(1.25, 1.25));
    std::thread::sleep(Duration::from_millis(100));
    assert!(close(frequency(&rig.listen(0.5)), 1100.0));
    rig.player.send(Command::Device(Some("öteki".into())));
    rig.tap = None;
    assert!(close(frequency(&rig.listen(0.3)), 1100.0));
    assert_eq!(rig.requests.load(Ordering::Relaxed), requests);
}

#[test]
fn what_was_not_downloaded_is_asked_for() {
    let mut rig = Rig::new();
    rig.player.send(Command::Load { token: 1, source: rig.source("/a"), start: 10.5 });
    rig.player.send(Command::Play);
    assert!(close(frequency(&rig.listen(0.5)), 880.0));
    rig.player.send(Command::Seek(1.0));
    std::thread::sleep(Duration::from_millis(200));
    assert!(close(frequency(&rig.listen(0.5)), 440.0));
    assert!((rig.seconds() - 1.5).abs() < 0.05, "{}", rig.seconds());
}

#[test]
fn a_wanted_place_is_reported_before_the_engine_gets_there() {
    let mut rig = Rig::new();
    rig.player.send(Command::Load { token: 5, source: rig.source("/a"), start: 0.0 });
    rig.player.send(Command::Play);
    rig.listen(0.5);
    for wanted in [8.0, 3.0, 9.5] {
        rig.player.send(Command::Seek(wanted));
        assert!((rig.seconds() - wanted).abs() < 0.05, "{wanted}: {}", rig.seconds());
    }
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(rig.player.clock.seeks().0, 0);
    assert!((rig.seconds() - 9.5).abs() < 0.05, "{}", rig.seconds());
}

#[test]
fn last_song_ends_and_pause_holds_the_position() {
    let mut rig = Rig::new();
    rig.player.send(Command::Load { token: 7, source: rig.source("/a"), start: 10.0 });
    rig.player.send(Command::Play);
    rig.listen(0.5);
    rig.player.send(Command::Pause);
    std::thread::sleep(Duration::from_millis(100));
    let Some(tap) = &mut rig.tap else { unreachable!() };
    for _ in 0..20 {
        tap.fill(|_, _| {}, 480);
    }
    let paused = rig.player.position();
    let Some(tap) = &mut rig.tap else { unreachable!() };
    tap.fill(|_, frame| assert_eq!(frame, [0.0; 2]), 4800);
    assert_eq!(rig.player.position(), paused);
    rig.player.send(Command::Play);
    let begin = Instant::now();
    let ended = std::iter::repeat_with(|| {
        if let Some(tap) = &mut rig.tap {
            tap.fill(|_, _| {}, 480);
        }
        rig.events.recv_timeout(Duration::from_millis(2)) == Ok(Event::Ended(7))
    });
    assert!(ended.take_while(|_| begin.elapsed() < Duration::from_secs(5)).any(|ended| ended));
}

#[test]
fn a_replacement_from_another_file_goes_on_from_the_same_place() {
    let mut rig = Rig::new();
    rig.player.send(Command::Load { token: 8, source: rig.source("/dead?clen=1"), start: 2.0 });
    rig.player.send(Command::Play);
    assert!(rig.wait(&Event::Expired(8)));
    let (one, two) = (rig.source("/a?itag=140&clen=1&lmt=5"), rig.source("/a?itag=140&clen=2&lmt=5"));
    assert!(one.same_file(&one) && !one.same_file(&two));
    rig.player.send(Command::Replace { token: 8, source: two });
    assert!(rig.listen(0.5).iter().any(|sample| sample.abs() > 0.01));
    assert!((2.0..3.0).contains(&rig.seconds()), "{}", rig.seconds());
}

#[test]
fn expired_address_is_replaced_and_playback_goes_on() {
    let mut rig = Rig::new();
    rig.player.send(Command::Load { token: 3, source: rig.source("/dead"), start: 7.0 });
    rig.player.send(Command::Play);
    assert!(rig.wait(&Event::Expired(3)));
    rig.player.send(Command::Replace { token: 3, source: rig.source("/a") });
    assert!(close(frequency(&rig.listen(1.0)), 880.0));
}

#[test]
fn speed_changes_the_clock_and_the_pitch_together() {
    let mut rig = Rig::new();
    rig.player.send(Command::Speed(1.5, 1.5));
    rig.player.send(Command::Load { token: 4, source: rig.source("/a"), start: 0.0 });
    rig.player.send(Command::Play);
    assert!(close(frequency(&rig.listen(2.0)), 660.0));
    assert!((rig.seconds() - 3.0).abs() < 0.05, "{}", rig.seconds());
}

#[test]
fn a_silently_stopped_card_is_opened_again() {
    let rig = Rig::new();
    let source = rig.source("/a");
    rig.player.send(Command::Load { token: 1, source, start: 0.0 });
    rig.player.send(Command::Play);
    assert!(rig.taps.recv_timeout(Duration::from_secs(5)).is_ok());
    assert!(rig.taps.recv_timeout(Duration::from_secs(6)).is_ok(), "kart yeniden açılmadı");
}

#[test]
fn speed_can_change_without_the_pitch_and_the_other_way() {
    let mut rig = Rig::new();
    rig.player.send(Command::Speed(1.5, 1.0));
    rig.player.send(Command::Load { token: 4, source: rig.source("/a"), start: 0.0 });
    rig.player.send(Command::Play);
    let heard = rig.listen(2.0);
    assert!(close(frequency(&heard), 440.0), "{}", frequency(&heard));
    assert!((rig.seconds() - 3.0).abs() < 0.05, "{}", rig.seconds());
    // Parçaların birleştiği yerde ses kesilmez ve sıçramaz.
    let jump = heard[4800..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    let peak = heard[4800..].iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    assert!(jump < peak * 0.09, "{jump} / {peak}");
    rig.player.send(Command::Speed(1.0, 1.25));
    std::thread::sleep(Duration::from_millis(150));
    assert!(close(frequency(&rig.listen(1.5)), 550.0));
}

#[test]
fn a_part_of_the_song_repeats() {
    let mut rig = Rig::new();
    rig.player.send(Command::Load { token: 5, source: rig.source("/a"), start: 1.0 });
    rig.player.send(Command::Loop(Some((1.0, 2.5))));
    rig.player.send(Command::Play);
    rig.listen(5.0);
    assert!((0.9..2.7).contains(&rig.seconds()), "{}", rig.seconds());
    rig.player.send(Command::Loop(None));
    std::thread::sleep(Duration::from_millis(150));
    rig.listen(2.5);
    assert!(rig.seconds() > 2.9, "{}", rig.seconds());
}
