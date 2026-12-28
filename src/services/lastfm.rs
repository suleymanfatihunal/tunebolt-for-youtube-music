//! Last.fm: izin tarayıcıda verilir, uygulama yalnızca oturum anahtarını saklar.

use std::time::Duration;

use serde_json::Value;

use super::{Listen, Login, Result, Song, key};
use crate::net::{self, NetError};

const API: &str = "https://ws.audioscrobbler.com/2.0/";
/// Kullanıcının tarayıcıda izin vermesi için tanınan süre.
const PATIENCE: u32 = 60;

fn application() -> Option<(String, String)> {
    let id = key(option_env!("TUNEBOLT_LASTFM_KEY"), "TUNEBOLT_LASTFM_KEY")?;
    Some((id, key(option_env!("TUNEBOLT_LASTFM_SECRET"), "TUNEBOLT_LASTFM_SECRET")?))
}

pub fn available() -> bool {
    application().is_some()
}

/// Hizmetin istediği imza: ada göre sıralı alanlar ve gizli sözcüğün özeti.
fn sign(fields: &mut Vec<(String, String)>, secret: &str) {
    fields.sort();
    let text: String = fields.iter().map(|(name, value)| format!("{name}{value}")).collect();
    fields.push(("api_sig".into(), format!("{:x}", md5::compute(text + secret))));
}

fn call(method: &str, session: Option<&str>, fields: Vec<(String, String)>) -> Result<Value> {
    let (id, secret) = application().ok_or(NetError::Unexpected)?;
    let mut fields = fields;
    fields.push(("method".into(), method.into()));
    fields.push(("api_key".into(), id));
    fields.extend(session.map(|session| ("sk".into(), session.into())));
    sign(&mut fields, &secret);
    // `format` imzaya girmez.
    fields.push(("format".into(), "json".into()));
    let answer: Value = net::post_form(&net::service("LASTFM", API), &fields)?;
    if answer["error"].is_number() { Err(NetError::Unexpected) } else { Ok(answer) }
}

/// Tarayıcıda açılacak izin sayfası ve onu bekleyecek geçici anahtar.
pub fn ask_permission() -> Result<(String, String)> {
    let (id, _) = application().ok_or(NetError::Unexpected)?;
    let answer = call("auth.getToken", None, Vec::new())?;
    let token = answer["token"].as_str().ok_or(NetError::Unexpected)?;
    Ok((format!("https://www.last.fm/api/auth/?api_key={id}&token={token}"), token.into()))
}

pub fn wait_for_permission(token: &str) -> Result<Login> {
    for _ in 0..PATIENCE {
        std::thread::sleep(Duration::from_secs(3));
        // İzin verilene kadar hizmet hata döner.
        let Ok(answer) = call("auth.getSession", None, vec![("token".into(), token.into())]) else { continue };
        let session = &answer["session"];
        if let (Some(user), Some(token)) = (session["name"].as_str(), session["key"].as_str()) {
            return Ok(Login { user: user.into(), token: token.into() });
        }
    }
    Err(NetError::Unexpected)
}

fn describe(song: &Song, suffix: &str) -> Vec<(String, String)> {
    let mut fields = vec![
        (format!("artist{suffix}"), song.artist.clone()),
        (format!("track{suffix}"), song.title.clone()),
        (format!("duration{suffix}"), song.duration.to_string()),
    ];
    if !song.album.is_empty() {
        fields.push((format!("album{suffix}"), song.album.clone()));
    }
    fields
}

pub fn playing(login: &Login, song: &Song) -> Result<()> {
    call("track.updateNowPlaying", Some(&login.token), describe(song, "")).map(drop)
}

pub fn listened(login: &Login, listens: &[Listen]) -> Result<()> {
    let fields = listens.iter().enumerate().flat_map(|(index, listen)| {
        let suffix = format!("[{index}]");
        let mut fields = describe(&listen.song, &suffix);
        fields.push((format!("timestamp{suffix}"), listen.at.to_string()));
        fields
    });
    call("track.scrobble", Some(&login.token), fields.collect()).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Belgedeki örnek: api_keyxxxxxxxxmethodauth.getSessiontokenxxxxxxx + gizli sözcük.
    #[test]
    fn fields_are_signed_in_alphabetical_order() {
        let field = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let mut fields = vec![field("token", "yy"), field("method", "auth.getSession"), field("api_key", "xx")];
        sign(&mut fields, "gizli");
        let expected = format!("{:x}", md5::compute("api_keyxxmethodauth.getSessiontokenyygizli"));
        assert_eq!(fields.last(), Some(&("api_sig".to_owned(), expected)));
    }
}
