//! Sözlerin çevirisi ve Latin harfli okunuşu. Okunuş bilgisayarda üretilir; yalnızca çeviri için
//! sözler Google Çeviri'ye gönderilir.

use std::borrow::Cow;

use any_ascii::any_ascii_char;
use serde_json::Value;

use crate::{
    japanese,
    net::{self, NetError, Result},
};

const SERVICE: &str = "https://translate.googleapis.com/translate_a/single";
/// Tek istekte gönderilebilecek uzunluk (karakter).
const LIMIT: usize = 4500;

/// Her satırın çevirisi. Sözler zaten istenen dildeyse `None` döner.
pub fn translate(lines: &[String], language: &str) -> Result<Option<Vec<String>>> {
    let mut translated = Vec::with_capacity(lines.len());
    for part in parts(lines) {
        let query = [("client", "gtx"), ("sl", "auto"), ("dt", "t"), ("tl", language), ("q", &part.join("\n"))];
        let answer: Value = net::retry(2, || net::get_json(&net::service("TRANSLATE", SERVICE), &query))?;
        if answer[2] == language {
            return Ok(None);
        }
        translated.extend(read(&answer, part.len()).ok_or(NetError::Unexpected)?);
    }
    Ok(Some(translated))
}

fn parts(lines: &[String]) -> Vec<&[String]> {
    let mut parts = Vec::new();
    let (mut start, mut length) = (0, 0);
    for (index, line) in lines.iter().enumerate() {
        let size = line.chars().count() + 1;
        if length + size > LIMIT && index > start {
            parts.push(&lines[start..index]);
            (start, length) = (index, 0);
        }
        length += size;
    }
    if start < lines.len() {
        parts.push(&lines[start..]);
    }
    parts
}

/// Satır sayısı tutmazsa çeviri yanlış satırların altına düşer; o zaman hiç kullanılmaz.
fn read(answer: &Value, count: usize) -> Option<Vec<String>> {
    let text: String = answer[0].as_array()?.iter().filter_map(|part| part[0].as_str()).collect();
    let lines: Vec<String> = text.split('\n').map(|line| line.trim().to_owned()).collect();
    (lines.len() == count).then_some(lines)
}

#[derive(Clone, Copy, PartialEq)]
enum Script {
    Kana,
    Han,
    Hangul,
    /// Harf harf çevrilince okunabilen alfabeler (Kiril, Yunan, Ermeni, Gürcü).
    Letters,
}

fn script(c: char) -> Option<Script> {
    match c as u32 {
        0x3040..=0x30ff => Some(Script::Kana),
        0x3400..=0x9fff | 0xf900..=0xfaff => Some(Script::Han),
        0xac00..=0xd7a3 => Some(Script::Hangul),
        0x0370..=0x058f | 0x10a0..=0x10ff => Some(Script::Letters),
        _ => None,
    }
}

/// Latin harfli okunuş. Sözler zaten Latin harfliyse ya da okunuşu bilinmeyen bir yazıdaysa `None` döner.
/// Arapça ve İbranice ünlüleri yazmadığı için harf harf çevrilmez; okunuş yanıltıcı olurdu.
pub fn romanize(lines: &[String]) -> Option<Vec<String>> {
    let found = |wanted| lines.iter().flat_map(|line| line.chars()).any(|c| script(c) == Some(wanted));
    let japanese = found(Script::Kana);
    if !japanese && ![Script::Han, Script::Hangul, Script::Letters].into_iter().any(found) {
        return None;
    }
    let read = |line: &String| {
        if !line.chars().any(|c| script(c).is_some()) {
            return String::new();
        }
        if japanese { japanese::read(line) } else { spell(line) }
    };
    Some(lines.iter().map(|line| tidy(&read(line))).collect())
}

fn spell(line: &str) -> String {
    let mut text = String::with_capacity(line.len() * 2);
    let mut before = None;
    let mut letters = line.chars().peekable();
    while let Some(c) = letters.next() {
        let syllable = Syllable::of(c);
        if let Some(syllable) = syllable {
            text.push_str(&syllable.read(before, letters.peek().copied().and_then(Syllable::of)));
        }
        before = syllable;
        match script(c) {
            Some(Script::Hangul) => {}
            // Her Çince karakter ayrı bir hecedir.
            Some(Script::Han) => {
                text.push(' ');
                text.push_str(&any_ascii_char(c).to_lowercase());
                text.push(' ');
            }
            // Yumuşatma işareti (ь) kesme imi olarak gelir, okumaya yardımı olmaz.
            Some(_) => text.push_str(any_ascii_char(c).trim_matches('\'')),
            None => text.push(c),
        }
    }
    text
}

/// Korece bir hece: baş ünsüz, ünlü ve son ünsüzün sıra numaraları.
#[derive(Clone, Copy)]
struct Syllable {
    first: usize,
    vowel: usize,
    last: usize,
}

const FIRSTS: [&str; 19] =
    ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
const VOWELS: [&str; 21] = [
    "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu",
    "ui", "i",
];
const LASTS: [&str; 28] = [
    "", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "p", "l", "m", "p", "p", "t", "t", "ng", "t",
    "t", "k", "t", "p", "t",
];
/// Ardından ünlüyle başlayan hece gelince son ünsüz ona bağlanıp yumuşar.
const LINKED: [&str; 28] = [
    "", "g", "kk", "ks", "n", "nj", "n", "d", "r", "lg", "lm", "lb", "ls", "lt", "lp", "r", "m", "b", "ps", "s", "ss",
    "ng", "j", "ch", "k", "t", "p", "",
];
const SILENT: usize = 11;
const R: usize = 5;
const H: usize = 27;

impl Syllable {
    fn of(c: char) -> Option<Self> {
        let number = (c as usize).checked_sub(0xac00).filter(|number| *number < 11172)?;
        Some(Self { first: number / 588, vowel: number % 588 / 28, last: number % 28 })
    }

    /// Güney Kore'nin resmi yazımı; komşu hecelerle değişen sesler dahil.
    fn read(self, before: Option<Self>, after: Option<Self>) -> String {
        let first = match before.map(|before| before.last) {
            // İki l yan yana: "molla", "molra" değil.
            Some(last) if self.first == R && LASTS[last] == "l" => "l",
            // Yutulan h, ardındaki ünsüzü sertleştirir: 좋다 "jota".
            Some(H) => match self.first {
                0 => "k",
                3 => "t",
                12 => "ch",
                first => FIRSTS[first],
            },
            _ => FIRSTS[self.first],
        };
        let last = match after.map(|after| after.first) {
            Some(SILENT) => LINKED[self.last],
            Some(0 | 3 | 12) if self.last == H => "",
            // n ve m önündeki ünsüz genizden söylenir: 합니다 "hamnida".
            Some(2 | 6) => match LASTS[self.last] {
                "k" => "ng",
                "t" => "n",
                "p" => "m",
                last => last,
            },
            _ => LASTS[self.last],
        };
        [first, VOWELS[self.vowel], last].concat()
    }
}

fn tidy(text: &str) -> String {
    let text: Cow<str> = text.split_whitespace().collect::<Vec<_>>().join(" ").into();
    text.replace(" ,", ",").replace(" .", ".").replace(" ?", "?").replace(" !", "!")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.split('\n').map(Into::into).collect()
    }

    fn romanized(text: &str) -> String {
        romanize(&lines(text)).unwrap_or_default().join("|")
    }

    #[test]
    fn foreign_scripts_are_spelled_in_latin_letters() {
        assert_eq!(romanized("Пусть бегут\nLa la"), "Pust begut|");
        assert_eq!(romanized("사랑해 baby"), "saranghae baby");
        assert_eq!(romanized("좋다|몰라|합니다|음악|오늘은 비가 와"), "jota|molla|hamnida|eumak|oneureun biga wa");
        assert_eq!(romanized("我爱你"), "wo ai ni");
        assert_eq!(romanized("君の名は\n夢を見る"), "kimi no na wa|yume o miru");
        assert_eq!(romanized("二人だけの恋人へ"), "futari dake no koibito e");
        assert_eq!(romanize(&lines("Gidiyorum gündüz gece")), None);
        assert_eq!(romanize(&lines("حبيبي")), None);
    }

    #[test]
    fn translation_keeps_the_lines_or_is_dropped() {
        let answer = json!([[["bir\n", "one\n"], ["\niki", "\ntwo"]], null, "en"]);
        assert_eq!(read(&answer, 3), Some(lines("bir\n\niki")));
        assert_eq!(read(&answer, 2), None);
    }

    #[test]
    fn long_lyrics_are_sent_in_parts() {
        let long = vec!["a".repeat(1000); 10];
        let sizes: Vec<usize> = parts(&long).iter().map(|part| part.len()).collect();
        assert_eq!(sizes, [4, 4, 2]);
        assert!(parts(&[]).is_empty());
    }
}
