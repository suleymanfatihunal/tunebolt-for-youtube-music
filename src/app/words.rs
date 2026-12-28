//! Şarkı sözleri: bulma, müzikle ilerletme, çeviri, okunuş ve zamanlama ayarı.

use std::time::Duration;

use slint::{ComponentHandle, ModelRc, VecModel};

use super::{Core, core};
use crate::lyrics::{self, Line};
use crate::net;
use crate::youtube;
use crate::youtube::content::{Lyrics, QueueTrack, Track, TrackTabs};
use crate::{App, LineData, LyricsState, Now, lang, translate};

#[derive(Default)]
pub struct Words {
    /// Sözleri istenmiş şarkı
    pub of: String,
    pub lines: Vec<Line>,
    /// Zamansız sözler
    plain: Vec<String>,
    /// Çevirilmiş satırlar; istenmediyse ya da gerekmiyorsa boş.
    meaning: Vec<String>,
    reading: Vec<String>,
    /// Kullanıcının verdiği kayma (saniye); artı değer sözleri geciktirir.
    shift: f64,
    /// Aynı şarkının arşivdeki diğer kayıtları ve gösterilenin sırası
    others: Vec<Vec<Line>>,
    shown: usize,
}

pub enum Found {
    Synced(Vec<Line>),
    Plain(Lyrics),
    Nothing,
}

const SHIFTS_KEPT: usize = 300;

pub fn connect(now: &Now) {
    now.on_shift_lyrics(|step| core(|core| core.shift_lyrics(f64::from(step))));
    now.on_toggle_meaning(|| core(Core::toggle_meaning));
    now.on_toggle_reading(|| core(Core::toggle_reading));
    now.on_other_lyrics(|| core(Core::other_lyrics));
}

pub fn show(ui: &App, meaning: bool, reading: bool) {
    let now = ui.global::<Now>();
    now.set_meaning(meaning);
    now.set_reading(reading);
}

impl Core {
    pub fn lyrics_arrived(&mut self, id: &str, found: net::Result<Found>) {
        if self.playback.words.of != id {
            return;
        }
        let shift = self.settings.lyric_shifts.iter().find(|(of, _)| of == id).map_or(0.0, |(_, shift)| *shift);
        let mut words = Words { of: id.into(), shift, ..Default::default() };
        let mut source = String::new();
        let state = match found {
            Ok(Found::Synced(lines)) => {
                words.lines = lines;
                LyricsState::Synced
            }
            Ok(Found::Plain(lyrics)) => {
                words.plain = lyrics.text.lines().map(Into::into).collect();
                source = lyrics.source.unwrap_or_default();
                LyricsState::Plain
            }
            Ok(Found::Nothing) => LyricsState::None,
            Err(error) => {
                log::warn!("sözler alınamadı: {error}");
                words.of.clear();
                LyricsState::None
            }
        };
        log::debug!("sözler: {state:?}, {} satır", words.lines.len().max(words.plain.len()));
        self.playback.words = words;
        self.now().set_lyrics_source(source.into());
        self.now().set_lyrics_state(state);
        self.enrich_lyrics();
        self.show_line(self.position());
    }

    /// Açık olan ekleri (okunuş, çeviri) hazırlar ve satırları gösterir.
    fn enrich_lyrics(&mut self) {
        let words = &mut self.playback.words;
        let texts: Vec<String> = if words.lines.is_empty() {
            words.plain.clone()
        } else {
            words.lines.iter().map(|l| l.text.clone()).collect()
        };
        words.reading = Vec::new();
        if self.settings.lyrics_reading && !texts.is_empty() {
            words.reading = translate::romanize(&texts).unwrap_or_default();
        }
        if !self.settings.lyrics_meaning {
            words.meaning = Vec::new();
        }
        let ask = self.settings.lyrics_meaning && words.meaning.is_empty() && !texts.is_empty();
        self.show_lyrics();
        if !ask {
            return;
        }
        let (of, shown) = (self.playback.words.of.clone(), self.playback.words.shown);
        let (language, _) = lang::choose(&self.settings.language);
        self.api.ask(
            move || translate::translate(&texts, language.at_google()),
            move |result| {
                core(|core| {
                    let words = &mut core.playback.words;
                    if words.of != of || words.shown != shown || !core.settings.lyrics_meaning {
                        return;
                    }
                    match result {
                        Ok(Some(lines)) => {
                            words.meaning = lines;
                            core.show_lyrics();
                        }
                        Ok(None) => {}
                        Err(error) => {
                            log::warn!("sözler çevrilemedi: {error}");
                            core.toast(lang::t("The translation couldn't be fetched"));
                        }
                    }
                });
            },
        );
    }

    fn show_lyrics(&self) {
        let words = &self.playback.words;
        let now = self.now();
        now.set_lyrics_shift(words.shift as f32);
        now.set_lines(ModelRc::new(VecModel::from(rows_of(words))));
        let extra = |lines: &[String], index: usize| {
            lines.get(index).filter(|line| !line.is_empty()).map(|line| format!("\n{line}")).unwrap_or_default()
        };
        let plain = words.plain.iter().enumerate();
        let plain = plain.map(|(at, line)| format!("{line}{}{}", extra(&words.reading, at), extra(&words.meaning, at)));
        let spaced = !words.reading.is_empty() || !words.meaning.is_empty();
        now.set_plain_lyrics(plain.collect::<Vec<_>>().join(if spaced { "\n\n" } else { "\n" }).into());
    }

    fn toggle_meaning(&mut self) {
        self.settings.lyrics_meaning ^= true;
        self.lyric_extras_changed();
    }

    fn toggle_reading(&mut self) {
        self.settings.lyrics_reading ^= true;
        self.lyric_extras_changed();
        if self.settings.lyrics_reading && self.playback.words.reading.is_empty() {
            self.toast(lang::t("These lyrics are already in Latin letters, or their reading isn't known"));
        }
    }

    fn lyric_extras_changed(&mut self) {
        self.save_settings();
        show(&self.ui, self.settings.lyrics_meaning, self.settings.lyrics_reading);
        self.enrich_lyrics();
    }

    /// Sözler erken ya da geç kalıyorsa; ayar şarkıyla birlikte hatırlanır. Sıfır adım, kaymayı kaldırır.
    fn shift_lyrics(&mut self, step: f64) {
        let words = &mut self.playback.words;
        words.shift = if step == 0.0 { 0.0 } else { ((words.shift + step) * 10.0).round() / 10.0 };
        let shifts = &mut self.settings.lyric_shifts;
        shifts.retain(|(of, _)| *of != words.of);
        if words.shift != 0.0 {
            shifts.insert(0, (words.of.clone(), words.shift));
            shifts.truncate(SHIFTS_KEPT);
        }
        self.save_settings();
        self.show_lyrics();
        self.show_line(self.position());
    }

    /// Yanlış ya da kötü zamanlanmış sözler yerine arşivdeki bir sonraki kaydı gösterir.
    fn other_lyrics(&mut self) {
        if !self.playback.words.others.is_empty() {
            return self.show_next_lyrics();
        }
        let Some(track) = self.playback.queue.current().map(|entry| entry.track.clone()) else { return };
        let Some(wanted) = wanted(&track) else { return };
        self.api.ask(
            move || lyrics::all(&wanted),
            move |found| {
                core(|core| {
                    let words = &mut core.playback.words;
                    if words.of != track.video_id {
                        return;
                    }
                    words.others = found.unwrap_or_default();
                    // Gösterilen kayıt başa alınır ki sıradaki farklı olsun.
                    words.others.retain(|lines| *lines != words.lines);
                    words.others.insert(0, words.lines.clone());
                    core.show_next_lyrics();
                });
            },
        );
    }

    fn show_next_lyrics(&mut self) {
        let words = &mut self.playback.words;
        if words.others.len() < 2 {
            return self.toast(lang::t("There are no other lyrics for this song"));
        }
        words.shown = (words.shown + 1) % words.others.len();
        let lines = words.others.get(words.shown).cloned().unwrap_or_default();
        let place = format!("{}/{}", words.shown + 1, words.others.len());
        words.meaning.clear();
        words.lines = lines;
        self.now().set_line(-1);
        self.enrich_lyrics();
        self.show_line(self.position());
        self.toast(lang::with("Lyrics {0}", &place));
    }

    pub fn lyrics_setting_changed(&mut self) {
        self.clear_lyrics();
        self.fill_tab();
    }

    pub fn show_line(&self, position: f64) {
        let words = &self.playback.words;
        let place = position - words.shift;
        let line = line_at(&words.lines, place);
        let now = self.now();
        now.set_line(line);
        let sung = usize::try_from(line).ok().and_then(|line| word_at(&words.lines, line, place));
        let (word, part) = sung.unwrap_or((-1, 0.0));
        now.set_word(word);
        now.set_sung(part);
    }

    /// Sözlerin bir sonraki değişimine kalan süre; sözcük söylenirken akıcı görünecek kadar sık.
    pub fn lyrics_pace(&self) -> Duration {
        let now = self.now();
        let singing = now.get_word() >= 0 && now.get_sung() < 1.0;
        Duration::from_millis(if singing { 33 } else { 100 })
    }
}

fn wanted(track: &QueueTrack) -> Option<Track> {
    let artist = track.artists.first().map(|artist| artist.name.clone()).unwrap_or_default();
    (track.duration > 0).then(|| Track { title: track.title.clone(), artist, duration: track.duration })
}

/// Önce müzikle ilerleyen sözler, yoksa YouTube Music'in düz metni.
pub fn find(track: &QueueTrack, tabs: Option<TrackTabs>, synced: bool) -> net::Result<Found> {
    if let Some(wanted) = wanted(track).filter(|_| synced) {
        match lyrics::synced(&wanted) {
            Ok(Some(lines)) => return Ok(Found::Synced(lines)),
            Ok(None) => {}
            Err(error) => log::warn!("zamanlı sözler alınamadı: {error}"),
        }
    }
    let tabs = tabs.map_or_else(|| youtube::track_tabs(&track.video_id), Ok)?;
    let Some(id) = tabs.lyrics else { return Ok(Found::Nothing) };
    Ok(youtube::lyrics(&id)?.map_or(Found::Nothing, Found::Plain))
}

fn line_at(lines: &[Line], position: f64) -> i32 {
    // Satır, söylenmeye başlamadan bir göz kırpımı önce yanarsa eşzamanlı görünür.
    lines.partition_point(|line| line.start <= position + 0.15) as i32 - 1
}

/// Satırda sırası gelen sözcük ve söylenen kısmı (0 ile 1 arası); satır sözcük sözcük zamanlanmamışsa yok.
fn word_at(lines: &[Line], line: usize, position: f64) -> Option<(i32, f32)> {
    let words = &lines.get(line)?.words;
    let index = words.partition_point(|word| word.start <= position).checked_sub(1)?;
    let start = words.get(index)?.start;
    // Uzun aradan önceki son sözcük araya yayılmaz.
    let last = || lines.get(line + 1).map_or(f64::INFINITY, |next| next.start).min(start + 1.5);
    let end = words.get(index + 1).map_or_else(last, |next| next.start);
    Some((index as i32, ((position - start) / (end - start).max(0.08)).clamp(0.0, 1.0) as f32))
}

fn rows_of(words: &Words) -> Vec<LineData> {
    let extra = |lines: &[String], index: usize| lines.get(index).map(String::as_str).unwrap_or_default().into();
    let rows = words.lines.iter().enumerate().map(|(index, line)| LineData {
        start: (line.start + words.shift).max(0.0) as f32,
        text: line.text.as_str().into(),
        reading: extra(&words.reading, index),
        meaning: extra(&words.meaning, index),
        words: ModelRc::new(VecModel::from_iter(line.words.iter().map(|word| word.text.as_str().into()))),
    });
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::Word;

    #[test]
    fn the_sung_line_follows_the_clock() {
        let line = |start| Line { start, ..Default::default() };
        let lines = [line(2.0), line(5.0)];
        let found: Vec<i32> = [0.0, 2.0, 4.0, 4.9, 60.0].map(|at| line_at(&lines, at)).into();
        assert_eq!(found, [-1, 0, 0, 1, 1]);
    }

    #[test]
    fn a_word_fills_until_the_next_one_starts() {
        let word = |start, text: &str| Word { start, text: text.into() };
        let line = Line { start: 1.0, text: "a b".into(), words: vec![word(1.0, "a"), word(2.0, "b")] };
        let lines = [line, Line { start: 20.0, ..Default::default() }];
        let sung = |position| word_at(&lines, 0, position);
        assert_eq!(sung(0.9), None);
        assert_eq!(sung(1.25), Some((0, 0.25)));
        assert_eq!(sung(2.75), Some((1, 0.5)));
        assert_eq!(sung(4.0), Some((1, 1.0)));
        assert_eq!(word_at(&lines, 1, 21.0), None);
    }
}
