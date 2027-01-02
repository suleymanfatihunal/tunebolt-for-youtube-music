//! Çalma motoru. Kendi iş parçacığında çalışır; arayüz komut gönderir, olay ve konum alır.

mod deck;
pub mod dsp;
pub mod mp4;
mod output;
mod stretch;

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rtrb::{Producer, RingBuffer};

use crate::net::{self, NetError};
use crate::system::{self, Pace};
use deck::{Deck, Part};
use dsp::{Chain, Equalizer};
pub use output::{Gate, Output, SoundCard, Tap, devices};
use stretch::Stretch;

/// Ses kartının önünde hazır tutulan süre. Kısa olması ayarların hemen duyulmasını sağlar.
const RING_MS: u32 = 350;
/// Kart bu kadar süre hiç ses istemezse durmuş sayılır.
const CARD_SILENT: Duration = Duration::from_millis(2500);

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub url: String,
    /// Adresi hangi istemci aldıysa akış da onunla istenir.
    pub agent: String,
    /// Başlık ve dizinin son baytı.
    pub header_end: u64,
    /// Ses eşitleme için uygulanacak kazanç (dB).
    pub gain: f32,
}

impl Source {
    /// Adresler aynı dosyanın mı; dizindeki yerler ancak öyleyse geçerlidir.
    fn same_file(&self, other: &Self) -> bool {
        let field =
            |url: &str, name: &str| url.split(['?', '&']).find_map(|part| part.strip_prefix(name).map(String::from));
        let same = |name: &str| field(&self.url, name) == field(&other.url, name);
        self.header_end == other.header_end && same("itag=") && same("clen=") && same("lmt=")
    }
}

#[derive(Debug)]
pub enum Command {
    Load {
        token: u64,
        source: Source,
        start: f64,
    },
    /// Şarkı bitince ara vermeden geçilecek olan.
    Preload {
        token: u64,
        source: Source,
    },
    ClearNext,
    /// Adresin süresi doldu; aynı yerden yeni adresle sürülür.
    Replace {
        token: u64,
        source: Source,
    },
    Play,
    Pause,
    Stop,
    Seek(f64),
    Volume(f32),
    /// Hız ve perde katsayıları; ikisi aynıysa ses plak gibi hızlanır.
    Speed(f32, f32),
    /// Şarkının bu iki saniyesi arasında döner; şarkı değişince biter.
    Loop(Option<(f64, f64)>),
    Equalizer(Equalizer),
    /// 1 olağan, 0 solist en kısık.
    Vocals(f32),
    Normalize(bool),
    Device(Option<String>),
    DeviceLost,
    #[doc(hidden)]
    Fetched {
        token: u64,
        generation: u64,
        part: Part,
        result: net::Result<Vec<u8>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Bu şarkı duyulmaya başladı.
    Started(u64),
    Buffering(bool),
    /// Son şarkı bitti, arkasından gelen yok.
    Ended(u64),
    Expired(u64),
    Failed(u64, Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Network,
    Stream,
    Device,
}

/// Çıkıştaki çerçeve numarasını şarkıdaki saniyeye bağlar.
#[derive(Debug, Clone, Copy)]
struct Mark {
    frame: u64,
    token: u64,
    seconds: f64,
    /// Bir çerçevenin şarkıda kaç saniye ettiği.
    step: f64,
}

#[derive(Default)]
struct Clock {
    gate: Arc<Gate>,
    marks: Mutex<VecDeque<Mark>>,
    /// Motorun henüz uygulamadığı sarmalar: sayısı ve sonuncunun yeri.
    seeks: Mutex<(u32, f64)>,
}

/// Motorun uzaktan kumandası; kopyalanabilir.
#[derive(Clone)]
pub struct Player {
    commands: Sender<Command>,
    clock: Arc<Clock>,
}

impl Player {
    pub fn start(events: impl Fn(Event) + Send + 'static) -> Self {
        Self::with_output(events, |commands| {
            Box::new(SoundCard::new(move || {
                let _ = commands.send(Command::DeviceLost);
            }))
        })
    }

    pub fn with_output(
        events: impl Fn(Event) + Send + 'static,
        output: impl FnOnce(Sender<Command>) -> Box<dyn Output> + Send + 'static,
    ) -> Self {
        let (commands, inbox) = mpsc::channel();
        let clock = Arc::new(Clock::default());
        let player = Self { commands: commands.clone(), clock: Arc::clone(&clock) };
        let spawned = std::thread::Builder::new().name("ses".into()).spawn(move || {
            system::set_pace(Pace::High);
            let output = output(commands.clone());
            Engine::new(commands, clock, output, Box::new(events)).run(&inbox);
        });
        if let Err(error) = spawned {
            log::error!("ses motoru başlatılamadı: {error}");
        }
        player
    }

    pub fn send(&self, command: Command) {
        if let Command::Seek(seconds) = command {
            let mut seeks = self.clock.seeks();
            *seeks = (seeks.0 + 1, seconds);
        }
        let _ = self.commands.send(command);
    }

    /// Şu an duyulan şarkı ve saniyesi. Yeni istenen yer, motor oraya varmadan da bildirilir.
    pub fn position(&self) -> Option<(u64, f64)> {
        self.clock.position()
    }
}

impl Clock {
    fn marks(&self) -> std::sync::MutexGuard<'_, VecDeque<Mark>> {
        self.marks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn seeks(&self) -> std::sync::MutexGuard<'_, (u32, f64)> {
        self.seeks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn position(&self) -> Option<(u64, f64)> {
        let seeks = self.seeks();
        let heard = self.gate.heard();
        let marks = self.marks();
        let mark = marks.iter().rev().find(|mark| mark.frame <= heard).or_else(|| marks.front())?;
        if seeks.0 > 0 {
            return Some((mark.token, seeks.1));
        }
        Some((mark.token, mark.seconds + heard.saturating_sub(mark.frame) as f64 * mark.step))
    }
}

struct Engine {
    commands: Sender<Command>,
    clock: Arc<Clock>,
    output: Box<dyn Output>,
    events: Box<dyn Fn(Event) + Send>,
    ring: Option<Producer<[f32; 2]>>,
    device: Option<String>,
    rate: u32,
    chain: Chain,
    equalizer: Equalizer,
    vocals: f32,
    normalize: bool,
    speed: f32,
    pitch: f32,
    stretch: Stretch,
    looped: Option<(f64, f64)>,
    playing: bool,
    /// Ses kartı gerçekten çalışıyor mu; duraklatınca kısa bir sönmeden sonra durur.
    running: bool,
    buffering: bool,
    deck: Option<Deck>,
    next: Option<Deck>,
    /// Şimdiye kadar halkaya konan çerçeveler.
    pushed: u64,
    pending: VecDeque<[f32; 2]>,
    scratch: Vec<f32>,
    announced: Option<u64>,
    /// Kartın son ses isteği: sayacı ve zamanı.
    last_call: (u64, Instant),
}

impl Engine {
    fn new(
        commands: Sender<Command>,
        clock: Arc<Clock>,
        output: Box<dyn Output>,
        events: Box<dyn Fn(Event) + Send>,
    ) -> Self {
        clock.gate.set_volume(1.0);
        Self {
            commands,
            clock,
            output,
            events,
            ring: None,
            device: None,
            rate: 48000,
            chain: Chain::new(48000),
            equalizer: Equalizer::default(),
            vocals: 1.0,
            normalize: true,
            speed: 1.0,
            pitch: 1.0,
            stretch: Stretch::new(),
            looped: None,
            playing: false,
            running: false,
            buffering: false,
            deck: None,
            next: None,
            pushed: 0,
            pending: VecDeque::new(),
            scratch: Vec::new(),
            announced: None,
            last_call: (0, Instant::now()),
        }
    }

    fn run(mut self, inbox: &Receiver<Command>) {
        loop {
            let received = match self.wait() {
                Some(wait) => inbox.recv_timeout(wait),
                None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match received {
                Ok(command) => {
                    self.handle(command);
                    while let Ok(command) = inbox.try_recv() {
                        self.handle(command);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.watch_card();
            self.pump();
        }
    }

    /// Uyuyup uyanan ya da hatasız duran aygıt ses istemeyi keser; yeniden açılır.
    fn watch_card(&mut self) {
        if let Some(gap) = self.clock.gate.take_gap() {
            log::warn!("ses kesildi: kart {gap} ms beslenemedi");
        }
        let calls = self.clock.gate.calls();
        if !self.playing || !self.running || calls != self.last_call.0 {
            self.last_call = (calls, Instant::now());
        } else if self.last_call.1.elapsed() > CARD_SILENT {
            log::warn!("ses aygıtı durdu, yeniden açılıyor");
            self.last_call.1 = Instant::now();
            self.reopen();
        }
    }

    /// Yapılacak iş yoksa komut gelene kadar uyur.
    fn wait(&self) -> Option<Duration> {
        if self.playing && self.deck.is_some() {
            return Some(Duration::from_millis(if self.buffering { 40 } else { u64::from(RING_MS) / 3 }));
        }
        self.running.then_some(Duration::from_millis(40))
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Load { token, source, start } => {
                self.flush();
                self.next = None;
                self.announced = None;
                self.looped = None;
                self.deck = Some(Deck::new(token, source, start, self.rate, self.pitch));
                self.place_mark(token, start);
            }
            Command::Preload { token, source } => {
                self.next = Some(Deck::new(token, source, 0.0, self.rate, self.pitch));
            }
            Command::ClearNext => self.next = None,
            Command::Replace { token, source } => {
                let decks = [self.deck.as_mut(), self.next.as_mut()];
                if let Some(deck) = decks.into_iter().flatten().find(|deck| deck.token == token) {
                    if deck.source.same_file(&source) {
                        deck.source = source;
                        deck.forget_request();
                    } else {
                        // Öteki istemci başka bir kayıt verdi: elindeki dizin ona uymaz.
                        let generation = deck.generation + 1;
                        *deck = Deck::new(token, source, deck.reached(), self.rate, self.pitch);
                        deck.generation = generation;
                    }
                }
            }
            Command::Play => self.set_playing(true),
            Command::Pause => self.set_playing(false),
            Command::Stop => {
                self.set_playing(false);
                self.flush();
                self.deck = None;
                self.next = None;
                self.clock.marks().clear();
            }
            Command::Seek(seconds) => {
                self.seek(seconds);
                self.clock.seeks().0 -= 1;
            }
            Command::Volume(volume) => {
                // Kulak düzeyi logaritmik duyar; kare eğri kaydırıcıyı doğal yapar.
                self.clock.gate.set_volume(volume.clamp(0.0, 1.0).powi(2));
            }
            Command::Speed(speed, pitch) => {
                let (speed, pitch) = (speed.clamp(0.25, 3.0), pitch.clamp(0.25, 3.0));
                if (speed, pitch) == (self.speed, self.pitch) {
                    return;
                }
                (self.speed, self.pitch) = (speed, pitch);
                self.stretch.set_speed(f64::from(speed) / f64::from(pitch));
                for deck in [self.deck.as_mut(), self.next.as_mut()].into_iter().flatten() {
                    deck.set_pitch(pitch);
                }
                self.resume_here();
            }
            Command::Loop(part) => {
                self.looped = part;
                if let Some((start, end)) = part
                    && self.clock.position().is_some_and(|(_, seconds)| !(start..end).contains(&seconds))
                {
                    self.seek(start);
                }
            }
            Command::Equalizer(equalizer) => {
                self.chain.set_equalizer(&equalizer);
                self.equalizer = equalizer;
            }
            Command::Vocals(level) => {
                self.vocals = level;
                self.chain.set_vocals(level);
            }
            Command::Normalize(normalize) => self.normalize = normalize,
            Command::Device(device) => {
                if self.device != device {
                    self.device = device;
                    self.reopen();
                }
            }
            Command::DeviceLost => self.reopen(),
            Command::Fetched { token, generation, part, result } => self.receive(token, generation, part, result),
        }
    }

    fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        if playing && self.ring.is_none() && !self.open() {
            self.playing = false;
            return;
        }
        self.clock.gate.set_playing(playing);
        if playing && !self.running {
            self.output.run(true);
            self.running = true;
        }
        if !playing {
            self.set_buffering(false);
        }
    }

    fn open(&mut self) -> bool {
        let gate = Arc::clone(&self.clock.gate);
        let mut ring = None;
        let mut opened_rate = self.rate;
        let result = self.output.open(self.device.as_deref(), &mut |rate| {
            let (producer, consumer) = RingBuffer::new((rate * RING_MS / 1000) as usize);
            ring = Some(producer);
            opened_rate = rate;
            Tap::new(consumer, Arc::clone(&gate), rate)
        });
        if let Err(error) = result {
            log::error!("ses aygıtı açılamadı: {error}");
            let token = self.deck.as_ref().map_or(0, |deck| deck.token);
            (self.events)(Event::Failed(token, Failure::Device));
            return false;
        }
        self.ring = ring;
        // Önceki aygıtın halkasında kalanlar duyulmadı; sayaçlar yeni halkayla eşitlenir.
        self.pushed = self.clock.gate.settle();
        if opened_rate != self.rate {
            self.rate = opened_rate;
            self.chain = Chain::new(opened_rate);
            self.chain.set_equalizer(&self.equalizer);
            self.chain.set_vocals(self.vocals);
        }
        true
    }

    fn reopen(&mut self) {
        if self.ring.is_none() {
            return;
        }
        let place = self.clock.position();
        self.ring = None;
        self.running = false;
        if self.playing && !self.open() {
            self.playing = false;
            self.clock.gate.set_playing(false);
        }
        if let Some((token, seconds)) = place
            && self.deck.as_ref().is_some_and(|deck| deck.token == token)
        {
            self.seek(seconds);
        }
        if self.playing {
            self.output.run(true);
            self.running = true;
        }
    }

    /// Halkadaki eski sesi attırır.
    fn flush(&mut self) {
        self.pending.clear();
        self.stretch.reset();
        self.clock.gate.skip_to(self.pushed);
    }

    fn seek(&mut self, seconds: f64) {
        self.flush();
        // Sıradaki şarkı halkaya girmiş ama henüz duyulmamışsa onun içinde sarılır.
        let Some(deck) = &mut self.deck else { return };
        deck.seek(seconds, self.rate);
        let (token, start) = (deck.token, deck.start());
        if let Some(next) = &mut self.next {
            next.seek(0.0, self.rate);
        }
        self.place_mark(token, start);
    }

    /// Hız değişince halkada bekleyen ses eskimiştir; duyulan yerden yeniden hazırlanır.
    fn resume_here(&mut self) {
        if let Some((token, seconds)) = self.clock.position()
            && self.deck.as_ref().is_some_and(|deck| deck.token == token)
        {
            self.seek(seconds);
        }
    }

    fn place_mark(&mut self, token: u64, seconds: f64) {
        let mark = Mark {
            frame: self.pushed + self.pending.len() as u64,
            token,
            seconds,
            step: f64::from(self.speed) / f64::from(self.rate),
        };
        let heard = self.clock.gate.heard();
        let mut marks = self.clock.marks();
        marks.retain(|old| old.frame < mark.frame);
        while marks.len() > 1 && marks[1].frame <= heard {
            marks.pop_front();
        }
        marks.push_back(mark);
    }

    fn receive(&mut self, token: u64, generation: u64, part: Part, result: net::Result<Vec<u8>>) {
        let decks = [self.deck.as_mut(), self.next.as_mut()];
        let Some(deck) = decks.into_iter().flatten().find(|d| d.token == token && d.generation == generation) else {
            return;
        };
        let failure = match result {
            Ok(data) => match deck.receive(part, data) {
                Ok(()) => {
                    let start = deck.start();
                    // Başlangıç, şarkının süresini aşıyorsa başlık gelince düzeltilir.
                    if part == Part::Init && self.deck.as_ref().is_some_and(|deck| deck.token == token) {
                        self.place_mark(token, start);
                    }
                    return;
                }
                Err(error) => {
                    log::warn!("akış: {error}");
                    Failure::Stream
                }
            },
            Err(NetError::Status(403 | 410)) => {
                (self.events)(Event::Expired(token));
                return;
            }
            Err(NetError::Offline | NetError::Status(500..)) => Failure::Network,
            Err(_) => Failure::Stream,
        };
        if self.deck.as_ref().is_some_and(|deck| deck.token == token) {
            self.set_playing(false);
            self.deck = None;
        } else {
            self.next = None;
        }
        (self.events)(Event::Failed(token, failure));
    }

    fn pump(&mut self) {
        self.fetch();
        if self.playing {
            self.fill();
            self.fetch();
        }
        let position = self.clock.position();
        if let Some((token, _)) = position
            && self.announced != Some(token)
            && self.clock.gate.heard() < self.pushed
        {
            self.announced = Some(token);
            (self.events)(Event::Started(token));
        }
        let drained = self.clock.gate.heard() >= self.pushed && self.pending.is_empty();
        if self.playing && drained && self.deck.as_ref().is_some_and(Deck::finished) && self.next.is_none() {
            let token = self.deck.take().map_or(0, |deck| deck.token);
            self.set_playing(false);
            (self.events)(Event::Ended(token));
            return;
        }
        let starved = self.playing && drained && self.deck.is_some();
        self.set_buffering(starved);
        if !self.playing && self.running {
            // Sönme bittikten sonra kart uyutulur; `wait` bu tura en geç 40 ms sonra döner.
            std::thread::sleep(Duration::from_millis(30));
            self.output.run(false);
            self.running = false;
        }
    }

    fn set_buffering(&mut self, buffering: bool) {
        if self.buffering != buffering {
            self.buffering = buffering;
            (self.events)(Event::Buffering(buffering));
        }
    }

    fn fetch(&mut self) {
        for deck in [self.deck.as_mut(), self.next.as_mut()].into_iter().flatten() {
            let Some(request) = deck.request() else { continue };
            let (token, generation, source) = (deck.token, deck.generation, deck.source.clone());
            let commands = self.commands.clone();
            let work = move || {
                let result = net::retry(4, || {
                    let part = net::get_range(&source.url, request.start, request.end, &source.agent);
                    part.inspect_err(|error| log::info!("ses parçası gelmedi: {error}"))
                });
                let _ = commands.send(Command::Fetched { token, generation, part: request.part, result });
            };
            if let Err(error) = std::thread::Builder::new().name("akış".into()).spawn(work) {
                log::error!("akış isteği başlatılamadı: {error}");
            }
        }
    }

    /// Halkayı doldurur; şarkı bitince sıradakine boşluksuz geçer.
    fn fill(&mut self) {
        loop {
            let Some(ring) = &mut self.ring else { return };
            while !self.pending.is_empty() {
                let count = ring.slots().min(self.pending.len());
                if count == 0 {
                    return;
                }
                let Ok(chunk) = ring.write_chunk_uninit(count) else { return };
                let written = chunk.fill_from_iter(self.pending.drain(..count));
                self.pushed += written as u64;
            }
            let Some(deck) = &mut self.deck else { return };
            if let Some((start, end)) = self.looped
                && deck.reached() >= end
            {
                deck.seek(start, self.rate);
                let token = deck.token;
                self.place_mark(token, start);
                continue;
            }
            self.scratch.clear();
            if deck.decode(&mut self.scratch).is_none() {
                if deck.finished()
                    && let Some(next) = self.next.take()
                {
                    let (token, start) = (next.token, next.start());
                    self.deck = Some(next);
                    self.looped = None;
                    self.place_mark(token, start);
                    continue;
                }
                return;
            }
            let gain = if self.normalize { dsp::decibels(deck.source.gain) } else { 1.0 };
            self.chain.process(&mut self.scratch, gain);
            if self.stretch.active() {
                let mut stretched = Vec::new();
                self.stretch.process(&self.scratch, &mut stretched);
                self.pending.extend(stretched);
            } else {
                self.pending.extend(self.scratch.as_chunks::<2>().0);
            }
        }
    }
}

#[cfg(test)]
mod tests;
