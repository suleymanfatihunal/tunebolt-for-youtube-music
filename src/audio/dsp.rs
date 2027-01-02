//! Ses işleme: örnekleme hızı çevirme, "Sing" modu, ekolayzer ve taşma koruması.
//! Her şey 32 bit, iç içe (sol, sağ) stereo örneklerle çalışır.

use serde::{Deserialize, Serialize};

pub const BANDS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
/// Bir bandın en çok ne kadar açılıp kısılabileceği (dB).
pub const BAND_RANGE: f32 = 12.0;
/// Solistin sesi bütün aralığı bu kadar saniyede kısılır ya da açılır.
const VOCALS_FADE: f32 = 0.08;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Equalizer {
    pub enabled: bool,
    pub preamp: f32,
    pub bands: [f32; 10],
}

#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    state: [[f32; 2]; 2],
}

impl Biquad {
    fn set(&mut self, b: [f32; 3], a: [f32; 3]) {
        self.b = b.map(|value| value / a[0]);
        self.a = [a[1] / a[0], a[2] / a[0]];
    }

    /// RBJ "peaking" süzgeci
    fn peaking(&mut self, rate: f32, frequency: f32, q: f32, gain: f32) {
        let amplitude = 10f32.powf(gain / 40.0);
        let w = std::f32::consts::TAU * (frequency / rate).min(0.49);
        let alpha = w.sin() / (2.0 * q);
        let middle = -2.0 * w.cos();
        self.set(
            [1.0 + alpha * amplitude, middle, 1.0 - alpha * amplitude],
            [1.0 + alpha / amplitude, middle, 1.0 - alpha / amplitude],
        );
    }

    fn low_pass(&mut self, rate: f32, frequency: f32) {
        let w = std::f32::consts::TAU * (frequency / rate).min(0.49);
        let (alpha, cos) = (w.sin() * std::f32::consts::FRAC_1_SQRT_2, w.cos());
        self.set([(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]);
    }

    fn run(&mut self, channel: usize, input: f32) -> f32 {
        let state = &mut self.state[channel];
        let output = self.b[0] * input + state[0];
        state[0] = self.b[1] * input - self.a[0] * output + state[1];
        state[1] = self.b[2] * input - self.a[1] * output;
        output
    }
}

/// Çalma sırasında ayarlanabilen bütün etkiler.
pub struct Chain {
    rate: f32,
    filters: [Biquad; 10],
    active: [bool; 10],
    preamp: f32,
    equalizer: bool,
    vocals: f32,
    /// `vocals` buna yumuşakça varır; açıp kapatmak ya da kaydırmak "tık" sesi çıkarmaz.
    wanted_vocals: f32,
    low: Biquad,
    high: Biquad,
}

impl Chain {
    pub fn new(rate: u32) -> Self {
        let rate = rate as f32;
        let mut chain = Self {
            rate,
            filters: Default::default(),
            active: [false; 10],
            preamp: 1.0,
            equalizer: false,
            vocals: 1.0,
            wanted_vocals: 1.0,
            low: Biquad::default(),
            high: Biquad::default(),
        };
        chain.low.low_pass(rate, 160.0);
        chain.high.low_pass(rate, 7500.0);
        chain
    }

    pub fn set_equalizer(&mut self, settings: &Equalizer) {
        self.equalizer = settings.enabled;
        self.preamp = decibels(settings.preamp.clamp(-BAND_RANGE, BAND_RANGE));
        for (index, gain) in settings.bands.iter().enumerate() {
            let gain = gain.clamp(-BAND_RANGE, BAND_RANGE);
            self.active[index] = gain.abs() > 0.05;
            self.filters[index].peaking(self.rate, BANDS[index], 1.41, gain);
        }
    }

    /// 1: şarkı olduğu gibi, 0: ortadaki ses (çoğunlukla solist) en kısık.
    pub fn set_vocals(&mut self, level: f32) {
        self.wanted_vocals = level.clamp(0.0, 1.0);
    }

    pub fn process(&mut self, samples: &mut [f32], gain: f32) {
        let sing = self.vocals.min(self.wanted_vocals) < 0.999;
        let step = 1.0 / (self.rate * VOCALS_FADE);
        let gain = if self.equalizer { gain * self.preamp } else { gain };
        for frame in samples.as_chunks_mut::<2>().0 {
            if sing {
                // Solist genelde iki kanalda eşittir. Bas ve tizler kalsın diye yalnızca orta bant kısılır.
                self.vocals += (self.wanted_vocals - self.vocals).clamp(-step, step);
                let middle = (frame[0] + frame[1]) * 0.5;
                let low = self.low.run(0, middle);
                let below = self.high.run(0, middle);
                let removed = (below - low) * (1.0 - self.vocals);
                *frame = frame.map(|sample| sample - removed);
            }
            if self.equalizer {
                for (filter, _) in self.filters.iter_mut().zip(self.active).filter(|(_, active)| *active) {
                    *frame = [filter.run(0, frame[0]), filter.run(1, frame[1])];
                }
            }
            *frame = frame.map(|sample| soft_limit(sample * gain));
        }
    }
}

pub fn decibels(value: f32) -> f32 {
    10f32.powf(value / 20.0)
}

/// Yükseltilen ses çatlamasın diye tepeleri yumuşakça 1'in altında tutar.
fn soft_limit(sample: f32) -> f32 {
    const KNEE: f32 = 0.9;
    let level = sample.abs();
    if level <= KNEE {
        sample
    } else {
        sample.signum() * (KNEE + (1.0 - KNEE) * ((level - KNEE) / (1.0 - KNEE)).tanh())
    }
}

/// Bant sınırlı (pencereli sinc) örnekleme hızı çevirici. Oranla oynayarak çalma hızını da değiştirir.
pub struct Resampler {
    ratio: f64,
    kernel: Vec<f32>,
    history: Vec<[f32; 2]>,
    position: f64,
}

const TAPS: usize = 32;
const PHASES: usize = 256;

impl Resampler {
    /// `ratio`: çıkan her örnek için girişte ne kadar ilerlenir.
    pub fn new(ratio: f64) -> Self {
        let mut resampler = Self { ratio: 0.0, kernel: Vec::new(), history: vec![[0.0; 2]; TAPS / 2], position: 0.0 };
        resampler.set_ratio(ratio);
        resampler
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        if (ratio - self.ratio).abs() < 1e-9 {
            return;
        }
        self.ratio = ratio;
        let cutoff = (1.0 / ratio).min(1.0) * 0.95;
        self.kernel = (0..=PHASES)
            .flat_map(|phase| {
                let fraction = phase as f64 / PHASES as f64;
                let row: Vec<f64> = (0..TAPS)
                    .map(|tap| {
                        let x = tap as f64 - (TAPS / 2 - 1) as f64 - fraction;
                        let angle = std::f64::consts::PI * x * cutoff;
                        let sinc = if angle.abs() < 1e-9 { 1.0 } else { angle.sin() / angle };
                        let window = std::f64::consts::PI * x / (TAPS / 2) as f64;
                        sinc * (0.42 + 0.5 * window.cos() + 0.08 * (2.0 * window).cos()).max(0.0)
                    })
                    .collect();
                let sum: f64 = row.iter().sum();
                row.into_iter().map(move |value| (value / sum) as f32)
            })
            .collect();
    }

    pub fn process(&mut self, input: &[f32], output: &mut Vec<f32>) {
        if (self.ratio - 1.0).abs() < 1e-9 {
            output.extend_from_slice(input);
            return;
        }
        self.history.extend_from_slice(input.as_chunks::<2>().0);
        while self.position as usize + TAPS <= self.history.len() {
            let start = self.position as usize;
            let phase = (self.position - start as f64) * PHASES as f64;
            let (row, blend) = (phase as usize, phase.fract() as f32);
            let near = &self.kernel[row * TAPS..][..TAPS];
            let far = &self.kernel[(row + 1) * TAPS..][..TAPS];
            let mut sum = [0f32; 2];
            for ((frame, a), b) in self.history[start..start + TAPS].iter().zip(near).zip(far) {
                let weight = a + (b - a) * blend;
                sum[0] += frame[0] * weight;
                sum[1] += frame[1] * weight;
            }
            output.extend_from_slice(&sum);
            self.position += self.ratio;
        }
        let used = (self.position as usize).min(self.history.len());
        self.history.drain(..used);
        self.position -= used as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frequency: f32, rate: f32, frames: usize, right: f32) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let value = (std::f32::consts::TAU * frequency * i as f32 / rate).sin() * 0.25;
                [value, value * right]
            })
            .collect()
    }

    /// Yerleşme süresi geçtikten sonraki sol kanal düzeyi.
    fn level(samples: &[f32]) -> f32 {
        let left: Vec<f32> = samples.iter().step_by(2).skip(4000).copied().collect();
        (left.iter().map(|v| v * v).sum::<f32>() / left.len() as f32).sqrt()
    }

    #[test]
    fn resampling_keeps_pitch_and_level() {
        let input = tone(1000.0, 44100.0, 44100, 1.0);
        let mut output = Vec::new();
        let mut resampler = Resampler::new(44100.0 / 48000.0);
        for chunk in input.chunks(2048) {
            resampler.process(chunk, &mut output);
        }
        assert!((output.len() as i64 / 2 - 48000).abs() < 40, "{}", output.len());
        assert!((level(&output) / level(&input) - 1.0).abs() < 0.01);
        let crossings =
            output.chunks(2).map(|f| f[0]).collect::<Vec<_>>().windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((998..=1001).contains(&crossings), "{crossings}");
    }

    #[test]
    fn equalizer_changes_only_its_band() {
        let mut settings = Equalizer { enabled: true, ..Default::default() };
        settings.bands[5] = 6.0;
        let gain_at = |frequency: f32| {
            let mut chain = Chain::new(48000);
            chain.set_equalizer(&settings);
            let input = tone(frequency, 48000.0, 48000, 1.0);
            let mut output = input.clone();
            chain.process(&mut output, 1.0);
            20.0 * (level(&output) / level(&input)).log10()
        };
        assert!((gain_at(1000.0) - 6.0).abs() < 0.2);
        assert!(gain_at(62.0).abs() < 0.2);
    }

    #[test]
    fn sing_mode_lowers_the_centre_and_keeps_the_sides() {
        let reduced = |right: f32| {
            let mut chain = Chain::new(48000);
            chain.set_vocals(0.0);
            let input = tone(1000.0, 48000.0, 48000, right);
            let mut output = input.clone();
            chain.process(&mut output, 1.0);
            level(&output) / level(&input)
        };
        assert!(reduced(1.0) < 0.35, "{}", reduced(1.0));
        assert!((reduced(-1.0) - 1.0).abs() < 0.01);
    }

    #[test]
    fn sing_mode_comes_and_goes_without_a_click() {
        let mut chain = Chain::new(48000);
        let input = tone(1000.0, 48000.0, 48000, 1.0);
        let steepest = |samples: &[f32]| {
            let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
            left.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
        };
        for wanted in [0.0, 1.0] {
            // Süzgeçler otursun diye önce bir parça çalınır; açılış dalganın tepesine denk gelir.
            chain.process(&mut input[..24_024].to_vec(), 1.0);
            chain.set_vocals(wanted);
            let mut output = input[24_024..].to_vec();
            chain.process(&mut output, 1.0);
            assert!(steepest(&output) < steepest(&input) * 1.05, "{wanted}: {}", steepest(&output));
        }
        assert!((chain.vocals - 1.0).abs() < 1e-6);
    }

    #[test]
    fn loud_samples_never_clip() {
        let mut samples = [3.0, -3.0, 0.5, -0.5];
        Chain::new(48000).process(&mut samples, 1.0);
        assert!(samples[0] < 1.0 + 1e-6 && samples[1] > -1.0 - 1e-6);
        assert_eq!(samples[2..], [0.5, -0.5]);
    }
}
