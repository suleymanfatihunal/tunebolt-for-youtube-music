//! Tek şarkının akışı: parçaları sırayla ister, çözer ve ses kartının hızına çevirir.

use std::collections::VecDeque;

use symphonia_codec_aac::AacDecoder;
use symphonia_core::codecs::audio::well_known::CODEC_ID_AAC;
use symphonia_core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia_core::packet::Packet;
use symphonia_core::units::{Duration, Timestamp};

use super::Source;
use super::dsp::Resampler;
use super::mp4::{self, Codec, Init, Sample};

/// Bir istekte en çok bu kadar bayt alınır; ilk istek hızlı başlasın diye tek parçadır.
const GROUP: u64 = 400 << 10;
/// Çözülmeyi bekleyen ses bundan (saniye) azsa yenisi istenir.
const AHEAD: f64 = 25.0;
/// Çözücü, atlanan yerden önce bu kadar paket görünce doğru sese oturur.
const WARM_UP: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Init,
    /// Dizindeki parçalar: ilk ve son.
    Segments(usize, usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub part: Part,
    pub start: u64,
    pub end: u64,
}

struct Block {
    data: Vec<u8>,
    samples: Vec<Sample>,
    /// Sırası gelen paket
    next: usize,
}

pub struct Deck {
    pub token: u64,
    pub source: Source,
    init: Option<Init>,
    decoder: Option<AacDecoder>,
    resampler: Resampler,
    output_rate: u32,
    pitch: f32,
    /// Alınan parçalar. Çalınan son parça da tutulur: az geriye dönmek yeniden indirmeyi gerektirmez.
    blocks: VecDeque<Block>,
    /// `blocks` içinde çalınmakta olan
    current: usize,
    next_segment: usize,
    waiting: Option<Part>,
    /// Sarmadan önceki isteğin geç gelen yanıtını ayırt eder.
    pub generation: u64,
    /// Bu saniyeden öncesi çözülür ama çalınmaz.
    skip_until: f64,
    /// Çözülen sesin şarkıdaki yeri
    reached: f64,
    scratch: Vec<f32>,
}

impl Deck {
    pub fn new(token: u64, source: Source, start: f64, output_rate: u32, pitch: f32) -> Self {
        Self {
            token,
            source,
            init: None,
            decoder: None,
            resampler: Resampler::new(1.0),
            output_rate,
            pitch,
            blocks: VecDeque::new(),
            current: 0,
            next_segment: 0,
            waiting: None,
            generation: 0,
            skip_until: start,
            reached: start,
            scratch: Vec::new(),
        }
    }

    pub fn reached(&self) -> f64 {
        self.reached
    }

    pub fn start(&self) -> f64 {
        self.skip_until
    }

    pub fn set_pitch(&mut self, pitch: f32) {
        self.pitch = pitch;
        self.update_ratio();
    }

    fn update_ratio(&mut self) {
        if let Some(decoder) = &self.decoder {
            let rate = decoder.codec_params().sample_rate.unwrap_or(44100);
            self.resampler.set_ratio(f64::from(rate) * f64::from(self.pitch) / f64::from(self.output_rate.max(1)));
        }
    }

    pub fn seek(&mut self, seconds: f64, output_rate: u32) {
        self.output_rate = output_rate;
        self.resampler = Resampler::new(1.0);
        self.update_ratio();
        self.skip_until = seconds.max(0.0);
        if let Some(init) = &self.init {
            self.skip_until = self.skip_until.min((init.duration() - 0.1).max(0.0));
        }
        self.reached = self.skip_until;
        if let Some(decoder) = &mut self.decoder {
            decoder.reset();
        }
        if self.go_within() {
            return;
        }
        self.generation += 1;
        self.waiting = None;
        self.blocks.clear();
        self.current = 0;
        self.next_segment = self.init.as_ref().map_or(0, |init| init.segment_at(self.skip_until));
    }

    /// İstenen yer eldeki parçalardaysa oraya geçer; süren istek de geçerli kalır.
    fn go_within(&mut self) -> bool {
        let Some(init) = &self.init else { return false };
        let time = (self.skip_until * f64::from(init.timescale)).round() as u64;
        let begins = |block: &Block| block.samples.first().is_some_and(|sample| sample.decode_time <= time);
        let Some(found) = self.blocks.iter().rposition(begins) else { return false };
        if init.segments.get(self.next_segment).is_some_and(|missing| missing.start <= time) {
            return false;
        }
        for (index, block) in self.blocks.iter_mut().enumerate().skip(found) {
            let before = block.samples.partition_point(|sample| sample.decode_time <= time);
            block.next = if index == found { before.saturating_sub(1 + WARM_UP) } else { 0 };
        }
        self.current = found;
        true
    }

    /// Şimdi istenmesi gereken veri.
    pub fn request(&mut self) -> Option<Request> {
        if self.waiting.is_some() {
            return None;
        }
        let Some(init) = &self.init else {
            self.waiting = Some(Part::Init);
            return Some(Request { part: Part::Init, start: 0, end: self.source.header_end });
        };
        let first = init.segments.get(self.next_segment)?;
        if self.buffered() > AHEAD {
            return None;
        }
        let mut last = self.next_segment;
        let mut end = first.offset + u64::from(first.size);
        while self.current < self.blocks.len() {
            let Some(next) = init.segments.get(last + 1) else { break };
            if next.offset + u64::from(next.size) - first.offset > GROUP {
                break;
            }
            end = next.offset + u64::from(next.size);
            last += 1;
        }
        let part = Part::Segments(self.next_segment, last);
        self.waiting = Some(part);
        Some(Request { part, start: first.offset, end: end - 1 })
    }

    /// İstek yeni adresle yinelensin diye bekleyeni unutur.
    pub fn forget_request(&mut self) {
        self.waiting = None;
        self.generation += 1;
    }

    pub fn receive(&mut self, part: Part, data: Vec<u8>) -> Result<(), &'static str> {
        self.waiting = None;
        match part {
            Part::Init => {
                let init = mp4::parse_init(&data).ok_or("akış başlığı okunamadı")?;
                let Codec::Aac(config) = &init.codec else { return Err("akış ses değil") };
                let mut parameters = AudioCodecParameters::new();
                parameters.for_codec(CODEC_ID_AAC).with_extra_data(config.clone().into());
                let decoder = AacDecoder::try_new(&parameters, &AudioDecoderOptions::default())
                    .map_err(|_| "ses biçimi desteklenmiyor")?;
                self.decoder = Some(decoder);
                self.init = Some(init);
                let start = self.skip_until;
                self.seek(start, self.output_rate);
            }
            Part::Segments(_, last) => {
                let init = self.init.as_ref().ok_or("başlık yok")?;
                let samples = mp4::parse_segment(init, &data).ok_or("akış parçası okunamadı")?;
                self.blocks.push_back(Block { data, samples, next: 0 });
                self.next_segment = last + 1;
            }
        }
        Ok(())
    }

    fn buffered(&self) -> f64 {
        let (Some(init), Some(block)) = (&self.init, self.blocks.get(self.current)) else { return 0.0 };
        let Some(sample) = block.samples.get(block.next) else { return 0.0 };
        let end = init.segments.get(self.next_segment).map_or_else(|| init.duration(), |next| init.seconds(next.start));
        end - init.seconds(sample.decode_time)
    }

    pub fn finished(&self) -> bool {
        self.current >= self.blocks.len()
            && self.init.as_ref().is_some_and(|init| self.next_segment >= init.segments.len())
    }

    /// Sıradaki ses paketini çözer. Veri henüz gelmediyse `None`; `output` boş dönebilir.
    pub fn decode(&mut self, output: &mut Vec<f32>) -> Option<()> {
        let (init, decoder) = (self.init.as_ref()?, self.decoder.as_mut()?);
        let block = self.blocks.get_mut(self.current)?;
        let sample = block.samples.get(block.next)?;
        block.next += 1;
        let packet = Packet::new(0, Timestamp::ZERO, Duration::ZERO, &block.data[sample.data.clone()]);
        let time = init.seconds(sample.decode_time);
        self.reached = self.reached.max(time);
        self.scratch.clear();
        // Bozuk tek paket çalmayı durdurmaz.
        if let Ok(decoded) = decoder.decode(&packet) {
            decoded.copy_to_vec_interleaved(&mut self.scratch);
            if decoded.num_planes() == 1 {
                self.scratch = self.scratch.iter().flat_map(|sample| [*sample; 2]).collect();
            }
        }
        if block.next >= block.samples.len() {
            self.current += 1;
            while self.current > 1 {
                self.blocks.pop_front();
                self.current -= 1;
            }
        }
        let missing = ((self.skip_until - time) * f64::from(init.timescale)).round();
        let skip = if missing > 0.0 { (missing as usize * 2).min(self.scratch.len()) } else { 0 };
        self.resampler.process(&self.scratch[skip..], output);
        Some(())
    }
}
