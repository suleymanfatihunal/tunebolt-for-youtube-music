//! Kapağın renklerinden, yavaşça süzülen arka plan. Resim küçük boyda burada boyanır, ekranda büyütülür;
//! böylece hem ekran kartıyla hem işlemciyle çizerken aynı görünür ve az iş çıkarır.

use std::time::{Duration, Instant};

use slint::{ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer};

use super::Core;
use crate::covers::Tones;
use crate::{Now, Shell, Theme};

/// Süzülmenin bir turu
const TURN: f32 = 50.0;
/// Yeni şarkının renklerine geçiş
const BLEND: Duration = Duration::from_millis(1100);
/// Bu aralıkta en karşıt renkli kapakta bile 255'te iki basamaktan az değişim olur; daha sık boyamak yalnızca işlemciyi yorar.
const STEP: Duration = Duration::from_millis(400);
const BLEND_STEP: Duration = Duration::from_millis(60);
/// Ekrandaki kaç noktaya bir boyanmış nokta düşeceği
const COARSE: f32 = 4.0;
const MOST: f32 = 80_000.0;

#[derive(Default)]
pub struct Ambient {
    from: Option<Tones>,
    to: Option<Tones>,
    changed: Option<Instant>,
    drift: f32,
    last: Option<Instant>,
    painted: Option<Look>,
}

/// Boyanan resmi belirleyen her şey; değişmediyse yeniden boyanmaz.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    home: (u32, u32),
    player: (u32, u32),
    mini: (u32, u32),
    drift: f32,
    blend: f32,
    ground: [u8; 3],
}

/// Renklerin zemine ne kadar karışacağı: üst ve alt kenarda
#[derive(Clone, Copy)]
struct Veil(f32, f32);

/// Açık zeminde aynı renk çok daha baskın görünür.
const ON_LIGHT: f32 = 0.55;

const HOME: Veil = Veil(0.42, 0.0);
const PLAYER: Veil = Veil(0.47, 0.22);
const MINI: Veil = Veil(0.81, 0.38);

/// Bir anın arka planı: pencerenin her yerindeki renk
struct Field {
    /// Geçiş sürüyorsa önceki kapağın renkleri
    from: Option<Tones>,
    to: Tones,
    blend: f32,
    /// Resim görünenden büyüktür, içindeki pencere daire çizer.
    corner: (f32, f32),
    ground: [f32; 3],
    veil: Veil,
}

impl Field {
    fn new(from: Option<&Tones>, to: &Tones, look: &Look, veil: Veil) -> Self {
        let (sine, cosine) = (look.drift * std::f32::consts::TAU).sin_cos();
        let ground = look.ground.map(f32::from);
        let weight = if ground.iter().sum::<f32>() > 384.0 { ON_LIGHT } else { 1.0 };
        Self {
            from: from.filter(|_| look.blend < 1.0).cloned(),
            to: to.clone(),
            blend: look.blend,
            corner: ((0.15 + 0.1 * sine) / 1.3, (0.15 + 0.1 * cosine) / 1.3),
            ground,
            veil: Veil(veil.0 * weight, veil.1 * weight),
        }
    }

    /// 0 ile 1 arasındaki yerin rengi
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let (u, v) = (self.corner.0 + x / 1.3, self.corner.1 + y / 1.3);
        let mut color = self.to.at(u, v);
        if let Some(from) = &self.from {
            let old = from.at(u, v);
            color = std::array::from_fn(|i| old[i] + (color[i] - old[i]) * self.blend);
        }
        let strength = self.veil.0 + (self.veil.1 - self.veil.0) * y;
        std::array::from_fn(|i| self.ground[i] + (color[i] - self.ground[i]) * strength)
    }
}

impl Core {
    pub fn show_tones(&mut self, tones: Tones) {
        self.ambient.from = self.ambient.to.replace(tones);
        // Geçişi yürüten saat müzik dururken işlemez; renkler o zaman doğrudan gelir.
        self.ambient.changed = self.now().get_playing().then(Instant::now);
        if self.ambient.changed.is_none() {
            self.ambient.painted = None;
        }
        self.paint_ambient();
    }

    /// Sonraki boyamaya ne kadar kaldığı; resim duruyorsa `None`.
    pub fn ambient_pace(&self) -> Option<Duration> {
        self.ambient.to.as_ref()?;
        if self.ambient.changed.is_some() {
            return Some(BLEND_STEP);
        }
        let open = self.ui.global::<Shell>().get_player_open();
        (open && self.settings.motion && self.now().get_playing()).then_some(STEP)
    }

    pub fn paint_ambient(&mut self) {
        let pace = self.ambient_pace();
        let ambient = &mut self.ambient;
        let Some(to) = &ambient.to else { return };
        let passed = ambient.last.map(|last| last.elapsed());
        if let (Some(passed), Some(pace)) = (passed, pace)
            && passed + Duration::from_millis(8) < pace
        {
            return;
        }
        if pace == Some(STEP) {
            // Uzun süre çizilmediyse kaldığı yerden sürer, sıçramaz.
            ambient.drift = (ambient.drift + passed.unwrap_or(STEP).min(STEP * 2).as_secs_f32() / TURN).fract();
        }
        ambient.last = Some(Instant::now());
        let blend = match ambient.changed {
            Some(since) if self.settings.motion && since.elapsed() < BLEND => {
                since.elapsed().as_secs_f32() / BLEND.as_secs_f32()
            }
            _ => 1.0,
        };
        if blend >= 1.0 {
            ambient.changed = None;
            ambient.from = None;
        }
        let window = self.ui.window().size();
        let scale = self.ui.window().scale_factor();
        let ground = self.ui.global::<Theme>().get_bg().to_argb_u8();
        let mini = self.mini.as_ref().filter(|mini| mini.window().is_visible());
        let look = Look {
            home: fitted(window.width as f32, (560.0 * scale).min(window.height as f32)),
            player: fitted(window.width as f32, window.height as f32),
            mini: mini.map_or((0, 0), |mini| {
                let size = mini.window().size();
                fitted(size.width as f32, size.height as f32)
            }),
            drift: ambient.drift,
            blend,
            ground: [ground.red, ground.green, ground.blue],
        };
        let before = ambient.painted.replace(look);
        if before == Some(look) {
            return;
        }
        let from = ambient.from.as_ref();
        let now = self.ui.global::<Now>();
        let calm = Look { drift: 0.0, ..look };
        // Ana sayfadaki kat süzülmez; yalnızca renkler ya da boyut değişince boyanır.
        let still = |look: Look| Look { drift: 0.0, player: (0, 0), mini: (0, 0), ..look };
        if before.map(still) != Some(still(look)) {
            now.set_backdrop_home(paint(&Field::new(from, to, &calm, HOME), look.home));
        }
        if self.ui.global::<Shell>().get_player_open()
            || before.is_none()
            || blend >= 1.0 && before.is_some_and(|b| b.blend < 1.0)
            || before.is_some_and(|b| b.ground != look.ground)
        {
            now.set_backdrop(paint(&Field::new(from, to, &look, PLAYER), look.player));
        }
        if let Some(mini) = mini
            && before.map(|look| (look.mini, look.blend, look.ground)) != Some((look.mini, look.blend, look.ground))
        {
            mini.global::<Now>().set_backdrop(paint(&Field::new(from, to, &calm, MINI), look.mini));
        }
    }
}

fn fitted(width: f32, height: f32) -> (u32, u32) {
    let coarse = COARSE.max((width * height / MOST).sqrt());
    (((width / coarse) as u32).max(1), ((height / coarse) as u32).max(1))
}

fn paint(field: &Field, (width, height): (u32, u32)) -> Image {
    let mut picture = SharedPixelBuffer::<Rgb8Pixel>::new(width, height);
    let mut noise = 0x9e37_79b9_u32;
    for (y, row) in picture.make_mut_slice().chunks_exact_mut(width as usize).enumerate() {
        let down = (y as f32 + 0.5) / height as f32;
        for (x, pixel) in row.iter_mut().enumerate() {
            // Yarım basamaklık benek, geniş geçişlerde şerit görünmesini önler.
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let grain = (noise >> 24) as f32 / 256.0;
            let [r, g, b] = field.at((x as f32 + 0.5) / width as f32, down).map(|part| (part + grain) as u8);
            *pixel = Rgb8Pixel { r, g, b };
        }
    }
    Image::from_rgb8(picture)
}

#[cfg(test)]
mod tests {
    use slint::Rgba8Pixel;

    use super::*;
    use crate::covers;

    #[test]
    fn drifting_steps_are_too_small_to_see() {
        // Dört köşesi dört ayrı canlı renk olan kapak
        let mut cover = covers::Pixels::new(64, 64);
        for (index, pixel) in cover.make_mut_slice().iter_mut().enumerate() {
            let (right, low) = (index % 64 >= 32, index / 64 >= 32);
            *pixel = Rgba8Pixel::new(
                if right { 230 } else { 20 },
                if low { 210 } else { 30 },
                if right == low { 220 } else { 10 },
                255,
            );
        }
        let to = covers::mood(&cover).tones;
        let at = |step: f32| {
            let look = Look {
                home: (0, 0),
                player: (0, 0),
                mini: (0, 0),
                drift: step * STEP.as_secs_f32() / TURN,
                blend: 1.0,
                ground: [3; 3],
            };
            Field::new(None, &to, &look, PLAYER)
        };
        let largest = (0..125)
            .flat_map(|step| {
                let (one, other) = (at(step as f32), at(step as f32 + 1.0));
                (0..100).map(move |spot| {
                    let (x, y) = ((spot % 10) as f32 / 9.0, (spot / 10) as f32 / 9.0);
                    let (one, other) = (one.at(x, y), other.at(x, y));
                    (0..3).map(|i| (one[i] - other[i]).abs()).fold(0.0, f32::max)
                })
            })
            .fold(0.0, f32::max);
        assert!(largest > 0.0 && largest < 2.0, "{largest}");
    }
}
