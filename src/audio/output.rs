//! Ses kartı tarafı. Kartın çağırdığı `Tap`, hazır örnekleri halka tampondan alır;
//! kilit beklemez, bellek ayırmaz.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use rtrb::Consumer;

use crate::system::{self, Pace};

/// Windows'ta ses kartının önünde hazır duran ses.
const CARD_MS: u32 = 60;
/// Kart bundan uzun süre beslenmezse ses kesilmiştir. Linux'ta PulseAudio önünde bir saniyeye yakın ses tutar.
const LATE_MS: u64 = if cfg!(windows) { CARD_MS as u64 } else { 2000 };

/// Motor ile ses kartı arasında paylaşılan durum.
#[derive(Default)]
pub struct Gate {
    playing: AtomicBool,
    volume: AtomicU32,
    /// Şimdiye kadar tüketilen çerçeve sayısı.
    consumed: AtomicU64,
    /// Bu çerçeveden öncekiler çalınmadan atılır (sarma, şarkı değişimi).
    skip_to: AtomicU64,
    /// Kartın kaç kez ses istediği; artmıyorsa aygıt sessizce durmuştur.
    calls: AtomicU64,
    /// Çalarken iki istek arasında geçen en uzun süre (ms).
    gap: AtomicU64,
}

impl Gate {
    pub fn set_playing(&self, playing: bool) {
        self.playing.store(playing, Ordering::Relaxed);
    }

    pub fn set_volume(&self, amplitude: f32) {
        self.volume.store(amplitude.to_bits(), Ordering::Relaxed);
    }

    pub fn skip_to(&self, frame: u64) {
        self.skip_to.fetch_max(frame, Ordering::Release);
    }

    pub fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }

    /// Son bakıştan beri kartın en geç beslendiği an, elindeki ses bitecek kadar uzunsa.
    pub fn take_gap(&self) -> Option<u64> {
        Some(self.gap.swap(0, Ordering::Relaxed)).filter(|gap| *gap > LATE_MS)
    }

    /// Dinleyicinin bulunduğu çerçeve.
    pub fn heard(&self) -> u64 {
        self.consumed.load(Ordering::Acquire).max(self.skip_to.load(Ordering::Acquire))
    }

    /// Yeni halkadan önce çağrılır: eskisinde atlanacak bir şey kalmamıştır.
    pub fn settle(&self) -> u64 {
        let heard = self.heard();
        self.consumed.store(heard, Ordering::Release);
        heard
    }
}

pub struct Tap {
    ring: Consumer<[f32; 2]>,
    gate: Arc<Gate>,
    gain: f32,
    step: f32,
    last: Option<Instant>,
}

impl Tap {
    pub fn new(ring: Consumer<[f32; 2]>, gate: Arc<Gate>, rate: u32) -> Self {
        // Duraklatma ve ses değişimi 15 ms'de yumuşakça olur, "tık" sesi çıkmaz.
        Self { ring, gate, gain: 0.0, step: 1.0 / (rate as f32 * 0.015), last: None }
    }

    #[cfg(test)]
    pub fn ready(&self) -> usize {
        self.ring.slots()
    }

    pub fn fill(&mut self, mut write: impl FnMut(usize, [f32; 2]), frames: usize) {
        self.gate.calls.fetch_add(1, Ordering::Relaxed);
        let mut consumed = self.gate.consumed.load(Ordering::Relaxed);
        let skip = self.gate.skip_to.load(Ordering::Acquire).saturating_sub(consumed);
        if skip > 0 {
            let count = self.ring.slots().min(skip as usize);
            if let Ok(chunk) = self.ring.read_chunk(count) {
                chunk.commit_all();
                consumed += count as u64;
            }
            self.gain = 0.0;
        }
        let playing = self.gate.playing.load(Ordering::Relaxed);
        let last = std::mem::replace(&mut self.last, playing.then(Instant::now));
        if let Some(gap) = last.filter(|_| playing).map(|last| last.elapsed().as_millis() as u64) {
            self.gate.gap.fetch_max(gap, Ordering::Relaxed);
        }
        let target = if playing { f32::from_bits(self.gate.volume.load(Ordering::Relaxed)) } else { 0.0 };
        for index in 0..frames {
            self.gain += (target - self.gain).clamp(-self.step, self.step);
            let silent = !playing && self.gain <= 0.0;
            let frame = if silent { None } else { self.ring.pop().ok() };
            consumed += u64::from(frame.is_some());
            write(index, frame.unwrap_or_default().map(|sample| sample * self.gain));
        }
        self.gate.consumed.store(consumed, Ordering::Release);
    }
}

pub trait Output {
    /// Aygıtı açar. `make`, aygıtın örnekleme hızıyla çağrılır.
    fn open(&mut self, device: Option<&str>, make: &mut dyn FnMut(u32) -> Tap) -> Result<(), String>;
    /// Duraklatılmışken ses kartı da uyur, işlemci harcanmaz.
    fn run(&mut self, running: bool);
}

pub struct SoundCard {
    stream: Option<cpal::Stream>,
    on_lost: Arc<dyn Fn() + Send + Sync>,
}

impl SoundCard {
    pub fn new(on_lost: impl Fn() + Send + Sync + 'static) -> Self {
        Self { stream: None, on_lost: Arc::new(on_lost) }
    }

    fn build<T: SizedSample + FromSample<f32>>(
        &self,
        device: &cpal::Device,
        config: cpal::StreamConfig,
        mut tap: Tap,
    ) -> Result<cpal::Stream, cpal::Error> {
        let channels = usize::from(config.channels).max(1);
        let on_lost = Arc::clone(&self.on_lost);
        let mut started = false;
        let fill = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            // Kartı besleyen iş parçacığını cpal açar; sırası ancak onun içinden değişir.
            if !std::mem::replace(&mut started, true) {
                system::set_pace(Pace::Sound);
            }
            let frames = data.len() / channels;
            let write = |index: usize, frame: [f32; 2]| {
                let output = &mut data[index * channels..][..channels];
                if channels == 1 {
                    output[0] = T::from_sample((frame[0] + frame[1]) * 0.5);
                    return;
                }
                for (channel, sample) in output.iter_mut().enumerate() {
                    *sample = T::from_sample(frame.get(channel).copied().unwrap_or(0.0));
                }
            };
            tap.fill(write, frames);
        };
        let failed = move |error: cpal::Error| match error.kind() {
            cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged => {}
            _ => {
                log::warn!("ses aygıtı: {error}");
                on_lost();
            }
        };
        device.build_output_stream(config, fill, failed, None)
    }
}

impl Output for SoundCard {
    fn open(&mut self, wanted: Option<&str>, make: &mut dyn FnMut(u32) -> Tap) -> Result<(), String> {
        self.stream = None;
        let host = cpal::default_host();
        let device = wanted
            .and_then(|id| host.device_by_id(&id.parse().ok()?))
            .or_else(|| host.default_output_device())
            .ok_or("ses aygıtı yok")?;
        let config = device.default_output_config().map_err(|error| error.to_string())?;
        let format = config.sample_format();
        let mut config = config.config();
        // Windows'un verdiği 20 ms, yoğun bir anda yetişmeyebilir.
        if cfg!(windows) {
            config.buffer_size = cpal::BufferSize::Fixed(config.sample_rate / 1000 * CARD_MS);
        }
        let tap = make(config.sample_rate);
        let stream = match format {
            SampleFormat::F32 => self.build::<f32>(&device, config, tap),
            SampleFormat::I16 => self.build::<i16>(&device, config, tap),
            SampleFormat::I24 => self.build::<cpal::I24>(&device, config, tap),
            SampleFormat::I32 => self.build::<i32>(&device, config, tap),
            SampleFormat::U8 => self.build::<u8>(&device, config, tap),
            other => return Err(format!("desteklenmeyen ses biçimi: {other}")),
        };
        self.stream = Some(stream.map_err(|error| error.to_string())?);
        Ok(())
    }

    fn run(&mut self, running: bool) {
        let Some(stream) = &self.stream else { return };
        let result = if running { stream.play() } else { stream.pause() };
        if let Err(error) = result {
            log::warn!("ses akışı: {error}");
        }
    }
}

/// Seçilebilecek çıkış aygıtları: kimlik ve görünen ad.
pub fn devices() -> Vec<(String, String)> {
    let Ok(devices) = cpal::default_host().output_devices() else { return Vec::new() };
    devices
        .filter_map(|device| Some((device.id().ok()?.to_string(), device.description().ok()?.name().to_owned())))
        .collect()
}
