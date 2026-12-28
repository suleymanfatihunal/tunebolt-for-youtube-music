//! Spotify listesini okuma ve şarkıların YouTube Music'teki karşılığını seçme.
//!
//! Herkese açık listenin bağlantısı Spotify'ın "yerleştir" sayfasından okunur; hesap ya da anahtar istemez ama
//! en çok 100 şarkı verir. Daha uzunu için liste CSV olarak (Exportify) ya da satır satır metin olarak alınır.

use std::collections::HashSet;

use any_ascii::any_ascii;
use serde_json::Value;

use crate::net::{self, NetError};
use crate::youtube::content::QueueTrack as Track;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wanted {
    pub title: String,
    pub artist: String,
    pub seconds: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct List {
    pub name: String,
    pub songs: Vec<Wanted>,
    /// Spotify sayfası listenin yalnızca başını verdi.
    pub cut: bool,
}

/// Yerleştirme sayfasındaki en çok şarkı
const PAGE_LIMIT: usize = 100;

/// Bir Spotify listesinin, albümünün ya da şarkısının bağlantısıysa türü ve kimliği.
pub fn link(text: &str) -> Option<(&'static str, String)> {
    let text = text.trim();
    let path = text.split_once("open.spotify.com/").map(|(_, path)| path).or_else(|| text.strip_prefix("spotify:"))?;
    let mut parts = path.split(['/', ':', '?', '#']).skip_while(|part| part.starts_with("intl-") || *part == "embed");
    let kind = ["playlist", "album", "track"].into_iter().find(|kind| parts.clone().next() == Some(kind))?;
    let id = parts.nth(1)?;
    (id.len() == 22 && id.bytes().all(|byte| byte.is_ascii_alphanumeric())).then(|| (kind, id.to_owned()))
}

pub fn fetch(kind: &str, id: &str) -> net::Result<List> {
    let address = format!("{}/embed/{kind}/{id}", net::service("SPOTIFY", "https://open.spotify.com"));
    let page = net::retry(3, || net::get(&address, 8 << 20))?;
    read_page(&String::from_utf8_lossy(&page)).ok_or(NetError::Unexpected)
}

fn read_page(page: &str) -> Option<List> {
    let (_, rest) = page.split_once("id=\"__NEXT_DATA__\"")?;
    let (json, _) = rest.split_once('>')?.1.split_once("</script>")?;
    let data: Value = serde_json::from_str(json).ok()?;
    let entity = holder(&data)?;
    let text = |value: &Value, name: &str| value[name].as_str().unwrap_or_default().replace('\u{a0}', " ");
    let songs: Vec<Wanted> = entity["trackList"]
        .as_array()?
        .iter()
        .map(|track| Wanted {
            title: text(track, "title"),
            artist: text(track, "subtitle"),
            seconds: (track["duration"].as_u64().unwrap_or(0) / 1000) as u32,
        })
        .filter(|song| !song.title.is_empty())
        .collect();
    let name = [text(entity, "name"), text(entity, "title")].into_iter().find(|name| !name.is_empty());
    Some(List { name: name.unwrap_or_default(), cut: songs.len() >= PAGE_LIMIT, songs })
}

/// Şarkı listesini taşıyan nesne. Sayfanın iç düzeni değişebildiğinden yol sabit yazılmaz.
fn holder(value: &Value) -> Option<&Value> {
    match value {
        Value::Object(fields) if fields.get("trackList").is_some_and(Value::is_array) => Some(value),
        Value::Object(fields) => fields.values().find_map(holder),
        Value::Array(items) => items.iter().find_map(holder),
        _ => None,
    }
}

/// CSV dosyası ya da her satırında "Sanatçı - Şarkı" yazan metin.
pub fn read_text(text: &str) -> List {
    let rows = csv(text.trim_start_matches('\u{feff}'));
    let columns = rows.first().map(|row| Columns::find(row)).unwrap_or_default();
    let songs = if let Some(columns) = columns {
        rows.iter().skip(1).filter_map(|row| columns.read(row)).collect()
    } else {
        let line = |line: &str| {
            let line = line.trim();
            let (artist, title) = line.split_once(" - ").or(line.split_once(" – ")).unwrap_or(("", line));
            (!title.trim().is_empty()).then(|| Wanted {
                title: title.trim().into(),
                artist: artist.trim().into(),
                seconds: 0,
            })
        };
        text.lines().filter_map(line).collect()
    };
    List { songs, ..List::default() }
}

struct Columns {
    title: usize,
    artist: Option<usize>,
    length: Option<(usize, bool)>,
}

impl Columns {
    fn find(header: &[String]) -> Option<Self> {
        let place = |names: &[&str]| {
            names.iter().find_map(|name| header.iter().position(|column| column.trim().eq_ignore_ascii_case(name)))
        };
        let thousandths = place(&["Duration (ms)", "Track Duration (ms)", "duration_ms"]).map(|at| (at, true));
        let columns = Self {
            title: place(&["Track Name", "Title", "Track", "Song", "Name"])?,
            artist: place(&["Artist Name(s)", "Artist Name", "Artists", "Artist"]),
            length: thousandths.or_else(|| place(&["Duration", "Length"]).map(|at| (at, false))),
        };
        (header.len() > 1).then_some(columns)
    }

    fn read(&self, row: &[String]) -> Option<Wanted> {
        let cell = |at: usize| row.get(at).map(|cell| cell.trim()).unwrap_or_default();
        let seconds = self.length.map_or(0, |(at, thousandths)| match thousandths {
            true => cell(at).parse::<u32>().unwrap_or(0) / 1000,
            false => crate::youtube::clock(cell(at)).unwrap_or(0),
        });
        let artist = self.artist.map(cell).unwrap_or_default().replace(';', ", ");
        Some(Wanted { title: cell(self.title).into(), artist, seconds }).filter(|song| !song.title.is_empty())
    }
}

/// Tırnak içindeki virgül ve satır sonlarını bilen küçük bir CSV okuyucu.
fn csv(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or_default();
    let comma = [',', ';', '\t'].into_iter().max_by_key(|mark| first.matches(*mark).count()).unwrap_or(',');
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => {
                cell.push('"');
                letters.next();
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            letter if letter == comma && !quoted => row.push(std::mem::take(&mut cell)),
            letter => cell.push(letter),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// Bu sözcükler yalnızca birinde varsa kayıt farklıdır.
const VERSIONS: [&str; 14] = [
    "live",
    "remix",
    "acoustic",
    "instrumental",
    "karaoke",
    "cover",
    "slowed",
    "sped",
    "nightcore",
    "demo",
    "canli",
    "akustik",
    "enstrumantal",
    "orchestral",
];

/// Kaydı değiştirmeyen ekler
const PLAIN: [&str; 13] = [
    "original",
    "orijinal",
    "version",
    "versiyon",
    "official",
    "audio",
    "video",
    "music",
    "remaster",
    "remastered",
    "lyrics",
    "hd",
    "hq",
];

/// Addan bu ekler atılır; geriye bir şey kalmıyorsa ad olduğu gibi kullanılır.
fn name_words(title: &str) -> Vec<String> {
    let all = words(title);
    let kept: Vec<String> = all.iter().filter(|word| !PLAIN.contains(&word.as_str())).cloned().collect();
    if kept.is_empty() { all } else { kept }
}

fn words(text: &str) -> Vec<String> {
    let text = any_ascii(text).to_lowercase().replace('\'', "");
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(Into::into).collect()
}

/// Ayraç içindekiler ve " - Remastered 2011" gibi ekler çıkarılmış ad.
fn core_title(title: &str) -> String {
    let mut depth = 0;
    let mut core = String::new();
    for letter in title.split(" - ").next().unwrap_or(title).chars() {
        match letter {
            '(' | '[' | '（' | '【' => depth += 1,
            ')' | ']' | '）' | '】' => depth -= 1,
            letter if depth <= 0 => core.push(letter),
            _ => {}
        }
    }
    if core.trim().is_empty() { title.into() } else { core }
}

/// İki sözcük kümesinin ortaklığı, 0 ile 1 arasında.
fn overlap(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a.concat() == b.concat() {
        return 1.0;
    }
    let (first, second): (HashSet<_>, HashSet<_>) = (a.iter().collect(), b.iter().collect());
    2.0 * first.intersection(&second).count() as f32 / (first.len() + second.len()) as f32
}

/// Bulunanın aranana ne kadar uyduğu. 0,8 ve üstü kesin, 0,55 ve üstü "emin değiliz" sayılır.
pub fn score(wanted: &Wanted, found: &Track) -> f32 {
    let artists: Vec<Vec<String>> = found.artists.iter().map(|artist| words(&artist.name)).collect();
    let everyone: Vec<String> = artists.concat();
    let title = |wanted: &str, found: &str| {
        overlap(&name_words(&core_title(wanted)), &name_words(&core_title(found)))
            .max(overlap(&name_words(wanted), &name_words(found)))
    };
    // Kliplerin adı çoğu kez "Sanatçı - Şarkı" biçimindedir.
    let bare = found.title.split_once(" - ").map_or(found.title.as_str(), |(_, title)| title);
    let name = title(&wanted.title, &found.title).max(title(&wanted.title, bare));
    let asked: Vec<Vec<String>> =
        wanted.artist.split([',', '&']).map(words).filter(|artist| !artist.is_empty()).collect();
    let artist = if asked.is_empty() {
        0.6
    } else {
        let (credits, title) = (everyone.concat(), words(&found.title));
        let credited = |artist: &Vec<String>| credits.contains(&artist.concat());
        let named = |artist: &Vec<String>| artist.iter().all(|word| title.contains(word) || everyone.contains(word));
        if credited(&asked[0]) {
            1.0
        } else if asked.iter().any(credited) || named(&asked[0]) {
            0.85
        } else {
            overlap(&asked.concat(), &everyone) * 0.6
        }
    };
    let length = match wanted.seconds.abs_diff(found.duration) {
        _ if wanted.seconds == 0 || found.duration == 0 => 0.8,
        0..=3 => 1.0,
        4..=10 => 0.7,
        11..=30 => 0.3,
        _ => 0.0,
    };
    let kind = |title: &str| {
        let words = words(title);
        VERSIONS.iter().filter(|version| words.iter().any(|word| word == *version)).collect::<Vec<_>>()
    };
    let other = if kind(&wanted.title) == kind(&found.title) { 0.0 } else { 0.25 };
    if name < 0.5 || (artist < 0.3 && length < 1.0) {
        return 0.0;
    }
    (name * 0.5 + artist * 0.32 + length * 0.18 - other).max(0.0)
}

pub const SURE: f32 = 0.8;
pub const MAYBE: f32 = 0.55;

/// Adayların en uygunu ve puanı.
pub fn best(wanted: &Wanted, found: Vec<Track>) -> Option<(f32, Track)> {
    let scored = found.into_iter().map(|track| (score(wanted, &track), track));
    // Eşitlikte sitenin öne koyduğu kalır.
    scored.filter(|(score, _)| *score >= MAYBE).reduce(|best, next| if next.0 > best.0 + 0.01 { next } else { best })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::content::Credit;

    fn track(title: &str, artists: &[&str], duration: u32) -> Track {
        let credit = |name: &&str| Credit { name: (*name).into(), browse_id: None };
        Track { title: title.into(), artists: artists.iter().map(credit).collect(), duration, ..Track::default() }
    }

    fn wanted(title: &str, artist: &str, seconds: u32) -> Wanted {
        Wanted { title: title.into(), artist: artist.into(), seconds }
    }

    #[test]
    fn links_are_recognized() {
        let id = "37i9dQZF1DXcBWIGoYBM5M";
        let list = Some(("playlist", id.to_owned()));
        assert_eq!(link(&format!("https://open.spotify.com/playlist/{id}?si=abc")), list);
        assert_eq!(link(&format!(" https://open.spotify.com/intl-tr/playlist/{id}")), list);
        assert_eq!(link(&format!("spotify:playlist:{id}")), list);
        assert_eq!(link(&format!("https://open.spotify.com/embed/album/{id}")), Some(("album", id.into())));
        assert_eq!(link("https://open.spotify.com/user/ali"), None);
        assert_eq!(link("https://open.spotify.com/playlist/../../x"), None);
        assert_eq!(link("Sezen Aksu"), None);
    }

    #[test]
    fn embed_page_is_read() {
        let page = r#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":
            {"entity":{"type":"playlist","name":"Yolda","trackList":[{"uri":"spotify:track:1","title":"Lemon",
            "subtitle":"Kenshi Yonezu","duration":255000},{"title":"Duman","subtitle":"A,\u00a0B","duration":1}]}}}}}}
            </script></html>"#;
        let list = read_page(page).unwrap();
        assert_eq!(list.name, "Yolda");
        assert_eq!(list.songs, [wanted("Lemon", "Kenshi Yonezu", 255), wanted("Duman", "A, B", 0)]);
        assert!(!list.cut);
        assert_eq!(read_page("<html>giriş yapın</html>"), None);
    }

    #[test]
    fn csv_and_plain_text_are_read() {
        let text = "\u{feff}\"Track URI\",\"Track Name\",\"Artist Name(s)\",\"Track Duration (ms)\"\r\n\
            \"x\",\"Say \"\"Hi\"\", now\",\"A;B\",\"61000\"\r\n\"y\",\"\",\"C\",\"1\"\n";
        assert_eq!(read_text(text).songs, [wanted("Say \"Hi\", now", "A, B", 61)]);
        let text = "Tarkan - Kuzu Kuzu\n\nSezen Aksu – Gülümse\nLemon";
        let songs = [wanted("Kuzu Kuzu", "Tarkan", 0), wanted("Gülümse", "Sezen Aksu", 0), wanted("Lemon", "", 0)];
        assert_eq!(read_text(text).songs, songs);
    }

    #[test]
    fn the_same_recording_wins() {
        let song = wanted("Under Pressure - Remastered 2011", "Queen, David Bowie", 248);
        let found = vec![
            track("Under Pressure (Live at Wembley)", &["Queen"], 250),
            track("Under Pressure", &["Queen", "David Bowie"], 249),
            track("Under Pressure", &["Someone"], 200),
        ];
        let (score, best) = best(&song, found).unwrap();
        assert_eq!(best.duration, 249);
        assert!(score >= SURE);
    }

    #[test]
    fn spelling_and_clips_still_match() {
        assert!(score(&wanted("Gülümse", "Sezen Aksu", 220), &track("GULUMSE", &["Sezen Aksu"], 221)) >= SURE);
        assert!(score(&wanted("Dudu", "Tarkan", 275), &track("Tarkan - Dudu", &["Netd müzik"], 276)) >= SURE);
        let original = track("Dudu Orijinal Versiyon", &["Tarkan"], 279);
        let cover = track("-TARKAN- Dudu", &["Başkası"], 0);
        assert!(score(&wanted("Dudu", "Tarkan", 275), &original) > score(&wanted("Dudu", "Tarkan", 275), &cover));
        assert!(score(&wanted("Dudu", "Tarkan", 275), &track("Dudu", &["Başkası"], 180)) < MAYBE);
        assert!(score(&wanted("Dudu", "Tarkan", 275), &track("Kış Güneşi", &["Tarkan"], 275)) < MAYBE);
        assert!(score(&wanted("Dudu", "Tarkan", 275), &track("Dudu (Remix)", &["Tarkan"], 275)) < SURE);
    }
}
