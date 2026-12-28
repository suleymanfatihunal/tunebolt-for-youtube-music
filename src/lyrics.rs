//! Müzikle ilerleyen sözler. YouTube Music'in web sürümü satırların zamanını vermiyor;
//! zamanlar açık bir söz arşivi olan LRCLIB'den gelir. Oraya yalnızca şarkının adı, sanatçısı ve süresi gider.

use std::borrow::Cow;

use serde::Deserialize;

use crate::net::{self, NetError, Result};
use crate::youtube::content::Track;

fn api() -> Cow<'static, str> {
    net::service("LYRICS", "https://lrclib.net/api")
}

/// Süresi bundan çok farklı kayıt başka bir sürümündür (klip, konser) ve satırları kayar.
const DURATION_TOLERANCE: f64 = 2.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    /// Satırın başladığı saniye.
    pub start: f64,
    /// Yalnızca çalgı olan bölümlerde boş.
    pub text: String,
    /// Kayıtta varsa sözcüklerin başlama zamanı; yoksa boş.
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub start: f64,
    pub text: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    duration: Option<f64>,
    instrumental: bool,
    synced_lyrics: Option<String>,
}

/// Zamanlı söz bulunamazsa `None` döner.
pub fn synced(track: &Track) -> Result<Option<Vec<Line>>> {
    find(&api(), track)
}

fn find(api: &str, track: &Track) -> Result<Option<Vec<Line>>> {
    let duration = track.duration.to_string();
    let exact = [("track_name", track.title.as_str()), ("artist_name", &track.artist), ("duration", &duration)];
    if let Some(record) = fetch::<Record>(&format!("{api}/get"), &exact)? {
        if record.instrumental {
            return Ok(None);
        }
        if let Some(lines) = lines_of(&record) {
            return Ok(Some(lines));
        }
    }
    // Adı biraz farklı yazılmış ya da zamanı olan başka bir kayıt bulunabilir.
    let loose = [("track_name", plain_title(&track.title)), ("artist_name", &track.artist)];
    let records = fetch::<Vec<Record>>(&format!("{api}/search"), &loose)?.unwrap_or_default();
    Ok(best(&records, f64::from(track.duration)))
}

/// Şarkının arşivdeki bütün zamanlı kayıtları, süresi en yakın olandan başlayarak.
pub fn all(track: &Track) -> Result<Vec<Vec<Line>>> {
    let query = [("track_name", plain_title(&track.title)), ("artist_name", &track.artist)];
    let mut records = fetch::<Vec<Record>>(&format!("{}/search", api()), &query)?.unwrap_or_default();
    let duration = f64::from(track.duration);
    let distance = |record: &Record| record.duration.map_or(f64::INFINITY, |found| (found - duration).abs());
    records.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
    let mut found: Vec<Vec<Line>> = Vec::new();
    for lines in records.iter().filter_map(lines_of) {
        if !found.contains(&lines) {
            found.push(lines);
        }
    }
    Ok(found)
}

/// Kayıt yoksa `None` döner.
fn fetch<T: serde::de::DeserializeOwned>(url: &str, query: &[(&str, &str)]) -> Result<Option<T>> {
    match net::get_json(url, query) {
        Err(NetError::Status(404)) => Ok(None),
        result => result.map(Some),
    }
}

fn best(records: &[Record], duration: f64) -> Option<Vec<Line>> {
    let distance = |record: &Record| record.duration.map_or(f64::INFINITY, |found| (found - duration).abs());
    let mut close: Vec<&Record> = records.iter().filter(|record| distance(record) <= DURATION_TOLERANCE).collect();
    close.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
    close.into_iter().find_map(lines_of)
}

fn lines_of(record: &Record) -> Option<Vec<Line>> {
    Some(parse(record.synced_lyrics.as_deref()?)).filter(|lines| lines.iter().any(|line| !line.text.is_empty()))
}

/// "Şarkı (Official Video)" gibi ekler aramayı boşa çıkarır.
fn plain_title(title: &str) -> &str {
    let plain = title.split(['(', '[']).next().unwrap_or_default().trim();
    if plain.is_empty() { title } else { plain }
}

/// LRC biçimi: `[dakika:saniye] söz`. Bir satırın birden çok zamanı olabilir.
fn parse(lrc: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for mut rest in lrc.lines().map(str::trim) {
        let mut starts = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|tagged| tagged.split_once(']')) {
            let Some(start) = seconds(tag) else { break };
            starts.push(start);
            rest = after.trim_start();
        }
        let (text, words) = words_of(rest);
        lines.extend(starts.into_iter().map(|start| Line { start, text: text.clone(), words: words.clone() }));
    }
    lines.sort_by(|a, b| a.start.total_cmp(&b.start));
    // Art arda boş satırlar tek ara sayılır.
    lines.dedup_by(|next, line| next.text.trim().is_empty() && line.text.trim().is_empty());
    lines
}

fn seconds(tag: &str) -> Option<f64> {
    let (minutes, seconds) = tag.split_once(':')?;
    let (minutes, seconds) = (minutes.parse::<u32>().ok()?, seconds.parse::<f64>().ok()?);
    (0.0..60.0).contains(&seconds).then(|| f64::from(minutes) * 60.0 + seconds)
}

/// Bazı kayıtlarda her sözcüğün önünde `<01:02.30>` biçiminde zamanı da vardır.
fn words_of(text: &str) -> (String, Vec<Word>) {
    let mut parts = text.split('<');
    let mut plain = parts.next().unwrap_or_default().to_owned();
    let mut words: Vec<Word> = Vec::new();
    for part in parts {
        match part.split_once('>').and_then(|(tag, after)| Some((seconds(tag)?, after))) {
            Some((start, after)) => {
                plain.push_str(after);
                if !after.trim().is_empty() {
                    words.push(Word { start, text: after.trim().to_owned() });
                }
            }
            None => {
                plain.push('<');
                plain.push_str(part);
            }
        }
    }
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    // Zamansız sözcük kaldıysa sözcük sözcük vurgu yanlış olur.
    let complete = words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ") == plain;
    (plain, if complete { words } else { Vec::new() })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    fn line(start: f64, text: &str) -> Line {
        Line { start, text: text.into(), words: Vec::new() }
    }

    fn word(start: f64, text: &str) -> Word {
        Word { start, text: text.into() }
    }

    fn record(duration: f64, synced: Option<&str>) -> Record {
        Record { duration: Some(duration), synced_lyrics: synced.map(Into::into), ..Record::default() }
    }

    #[test]
    fn parses_lrc() {
        let lrc = "[ar:Biri]\r\n[length: 03:12]\n[00:12.50] ilk satır\n[01:02.00]\n[00:20.1][01:10.25]nakarat <3\n\
                   [00:30.00] <00:30.00> söz <00:31.20> söz\nzamansız\n[00:99.00] bozuk";
        let expected = [
            line(12.5, "ilk satır"),
            line(20.1, "nakarat <3"),
            Line { words: vec![word(30.0, "söz"), word(31.2, "söz")], ..line(30.0, "söz söz") },
            line(62.0, ""),
            line(70.25, "nakarat <3"),
        ];
        assert_eq!(parse(lrc), expected);
        assert!(parse("").is_empty());
    }

    #[test]
    fn picks_the_closest_timed_record() {
        let records = [
            record(240.0, Some("[00:01.00] klip")),
            record(200.0, None),
            record(201.5, Some("[00:01.00] uzak")),
            record(200.5, Some("[00:01.00] yakın")),
        ];
        assert_eq!(best(&records, 200.0), Some(vec![line(1.0, "yakın")]));
        assert_eq!(best(&records, 300.0), None);
        assert_eq!(best(&[record(200.0, Some("[00:01.00]"))], 200.0), None);
    }

    #[test]
    fn drops_title_additions() {
        assert_eq!(plain_title("Fireflies (Official Music Video)"), "Fireflies");
        assert_eq!(plain_title("(I Can't Get No) Satisfaction"), "(I Can't Get No) Satisfaction");
    }

    /// Sırayla verilen yanıtları gönderen ve gelen istek satırlarını döndüren sunucu.
    fn serve(
        replies: Vec<(&'static str, &'static str)>,
    ) -> std::io::Result<(String, std::thread::JoinHandle<Vec<String>>)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let api = format!("http://{}", listener.local_addr()?);
        let server = std::thread::spawn(move || {
            let answer = |(status, body): (&str, &str)| -> std::io::Result<String> {
                let (mut stream, _) = listener.accept()?;
                let mut buffer = [0; 4096];
                let length = stream.read(&mut buffer)?;
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                stream.write_all((head + body).as_bytes())?;
                Ok(String::from_utf8_lossy(&buffer[..length]).lines().next().unwrap_or_default().to_owned())
            };
            replies.into_iter().filter_map(|reply| answer(reply).ok()).collect()
        });
        Ok((api, server))
    }

    #[test]
    fn searches_when_there_is_no_exact_record() -> std::io::Result<()> {
        let (api, server) = serve(vec![
            ("404 Not Found", r#"{"statusCode":404,"name":"TrackNotFound"}"#),
            (
                "200 OK",
                r#"[{"duration":181.0,"instrumental":false,"syncedLyrics":"[00:02.00] söz","plainLyrics":"söz"}]"#,
            ),
        ])?;
        let track = Track { title: "Şarkı (Canlı)".into(), artist: "A & B".into(), duration: 180 };
        let found = find(&api, &track);
        assert_eq!(found.ok().flatten(), Some(vec![line(2.0, "söz")]));
        let requests = server.join().unwrap_or_default();
        assert_eq!(
            requests,
            [
                "GET /get?track_name=%C5%9Eark%C4%B1%20(Canl%C4%B1)&artist_name=A%20%26%20B&duration=180 HTTP/1.1",
                "GET /search?track_name=%C5%9Eark%C4%B1&artist_name=A%20%26%20B HTTP/1.1",
            ]
        );
        Ok(())
    }

    #[test]
    fn instrumental_tracks_are_not_searched_again() -> std::io::Result<()> {
        let (api, server) = serve(vec![("200 OK", r#"{"duration":180.0,"instrumental":true,"syncedLyrics":null}"#)])?;
        let track = Track { title: "Çalgı".into(), artist: "A".into(), duration: 180 };
        assert_eq!(find(&api, &track).ok(), Some(None));
        assert_eq!(server.join().map(|requests| requests.len()).ok(), Some(1));
        Ok(())
    }
}
