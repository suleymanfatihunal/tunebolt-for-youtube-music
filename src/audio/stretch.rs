//! Perdeyi bozmadan hızı değiştirir: ses kısa parçalara bölünür, her parça öncekinin dalgasına en
//! iyi oturduğu yerden alınıp yumuşak geçişle eklenir.

/// Bir parçanın çıkışta tuttuğu yer, geçiş süresi ve en iyi yerin arandığı uzaklık (çerçeve, 48 kHz'de).
const HOP: usize = 1440;
const OVERLAP: usize = 576;
const SEARCH: usize = 480;
/// Benzerlik her örnekte değil, bu aralıkla ölçülür.
const COARSE: usize = 6;

pub struct Stretch {
    speed: f64,
    input: Vec<[f32; 2]>,
    /// Sıradaki parçanın girişteki yeri
    position: f64,
    /// Önceki parçanın geçişe kalan sonu
    tail: Vec<[f32; 2]>,
}

impl Stretch {
    pub fn new() -> Self {
        Self { speed: 1.0, input: Vec::new(), position: 0.0, tail: Vec::new() }
    }

    pub fn set_speed(&mut self, speed: f64) {
        if (speed - self.speed).abs() > 1e-6 {
            self.speed = speed;
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.input.clear();
        self.tail.clear();
        self.position = 0.0;
    }

    pub fn active(&self) -> bool {
        (self.speed - 1.0).abs() > 1e-3
    }

    pub fn process(&mut self, samples: &[f32], output: &mut Vec<[f32; 2]>) {
        self.input.extend_from_slice(samples.as_chunks::<2>().0);
        while self.input.len() > self.position as usize + SEARCH + HOP + OVERLAP {
            let start = self.best_start();
            for (index, old) in self.tail.iter().enumerate() {
                let new = self.input[start + index];
                let blend = (index as f32 + 0.5) / OVERLAP as f32;
                output.push([old[0] + (new[0] - old[0]) * blend, old[1] + (new[1] - old[1]) * blend]);
            }
            output.extend_from_slice(&self.input[start + self.tail.len()..start + HOP]);
            self.tail.clear();
            self.tail.extend_from_slice(&self.input[start + HOP..start + HOP + OVERLAP]);
            self.position += HOP as f64 * self.speed;
            let used = (self.position as usize).saturating_sub(SEARCH).min(self.input.len());
            self.input.drain(..used);
            self.position -= used as f64;
        }
    }

    fn best_start(&self) -> usize {
        let middle = self.position as usize;
        if self.tail.is_empty() {
            return middle;
        }
        let likeness = |start: usize| {
            let (mut product, mut energy) = (0.0f32, 1e-6f32);
            for index in (0..OVERLAP).step_by(COARSE) {
                let (old, new) = (self.tail[index], self.input[start + index]);
                let (old, new) = (old[0] + old[1], new[0] + new[1]);
                product += old * new;
                energy += new * new;
            }
            product / energy.sqrt()
        };
        let best = |candidates: &mut dyn Iterator<Item = usize>| {
            candidates.map(|start| (start, likeness(start))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(start, _)| start)
        };
        // Önce seyrek, sonra bulunan yerin çevresinde sık aranır.
        let rough = best(&mut (middle.saturating_sub(SEARCH)..=middle + SEARCH).step_by(8)).unwrap_or(middle);
        let fine = rough.saturating_sub(7)..=(rough + 7).min(middle + SEARCH);
        best(&mut fine.into_iter()).unwrap_or(rough)
    }
}
