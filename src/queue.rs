//! Çalma sırası. Arayüzden ve ağdan bağımsızdır.

use serde::{Deserialize, Serialize};

use crate::youtube::content::QueueTrack;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Sıradaki yerinden bağımsız kimlik; aynı şarkı birden çok kez bulunabilir.
    pub id: u64,
    pub track: QueueTrack,
    /// Karıştırma kapatılınca dönülecek yer.
    order: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Queue {
    entries: Vec<Entry>,
    current: usize,
    pub repeat: Repeat,
    shuffled: bool,
    last_id: u64,
    /// Sıra bitince istenecek devam.
    pub continuation: Option<String>,
}

impl Queue {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.current)
    }

    pub fn current_mut(&mut self) -> Option<&mut Entry> {
        self.entries.get_mut(self.current)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    pub fn index(&self) -> usize {
        self.current
    }

    pub fn shuffled(&self) -> bool {
        self.shuffled
    }

    fn entry(&mut self, track: QueueTrack, order: f64) -> Entry {
        self.last_id += 1;
        Entry { id: self.last_id, track, order }
    }

    /// Yeni bir sıra kurar. Yineleme seçimi kalır, karıştırma sıfırlanır.
    pub fn replace(&mut self, tracks: Vec<QueueTrack>, selected: usize) {
        self.entries.clear();
        self.shuffled = false;
        self.continuation = None;
        self.extend(tracks);
        self.current = selected.min(self.entries.len().saturating_sub(1));
    }

    /// Çalan şarkıya dokunmadan çevresini değiştirir. Şarkı, listesi gelmeden çalmaya başlar.
    pub fn surround(&mut self, tracks: Vec<QueueTrack>, selected: usize) {
        let playing = self.current().cloned();
        self.replace(tracks, selected);
        let Some(playing) = playing else { return };
        match self.entries.get_mut(self.current) {
            Some(entry) => {
                entry.id = playing.id;
                // Liste başka bir kayıtla başlıyorsa (klibin yerine şarkısı) duyulan yerinde kalır.
                if entry.track.video_id != playing.track.video_id {
                    entry.track = playing.track;
                }
            }
            None => self.entries.push(playing),
        }
    }

    pub fn extend(&mut self, tracks: Vec<QueueTrack>) {
        let start = self.entries.iter().map(|entry| entry.order).fold(0.0, f64::max);
        for (index, track) in tracks.into_iter().enumerate() {
            let entry = self.entry(track, start + 1.0 + index as f64);
            self.entries.push(entry);
        }
    }

    pub fn play_next(&mut self, track: QueueTrack) {
        let at = if self.entries.is_empty() { 0 } else { self.current + 1 };
        let base = self.current().map_or(0.0, |entry| entry.order);
        let above = self.entries.iter().map(|e| e.order).filter(|o| *o > base).fold(f64::INFINITY, f64::min);
        let order = if above.is_finite() { f64::midpoint(base, above) } else { base + 1.0 };
        let entry = self.entry(track, order);
        self.entries.insert(at, entry);
    }

    pub fn remove(&mut self, id: u64) {
        let Some(at) = self.entries.iter().position(|entry| entry.id == id) else { return };
        // Çalan şarkı sıradan çıkarılamaz; önce geçilmelidir.
        if at == self.current {
            return;
        }
        self.entries.remove(at);
        self.current -= usize::from(at < self.current);
    }

    pub fn move_to(&mut self, id: u64, to: usize) {
        let Some(from) = self.entries.iter().position(|entry| entry.id == id) else { return };
        let playing = self.current().map(|entry| entry.id);
        let entry = self.entries.remove(from);
        self.entries.insert(to.min(self.entries.len()), entry);
        self.current = self.entries.iter().position(|entry| Some(entry.id) == playing).unwrap_or(0);
        if !self.shuffled {
            for (index, entry) in self.entries.iter_mut().enumerate() {
                entry.order = index as f64;
            }
        }
    }

    pub fn clear_upcoming(&mut self) {
        self.entries.truncate(self.current + 1);
        self.continuation = None;
    }

    pub fn select(&mut self, id: u64) -> bool {
        let found = self.entries.iter().position(|entry| entry.id == id);
        self.current = found.unwrap_or(self.current);
        found.is_some()
    }

    /// Kendiliğinden ya da "sonraki" ile geçilecek şarkı.
    pub fn upcoming(&self, manual: bool) -> Option<&Entry> {
        if self.repeat == Repeat::One && !manual {
            return self.current();
        }
        self.entries.get(self.current + 1).or_else(
            || {
                if self.repeat == Repeat::Off { None } else { self.entries.first() }
            },
        )
    }

    pub fn previous(&self) -> Option<&Entry> {
        match self.current {
            0 if self.repeat == Repeat::All => self.entries.last(),
            0 => None,
            index => self.entries.get(index - 1),
        }
    }

    pub fn remaining(&self) -> usize {
        self.entries.len().saturating_sub(self.current + 1)
    }

    /// Yalnızca sırada bekleyenler karışır; kapatınca liste eski düzenine döner.
    pub fn set_shuffle(&mut self, on: bool, mut random: impl FnMut(usize) -> usize) {
        self.shuffled = on;
        if on {
            let start = (self.current + 1).min(self.entries.len());
            let upcoming = &mut self.entries[start..];
            for last in (1..upcoming.len()).rev() {
                upcoming.swap(last, random(last + 1));
            }
            return;
        }
        let playing = self.current().map(|entry| entry.id);
        self.entries.sort_by(|a, b| a.order.total_cmp(&b.order));
        self.current = self.entries.iter().position(|entry| Some(entry.id) == playing).unwrap_or(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(name: &str) -> QueueTrack {
        QueueTrack { video_id: name.into(), ..Default::default() }
    }

    fn queue(names: &str, selected: usize) -> Queue {
        let mut queue = Queue::default();
        queue.replace(names.chars().map(|name| track(&name.to_string())).collect(), selected);
        queue
    }

    fn names(queue: &Queue) -> String {
        queue.entries.iter().map(|entry| entry.track.video_id.as_str()).collect()
    }

    fn playing(queue: &Queue) -> &str {
        queue.current().map_or("", |entry| &entry.track.video_id)
    }

    #[test]
    fn shuffle_touches_only_what_is_ahead_and_can_be_undone() {
        let mut queue = queue("abcdef", 2);
        queue.set_shuffle(true, |_| 0);
        assert!(names(&queue).starts_with("abc") && names(&queue) != "abcdef");
        queue.play_next(track("x"));
        assert_eq!(&names(&queue)[..4], "abcx");
        queue.set_shuffle(false, |_| 0);
        assert_eq!((names(&queue).as_str(), playing(&queue)), ("abcxdef", "c"));
    }

    #[test]
    fn editing_keeps_the_playing_song() {
        let mut queue = queue("abcd", 1);
        let ids: Vec<u64> = queue.entries.iter().map(|entry| entry.id).collect();
        queue.move_to(ids[3], 0);
        assert_eq!((names(&queue).as_str(), playing(&queue)), ("dabc", "b"));
        queue.remove(ids[0]);
        queue.remove(ids[1]);
        assert_eq!((names(&queue).as_str(), playing(&queue)), ("dbc", "b"));
        queue.clear_upcoming();
        assert_eq!(names(&queue), "db");
    }

    #[test]
    fn repeat_decides_what_comes_next() {
        let mut queue = queue("ab", 1);
        let next = |queue: &Queue, manual| queue.upcoming(manual).map(|entry| entry.track.video_id.clone());
        assert_eq!(next(&queue, false), None);
        queue.repeat = Repeat::All;
        assert_eq!(next(&queue, false).as_deref(), Some("a"));
        queue.repeat = Repeat::One;
        assert_eq!(next(&queue, false).as_deref(), Some("b"));
        assert_eq!(next(&queue, true).as_deref(), Some("a"));
    }

    #[test]
    fn a_list_can_arrive_around_a_playing_song() {
        let mut queue = queue("b", 0);
        let id = queue.current().map(|entry| entry.id);
        queue.surround("abc".chars().map(|name| track(&name.to_string())).collect(), 1);
        assert_eq!((queue.current().map(|entry| entry.id), queue.remaining()), (id, 1));
        queue.surround("xyz".chars().map(|name| track(&name.to_string())).collect(), 0);
        assert_eq!((names(&queue).as_str(), queue.current().map(|entry| entry.id)), ("byz", id));
        queue.surround(Vec::new(), 0);
        assert_eq!(names(&queue), "b");
    }
}
