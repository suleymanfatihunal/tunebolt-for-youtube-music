//! Kapaklar: indirme, küçültme ve bellekte sınırlı saklama. Diskte de küçük bir önbellek tutulur.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use image::imageops::FilterType;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

use crate::jobs::Pool;
use crate::net;
use crate::store::FOLDER;

/// Çözülmüş kapakların bellekte tutabileceği en çok yer.
const BUDGET: usize = 28 << 20;
const DISK_LIMIT: u64 = 80 << 20;

pub type Pixels = SharedPixelBuffer<Rgba8Pixel>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outline {
    Rounded,
    Circle,
    /// 16:9
    Wide,
    /// Kenara kadar uzanan, köşeli
    Square,
}

/// Temanın köşe yuvarlaklığı, yüzde olarak
static ROUND: AtomicU32 = AtomicU32::new(100);

/// Değiştiyse `true`.
pub fn set_round(round: f32) -> bool {
    let round = (round * 100.0) as u32;
    ROUND.swap(round, Ordering::Relaxed) != round
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub url: String,
    pub size: u32,
    pub outline: Outline,
    round: u32,
}

impl Key {
    pub fn new(url: impl Into<String>, size: u32, outline: Outline) -> Self {
        let round = match outline {
            Outline::Circle | Outline::Square => 100,
            Outline::Rounded | Outline::Wide => ROUND.load(Ordering::Relaxed),
        };
        Self { url: url.into(), size, outline, round }
    }

    fn unrounded(&self) -> Self {
        Self { round: 0, ..self.clone() }
    }
}

/// Aynı kapak her küçük boyut farkında yeniden istenmesin diye boylar basamaklıdır.
pub fn step(size: f32) -> u32 {
    const STEPS: [u32; 10] = [48, 72, 120, 180, 226, 288, 360, 544, 800, 1200];
    STEPS.into_iter().find(|step| *step as f32 >= size - 2.0).unwrap_or(1200)
}

struct Held {
    image: Image,
    bytes: usize,
    used: u64,
}

/// Yalnızca arayüzün iş parçacığında yaşar.
pub struct Covers {
    pool: Pool,
    held: HashMap<Key, Held>,
    /// Köşesi eski temaya göre yuvarlatılmış kapaklar; yenisi gelene kadar yerini tutar.
    old: HashMap<Key, Image>,
    asked: HashSet<Key>,
    bytes: usize,
    clock: u64,
}

impl Covers {
    pub fn new(pool: Pool) -> Self {
        Self { pool, held: HashMap::new(), old: HashMap::new(), asked: HashSet::new(), bytes: 0, clock: 0 }
    }

    /// Kapak hazırsa döner; değilse istenir ve gelince `arrived` çağrılır.
    pub fn get(&mut self, key: Key, arrived: fn(Key, Option<Pixels>)) -> Image {
        self.clock += 1;
        if let Some(held) = self.held.get_mut(&key) {
            held.used = self.clock;
            return held.image.clone();
        }
        if !key.url.is_empty() && self.asked.insert(key.clone()) {
            let key = key.clone();
            self.pool.ask(move || (fetch(&key), key), move |(pixels, key)| arrived(key, pixels));
        }
        self.old.get(&key.unrounded()).cloned().unwrap_or_default()
    }

    /// Temanın köşe yuvarlaklığı değişti: kapaklar yeniden hazırlanır, o sırada ekranda eskileri durur.
    pub fn reshape(&mut self) {
        let shaped = |key: &Key| matches!(key.outline, Outline::Rounded | Outline::Wide);
        self.old =
            self.held.extract_if(|key, _| shaped(key)).map(|(key, held)| (key.unrounded(), held.image)).collect();
        self.asked.retain(|key| !shaped(key));
        self.bytes = self.held.values().map(|held| held.bytes).sum();
    }

    pub fn forget_old(&mut self) {
        self.old.clear();
    }

    /// Alınamayan kapak yeniden istenebilsin diye unutulur.
    pub fn forget_failures(&mut self) {
        let held = &self.held;
        self.asked.retain(|key| held.contains_key(key));
    }

    pub fn put(&mut self, key: Key, pixels: Pixels) {
        let bytes = pixels.as_bytes().len();
        self.bytes += bytes;
        self.clock += 1;
        let held = Held { image: Image::from_rgba8(pixels), bytes, used: self.clock };
        self.held.insert(key, held);
        while self.bytes > BUDGET {
            let Some(oldest) = self.held.iter().min_by_key(|(_, held)| held.used).map(|(key, _)| key.clone()) else {
                return;
            };
            self.bytes -= self.held.remove(&oldest).map_or(0, |held| held.bytes);
            self.asked.remove(&oldest);
        }
    }
}

/// Google'ın görsel sunucusu istenen boyu adresten okur; gereğinden büyüğü indirilmez.
pub fn sized(url: &str, size: u32) -> String {
    let sized_host = url.contains("googleusercontent.com") || url.contains("ggpht.com");
    match url.rfind('=') {
        Some(at) if sized_host => format!("{}=w{size}-h{size}-l90-rj", &url[..at]),
        _ => url.to_owned(),
    }
}

/// Kapağın indirilmiş dosyası; bildirimlerde kullanılır.
pub fn file(url: &str, size: u32) -> Option<PathBuf> {
    let file = place(&sized(url, size));
    if !file.exists() {
        fetch(&Key::new(url, size, Outline::Square))?;
    }
    Some(file).filter(|file| file.exists())
}

fn place(address: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    address.hash(&mut hasher);
    folder().join(format!("{:016x}", hasher.finish()))
}

/// İstenen boya küçültülmüş, ortalanmış ve köşeleri yuvarlatılmış kapak.
pub fn fetch(key: &Key) -> Option<Pixels> {
    let address = sized(&key.url, key.size);
    let file = place(&address);
    let data = fs::read(&file).ok().or_else(|| {
        let found = net::retry(2, || net::get(&address, 8 << 20));
        let data = found.inspect_err(|error| log::debug!("kapak alınamadı ({error}): {}", file.display())).ok()?;
        if fs::create_dir_all(folder()).and_then(|()| fs::write(&file, &data)).is_err() {
            log::debug!("kapak diske yazılamadı");
        }
        Some(data)
    })?;
    decode(&data, key.size, key.outline, key.round as f32 / 100.0)
}

fn decode(data: &[u8], size: u32, outline: Outline, round: f32) -> Option<Pixels> {
    let image = image::load_from_memory(data).ok()?;
    let height = if outline == Outline::Wide { size * 9 / 16 } else { size };
    // Küçük kaynak büyütülmez, yalnızca kırpılır; büyütmeyi ekran kartı yapar.
    let scale = (image.width() as f32 / size as f32).min(image.height() as f32 / height as f32).min(1.0);
    let (width, height) = ((size as f32 * scale) as u32, (height as f32 * scale) as u32);
    let mut image = image.resize_to_fill(width.max(1), height.max(1), FilterType::Triangle).into_rgba8();
    let (width, height) = (image.width() as f32, image.height() as f32);
    let radius = match outline {
        Outline::Circle => width / 2.0,
        Outline::Square => 0.0,
        _ if size < 80 => width * 0.09 * round,
        _ => width * 0.034 * round,
    };
    round_corners(&mut image, radius);
    Some(Pixels::clone_from_slice(image.as_raw(), width as u32, height as u32))
}

fn round_corners(image: &mut image::RgbaImage, radius: f32) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let inside_x = (radius - x).max(x - (width - radius)).max(0.0);
        let inside_y = (radius - y).max(y - (height - radius)).max(0.0);
        if inside_x > 0.0 && inside_y > 0.0 {
            let cover = (radius - inside_x.hypot(inside_y) + 0.5).clamp(0.0, 1.0);
            pixel.0[3] = (f32::from(pixel.0[3]) * cover) as u8;
        }
    }
}

fn folder() -> PathBuf {
    FOLDER.join("covers")
}

/// Uzun süredir kullanılmayan kapakları diskten siler. Açılıştan sonra bir kez çalışır.
pub fn clean_disk() {
    let Ok(files) = fs::read_dir(folder()) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = files
        .flatten()
        .filter_map(|entry| {
            let data = entry.metadata().ok()?;
            Some((data.modified().ok()?, data.len(), entry.path()))
        })
        .collect();
    files.sort();
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    let old = SystemTime::now().checked_sub(Duration::from_secs(30 * 24 * 3600));
    for (time, size, path) in files {
        if total <= DISK_LIMIT && old.is_none_or(|old| time > old) {
            break;
        }
        total -= size;
        let _ = fs::remove_file(path);
    }
}

/// Kapaktan çıkarılan renkler ve arka plan için bulanık küçük resim.
#[derive(Clone)]
pub struct Mood {
    pub tones: Tones,
    pub accent: [u8; 3],
}

const SMALL: u32 = 24;
const FINE: u32 = 72;

pub fn mood(cover: &Pixels) -> Mood {
    let source = image::RgbaImage::from_raw(cover.width(), cover.height(), cover.as_bytes().to_vec());
    let source = source.unwrap_or_else(|| image::RgbaImage::new(1, 1));
    let small = image::imageops::resize(&source, SMALL, SMALL, FilterType::Triangle);
    let accent = accent(&small);
    let mut blurred = image::imageops::blur(&small, 3.2);
    for pixel in blurred.pixels_mut() {
        // Üstündeki yazılar okunsun diye koyulaştırılır, renkler solmasın diye doygunluk artar.
        let [r, g, b, _] = pixel.0.map(f32::from);
        let gray = 0.3 * r + 0.59 * g + 0.11 * b;
        let level = 105.0 / gray.max(105.0);
        pixel.0 = [r, g, b, 255.0].map(|c| ((gray + (c - gray) * 1.45) * level).clamp(0.0, 255.0) as u8);
        pixel.0[3] = 255;
    }
    // Büyütülürken basamak görünmesin.
    let smooth = image::imageops::resize(&blurred, FINE, FINE, FilterType::CatmullRom);
    let colors = smooth.pixels().map(|pixel| [pixel.0[0], pixel.0[1], pixel.0[2]].map(f32::from)).collect();
    Mood { tones: Tones(colors), accent }
}

/// Bulanıklaştırılmış kapağın renkleri, `FINE` çarpı `FINE` nokta
#[derive(Clone)]
pub struct Tones(Arc<[[f32; 3]]>);

impl Tones {
    /// 0 ile 1 arasındaki yerin rengi, komşu dört noktanın ortalaması
    pub fn at(&self, u: f32, v: f32) -> [f32; 3] {
        let last = (FINE - 1) as f32;
        let (x, y) = ((u * last).clamp(0.0, last - 0.001), (v * last).clamp(0.0, last - 0.001));
        let (column, row) = (x as usize, y as usize);
        let (dx, dy) = (x - column as f32, y - row as f32);
        let at = row * FINE as usize + column;
        let (a, b) = (self.0[at], self.0[at + 1]);
        let (c, d) = (self.0[at + FINE as usize], self.0[at + FINE as usize + 1]);
        std::array::from_fn(|i| {
            let (above, below) = (a[i] + (b[i] - a[i]) * dx, c[i] + (d[i] - c[i]) * dx);
            above + (below - above) * dy
        })
    }
}

/// En canlı renk; kapak renksizse beyaza yakın bir ton.
fn accent(small: &image::RgbaImage) -> [u8; 3] {
    let vivid = |[r, g, b, _]: [u8; 4]| {
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        u32::from(high - low) * u32::from(high)
    };
    let Some(best) = small.pixels().map(|pixel| pixel.0).max_by_key(|color| vivid(*color)) else {
        return [255; 3];
    };
    let high = f32::from(best[0].max(best[1]).max(best[2]).max(1));
    let low = f32::from(best[0].min(best[1]).min(best[2]));
    if high - low < 28.0 {
        return [236, 236, 236];
    }
    // Koyu zeminde okunacak parlaklığa getirilir.
    [best[0], best[1], best[2]].map(|c| {
        let bright = f32::from(c) * 235.0 / high;
        (bright + (235.0 - bright) * 0.18) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_google_for_the_exact_size() {
        let url = "https://lh3.googleusercontent.com/abc=w60-h60-l90-rj";
        assert_eq!(sized(url, 226), "https://lh3.googleusercontent.com/abc=w226-h226-l90-rj");
        let video = "https://i.ytimg.com/vi/x/hq720.jpg?sqp=-oay&rs=AM";
        assert_eq!(sized(video, 226), video);
    }

    #[test]
    fn covers_are_cropped_and_rounded() {
        let mut data = std::io::Cursor::new(Vec::new());
        let source = image::RgbaImage::from_pixel(400, 300, image::Rgba([10, 20, 30, 255]));
        assert!(source.write_to(&mut data, image::ImageFormat::Png).is_ok());
        let alpha = |outline| {
            let Some(cover) = decode(data.get_ref(), 120, outline, 1.0) else { unreachable!() };
            let at = |x: u32, y: u32| cover.as_slice()[(y * cover.width() + x) as usize].a;
            (cover.width(), cover.height(), at(0, 0), at(cover.width() / 2, 0), at(20, 20))
        };
        assert_eq!(alpha(Outline::Rounded), (120, 120, 0, 255, 255));
        let (width, height, corner, _, diagonal) = alpha(Outline::Circle);
        assert_eq!((width, height, corner), (120, 120, 0));
        assert!(diagonal > 0);
        assert_eq!(alpha(Outline::Wide).1, 67);
        assert_eq!((step(180.0), step(181.0), step(225.0), step(9000.0)), (180, 180, 226, 1200));
    }

    #[test]
    fn mood_follows_the_cover() {
        let red = Pixels::clone_from_slice(&[200u8, 20, 30, 255].repeat(64 * 64), 64, 64);
        let mood = mood(&red);
        assert!(mood.accent[0] > 200 && mood.accent[1] < 90);
        let gray = Pixels::clone_from_slice(&[90u8, 90, 90, 255].repeat(64 * 64), 64, 64);
        assert_eq!(super::mood(&gray).accent, [236, 236, 236]);
    }
}
