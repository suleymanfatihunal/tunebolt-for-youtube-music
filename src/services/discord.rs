//! Discord'da çalanı gösterme: bilgisayardaki Discord programıyla kendi iletişim kanalından konuşulur.

use std::io::{self, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Song, key, now};

pub enum Change {
    Playing(Song, f64),
    Idle,
    Enabled(bool),
}

/// Discord 20 saniyede beş değişikliğe izin verir; hızlı geçişlerde yalnızca sonuncusu gönderilir.
const PACE: Duration = Duration::from_secs(4);
/// Discord açık değilse bu aralıkla yeniden aranır.
const SEARCH: Duration = Duration::from_secs(30);

const HELLO: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;

pub fn available() -> bool {
    application().is_some()
}

fn application() -> Option<String> {
    key(option_env!("TUNEBOLT_DISCORD_APP"), "TUNEBOLT_DISCORD_APP")
}

#[cfg(windows)]
type Channel = std::fs::File;
#[cfg(unix)]
type Channel = std::os::unix::net::UnixStream;

#[cfg(windows)]
fn open(number: u32) -> io::Result<Channel> {
    std::fs::File::options().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{number}"))
}

#[cfg(unix)]
fn open(number: u32) -> io::Result<Channel> {
    let folders = ["XDG_RUNTIME_DIR", "TMPDIR"].iter().filter_map(|name| std::env::var(name).ok());
    let folder = folders.into_iter().next().unwrap_or_else(|| "/tmp".into());
    let stream = Channel::connect(format!("{folder}/discord-ipc-{number}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    Ok(stream)
}

fn send(channel: &mut impl Write, kind: u32, body: &Value) -> io::Result<()> {
    let body = body.to_string().into_bytes();
    let mut frame = kind.to_le_bytes().to_vec();
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body);
    channel.write_all(&frame)
}

fn receive(channel: &mut impl Read) -> io::Result<Value> {
    let mut head = [0; 8];
    channel.read_exact(&mut head)?;
    let [a, b, c, d, e, f, g, h] = head;
    let length = u32::from_le_bytes([e, f, g, h]).min(1 << 20);
    let mut body = vec![0; length as usize];
    channel.read_exact(&mut body)?;
    if u32::from_le_bytes([a, b, c, d]) == CLOSE {
        return Err(io::ErrorKind::ConnectionAborted.into());
    }
    Ok(serde_json::from_slice(&body).unwrap_or_default())
}

fn connect(id: &str) -> io::Result<Channel> {
    let mut channel = (0..10).find_map(|number| open(number).ok()).ok_or(io::ErrorKind::NotFound)?;
    send(&mut channel, HELLO, &json!({ "v": 1, "client_id": id }))?;
    receive(&mut channel)?;
    Ok(channel)
}

fn activity(song: &Song, position: f64) -> Value {
    let start = now().saturating_sub(position as u64) * 1000;
    // Discord iki harften kısa metni kabul etmez.
    let text =
        |text: &str| if text.chars().count() < 2 { format!("{text}  ") } else { text.chars().take(120).collect() };
    json!({
        "type": 2,
        "details": text(&song.title),
        "state": text(&song.artists),
        "timestamps": { "start": start, "end": start + u64::from(song.duration) * 1000 },
        "assets": {
            "large_image": song.cover,
            "large_text": (!song.album.is_empty()).then_some(text(&song.album)),
        },
        "buttons": [{ "label": "YouTube Music", "url": format!("https://music.youtube.com/watch?v={}", song.video_id) }],
    })
}

fn show(channel: &mut Channel, playing: Option<&(Song, f64, Instant)>) -> io::Result<()> {
    let shown = playing.map(|(song, position, since)| activity(song, position + since.elapsed().as_secs_f64()));
    let body = json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": shown },
        "nonce": format!("{:x}", fastrand::u64(..)),
    });
    send(channel, FRAME, &body)?;
    let answer = receive(channel)?;
    if answer["evt"] == "ERROR" {
        log::warn!("Discord: {}", answer["data"]["message"]);
    }
    Ok(())
}

pub fn run(changes: &Receiver<Change>, mut enabled: bool) {
    let Some(id) = application() else { return };
    let mut channel: Option<Channel> = None;
    let mut playing: Option<(Song, f64, Instant)> = None;
    let mut told = true;
    let mut last = Instant::now().checked_sub(PACE).unwrap_or_else(Instant::now);
    loop {
        let wait = match (told, enabled) {
            (true, _) | (_, false) => Duration::from_secs(3600),
            (false, true) if channel.is_none() && last.elapsed() < PACE => SEARCH,
            (false, true) => PACE.saturating_sub(last.elapsed()),
        };
        match changes.recv_timeout(wait) {
            Ok(change) => {
                match change {
                    Change::Playing(song, position) => playing = Some((song, position, Instant::now())),
                    Change::Idle => playing = None,
                    Change::Enabled(on) => enabled = on,
                }
                told = !enabled && channel.is_none();
                if !enabled {
                    // Kanal kapanınca Discord gösterdiğini kendisi kaldırır.
                    channel = None;
                    told = true;
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if told || !enabled {
            continue;
        }
        last = Instant::now();
        if channel.is_none() {
            channel = connect(&id).ok();
        }
        let Some(open) = &mut channel else { continue };
        match show(open, playing.as_ref()) {
            Ok(()) => told = true,
            Err(error) => {
                log::info!("Discord bağlantısı kapandı: {error}");
                channel = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_the_round_trip() -> io::Result<()> {
        let mut wire = Vec::new();
        send(&mut wire, FRAME, &json!({ "cmd": "SET_ACTIVITY" }))?;
        assert_eq!(wire[..8], [1, 0, 0, 0, 22, 0, 0, 0]);
        assert_eq!(receive(&mut wire.as_slice())?["cmd"], "SET_ACTIVITY");
        let mut closed = Vec::new();
        send(&mut closed, CLOSE, &json!({}))?;
        assert!(receive(&mut closed.as_slice()).is_err());
        Ok(())
    }

    #[test]
    fn a_one_letter_title_is_still_shown() {
        let song = Song { title: "7".into(), artists: "Sanatçı".into(), duration: 200, ..Default::default() };
        let shown = activity(&song, 10.0);
        assert_eq!(shown["details"], "7  ");
        assert_eq!(
            shown["timestamps"]["end"].as_u64().zip(shown["timestamps"]["start"].as_u64()).map(|(e, s)| e - s),
            Some(200_000)
        );
        assert!(shown["assets"]["large_text"].is_null());
    }
}
