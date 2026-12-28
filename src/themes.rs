//! Temalar. Bir tema yalnızca renk değil düzendir: oynatıcının yeri, gezinti, çalma çubuğu, köşeler, kart boyu.
//! Hazır olanlar programın içindedir; kullanıcınınkiler ve dosyadan gelenler `themes.json`'da durur.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{BarStyle, Look, NavStyle, PlayerStyle, net, store};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    pub id: String,
    pub name: String,
    pub author: String,
    /// Yoksa YouTube Music'in renkleri kullanılır, açık/koyu seçimi geçerli kalır.
    pub colors: Option<Colors>,
    /// Yoksa vurgu rengi çalan kapaktan gelir.
    pub accent: Option<Hex>,
    /// Köşelerin yuvarlaklığı: 0 keskin, 1 olağan
    pub round: f32,
    pub bar: Bar,
    pub nav: Nav,
    pub player: Player,
    /// Kart genişliği
    pub card: f32,
    /// Başlıkların kalınlığı
    pub weight: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Colors {
    #[serde(default)]
    pub light: bool,
    pub bg: Hex,
    pub side: Hex,
    pub bar: Hex,
    pub raised: Hex,
    pub ink: Hex,
}

macro_rules! choice {
    ($name:ident { $first:ident $(, $other:ident)* }, $ui:ident) => {
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum $name { #[default] $first $(, $other)* }

        impl From<$name> for $ui {
            fn from(choice: $name) -> Self {
                match choice { $name::$first => Self::$first $(, $name::$other => Self::$other)* }
            }
        }

        impl From<$ui> for $name {
            fn from(choice: $ui) -> Self {
                match choice { $ui::$first => Self::$first $(, $ui::$other => Self::$other)* }
            }
        }
    };
}

choice!(Bar { Full, Floating }, BarStyle);
choice!(Nav { Side, Top }, NavStyle);
choice!(Player { Split, Showcase, Poster, Lyrics }, PlayerStyle);

/// `#rrggbb`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Hex(pub [u8; 3]);

impl TryFrom<String> for Hex {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let digits = text.trim().trim_start_matches('#');
        let number = u32::from_str_radix(digits, 16).ok().filter(|_| digits.len() == 6);
        let [_, r, g, b] = number.ok_or("renk #rrggbb biçiminde olmalı")?.to_be_bytes();
        Ok(Self([r, g, b]))
    }
}

impl From<Hex> for String {
    fn from(Hex([r, g, b]): Hex) -> Self {
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

impl From<Hex> for slint::Color {
    fn from(Hex([r, g, b]): Hex) -> Self {
        Self::from_rgb_u8(r, g, b)
    }
}

impl From<slint::Color> for Hex {
    fn from(color: slint::Color) -> Self {
        Self([color.red(), color.green(), color.blue()])
    }
}

impl Hex {
    fn brightness(self) -> f32 {
        let [r, g, b] = self.0.map(|part| {
            let part = f32::from(part) / 255.0;
            if part <= 0.04 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// İki rengin ayırt edilebilirliği (WCAG), 1 ile 21 arasında
    pub fn contrast(self, other: Self) -> f32 {
        let (a, b) = (self.brightness(), other.brightness());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// `amount` kadar öbür renge doğru
    pub fn toward(self, other: Self, amount: f32) -> Self {
        let mix = |i: usize| f32::from(self.0[i]) + (f32::from(other.0[i]) - f32::from(self.0[i])) * amount;
        Self(std::array::from_fn(|i| mix(i).round() as u8))
    }
}

impl Hex {
    /// Zeminden ayırt edilene kadar yazı rengine yaklaşan renk
    pub fn visible_on(self, ground: Self, ink: Self) -> Self {
        let steps = (0..=10).map(|step| self.toward(ink, step as f32 / 10.0));
        steps.into_iter().find(|tone| tone.contrast(ground) >= 3.0).unwrap_or(ink)
    }
}

impl Default for Design {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            author: String::new(),
            colors: None,
            accent: None,
            round: 1.0,
            bar: Bar::Full,
            nav: Nav::Side,
            player: Player::Split,
            card: 180.0,
            weight: 700,
        }
    }
}

impl Design {
    /// Dosyadan ya da ağdan gelen temayı güvenli sınırlara çeker; okunmaz renkli olanı geri çevirir.
    fn checked(mut self) -> Option<Self> {
        let short =
            |text: &str| text.chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_owned();
        self.name = Some(short(&self.name)).filter(|name| !name.is_empty())?;
        self.author = short(&self.author);
        self.round = self.round.clamp(0.0, 2.0);
        self.card = self.card.clamp(130.0, 260.0);
        self.weight = self.weight.clamp(300, 900);
        if let Some(colors) = &self.colors {
            let grounds = [colors.bg, colors.side, colors.bar, colors.raised];
            if grounds.iter().any(|ground| ground.contrast(colors.ink) < 4.5) {
                return None;
            }
        }
        Some(self)
    }

    /// Kendi temasını yapan kullanıcı yalnızca zemini seçer; öbür tonlar ondan türer.
    pub fn colors_from(bg: Hex) -> Colors {
        let (black, white) = (Hex([0; 3]), Hex([255; 3]));
        let light = bg.contrast(black) > bg.contrast(white);
        let (ink, away) = if light { (black, white) } else { (white, black) };
        // Orta tonda bir zemin yazıya yaklaşırsa okunmaz olur; o zaman öbür yöne açılır.
        let step = |amount| {
            Some(bg.toward(ink, amount)).filter(|tone| tone.contrast(ink) >= 4.5).unwrap_or(bg.toward(away, amount))
        };
        Colors {
            light,
            bg,
            side: bg,
            bar: step(if light { 0.05 } else { 0.1 }),
            raised: step(if light { 0.02 } else { 0.15 }),
            ink,
        }
    }

    pub fn look(&self) -> Look {
        let colors = self.colors.clone().unwrap_or_else(|| Self::colors_from(Hex([3; 3])));
        Look {
            custom: self.colors.is_some(),
            light: colors.light,
            bg: colors.bg.into(),
            side: colors.side.into(),
            bar: colors.bar.into(),
            raised: colors.raised.into(),
            ink: colors.ink.into(),
            follow_cover: self.accent.is_none(),
            accent: self.accent.unwrap_or(Hex([255, 0, 51])).into(),
            round: self.round,
            bar_style: self.bar.into(),
            nav_style: self.nav.into(),
            player_style: self.player.into(),
            card: self.card,
            weight: self.weight,
        }
    }
}

/// Programla gelenler. İlki YouTube Music görünümüdür.
pub fn ready() -> Vec<Design> {
    let hex = |text: &str| Hex::try_from(text.to_owned()).unwrap_or(Hex([0; 3]));
    let colors = |light, [bg, side, bar, raised, ink]: [&str; 5]| {
        Some(Colors { light, bg: hex(bg), side: hex(side), bar: hex(bar), raised: hex(raised), ink: hex(ink) })
    };
    let design = |id: &str, name: &str| Design {
        id: id.into(),
        name: name.into(),
        author: "TuneBolt".into(),
        ..Design::default()
    };
    vec![
        design("youtube", "YouTube Music"),
        Design {
            colors: colors(false, ["#0d1017", "#0d1017", "#1c212d", "#242a38", "#f3f5fb"]),
            round: 1.7,
            bar: Bar::Floating,
            card: 190.0,
            ..design("island", "Island")
        },
        Design {
            colors: colors(false, ["#0b0a0a", "#0b0a0a", "#171514", "#23201e", "#fff7ef"]),
            round: 1.2,
            bar: Bar::Floating,
            nav: Nav::Top,
            player: Player::Showcase,
            card: 220.0,
            ..design("showcase", "Showcase")
        },
        Design {
            colors: colors(false, ["#100d0b", "#100d0b", "#1b1613", "#2a221d", "#fff4e8"]),
            accent: Some(hex("#ff6a3d")),
            round: 0.0,
            nav: Nav::Top,
            player: Player::Poster,
            card: 200.0,
            weight: 900,
            ..design("poster", "Poster")
        },
        Design {
            colors: colors(false, ["#000000", "#000000", "#0c0c0c", "#1a1a1a", "#ffffff"]),
            round: 1.0,
            player: Player::Lyrics,
            card: 150.0,
            weight: 600,
            ..design("lyrics", "Lyrics first")
        },
        Design {
            colors: colors(true, ["#faf5ec", "#f3ecdf", "#efe6d6", "#fffdf8", "#2b221b"]),
            accent: Some(hex("#c2542d")),
            round: 1.4,
            bar: Bar::Floating,
            ..design("morning", "Morning")
        },
        Design {
            colors: colors(false, ["#0c1511", "#09110d", "#15231c", "#1d3027", "#eef8f1"]),
            accent: Some(hex("#5fd08a")),
            round: 0.6,
            nav: Nav::Top,
            card: 160.0,
            ..design("forest", "Forest")
        },
    ]
}

/// Kullanıcının yaptığı ya da eklediği temalar
pub fn load_own() -> Vec<Design> {
    let own: Vec<Design> = store::load_themes();
    own.into_iter().filter_map(Design::checked).collect()
}

pub fn read_file(path: &Path) -> Option<Design> {
    let data = std::fs::read(path).ok().filter(|data| data.len() < 64 << 10)?;
    serde_json::from_slice::<Design>(&data).ok()?.checked()
}

pub fn write_file(path: &Path, design: &Design) -> std::io::Result<()> {
    let own = Design { id: String::new(), ..design.clone() };
    std::fs::write(path, serde_json::to_vec_pretty(&own)?)
}

/// Depodaki tema listesi. Yayınlanana kadar boştur; o zaman ekranda da görünmez.
pub fn fetch_shared() -> Vec<Design> {
    const LIST: &str =
        "https://raw.githubusercontent.com/suleymanfatihunal/tunebolt-for-youtube-music/main/themes.json";
    let address = net::service("THEMES", LIST);
    let shared: Vec<Design> =
        net::get(&address, 512 << 10).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default();
    shared.into_iter().take(200).filter_map(Design::checked).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_themes_are_readable_and_not_just_recolored() {
        let ready = ready();
        for design in &ready {
            assert!(design.clone().checked().is_some(), "{} okunmuyor", design.name);
        }
        let shape = |d: &Design| (d.bar, d.nav, d.player, d.round.to_bits(), d.card.to_bits());
        for (index, design) in ready.iter().enumerate() {
            assert!(ready[..index].iter().all(|other| shape(other) != shape(design)), "{} yalnızca renk", design.name);
        }
    }

    #[test]
    fn theme_files_are_checked() {
        let read = |text: &str| serde_json::from_str::<Design>(text).ok().and_then(Design::checked);
        let good = read(r##"{"name":"Gece","glass":true,"accent":"#12ab34","round":9,"player":"poster"}"##).unwrap();
        assert_eq!((good.accent, good.round, good.player), (Some(Hex([0x12, 0xab, 0x34])), 2.0, Player::Poster));
        assert!(read(r#"{"name":""}"#).is_none());
        assert!(read(r#"{"name":"x","accent":"kirmizi"}"#).is_none());
        let unreadable = r##"{"name":"x","colors":{"bg":"#101010","side":"#101010","bar":"#101010","raised":"#101010","ink":"#222222"}}"##;
        assert!(read(unreadable).is_none());
        let text = serde_json::to_string(&good).unwrap();
        assert_eq!(read(&text), Some(good));
    }

    #[test]
    fn any_ground_gives_readable_tones() {
        for tone in 0..4096_u32 {
            let bg = Hex([tone >> 8, tone >> 4 & 15, tone & 15].map(|part| part as u8 * 17));
            let own = Design { name: "x".into(), colors: Some(Design::colors_from(bg)), ..Design::default() };
            assert!(own.checked().is_some(), "{bg:?}");
        }
        let (white, black) = (Hex([255; 3]), Hex([0; 3]));
        assert_eq!(Hex([255, 0, 51]).visible_on(white, black), Hex([255, 0, 51]));
        assert!(Hex([236; 3]).visible_on(white, black).contrast(white) >= 3.0);
    }
}
