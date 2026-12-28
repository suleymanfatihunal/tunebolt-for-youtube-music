//! ListenBrainz: kullanıcının kendi sayfasından aldığı anahtarla çalışır.

use serde_json::{Value, json};

use super::{Listen, Login, Result, Song};
use crate::net;

const API: &str = "https://api.listenbrainz.org/1";

fn address(path: &str) -> String {
    format!("{}/{path}", net::service("LISTENBRAINZ", API))
}

/// Anahtarın sahibi; geçersizse `None`.
pub fn validate(token: &str) -> Result<Option<String>> {
    let answer: Value =
        net::get_json_with(&address("validate-token"), &[("Authorization", &format!("Token {token}"))])?;
    let user = answer["user_name"].as_str().filter(|_| answer["valid"] == true);
    Ok(user.map(Into::into))
}

fn metadata(song: &Song) -> Value {
    json!({
        "artist_name": song.artist,
        "track_name": song.title,
        "release_name": Some(&song.album).filter(|album| !album.is_empty()),
        "additional_info": {
            "media_player": "TuneBolt",
            "submission_client": "TuneBolt",
            "submission_client_version": env!("CARGO_PKG_VERSION"),
            "music_service": "music.youtube.com",
            "origin_url": format!("https://music.youtube.com/watch?v={}", song.video_id),
            "duration": song.duration,
        }
    })
}

fn submit(login: &Login, body: &Value) -> Result<()> {
    let headers = [("Authorization", format!("Token {}", login.token))];
    let headers = headers.each_ref().map(|(name, value)| (*name, value.as_str()));
    net::post_json::<_, Value>(&address("submit-listens"), &headers, body).map(drop)
}

pub fn playing(login: &Login, song: &Song) -> Result<()> {
    submit(login, &json!({ "listen_type": "playing_now", "payload": [{ "track_metadata": metadata(song) }] }))
}

pub fn listened(login: &Login, listens: &[Listen]) -> Result<()> {
    let kind = if listens.len() == 1 { "single" } else { "import" };
    let payload: Vec<Value> = listens
        .iter()
        .map(|listen| json!({ "listened_at": listen.at, "track_metadata": metadata(&listen.song) }))
        .collect();
    submit(login, &json!({ "listen_type": kind, "payload": payload }))
}
