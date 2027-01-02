//! YouTube Music istemcisi. Sitenin kendi web uç noktalarını kullanır; yanıtları `parse` modellere çevirir.

pub mod account;
pub mod content;
mod parse;
pub use parse::clock;
pub mod stream;

use std::sync::{LazyLock, Mutex, PoisonError};

use serde_json::{Value, json};

use crate::net::{self, Result};
use content::{
    Account, LikeStatus, Lyrics, Page, PlayTarget, PlaylistEdit, PlaylistOption, Privacy, QueuePage, Suggestions,
    TrackTabs,
};

const API: &str = "https://music.youtube.com/youtubei/v1";
const CLIENT_VERSION: &str = "1.20260707.12.00";
const ORIGIN: &str = "https://music.youtube.com";

pub const HOME: &str = "FEmusic_home";
pub const EXPLORE: &str = "FEmusic_explore";
pub const LIBRARY: &str = "FEmusic_library_landing";
pub const HISTORY: &str = "FEmusic_history";

/// Dil ve ülke; önerileri ve metinlerin dilini belirler.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Locale {
    language: String,
    country: String,
    /// YouTube'un oturumsuz kullanıcıya verdiği kimlik; öneriler bununla tutarlı kalır.
    visitor: Option<String>,
}

static LOCALE: LazyLock<Mutex<Locale>> =
    LazyLock::new(|| Mutex::new(Locale { language: "en".into(), country: "US".into(), visitor: None }));

fn locale() -> Locale {
    LOCALE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn configure(language: &str, country: &str, visitor: Option<String>) {
    let mut locale = LOCALE.lock().unwrap_or_else(PoisonError::into_inner);
    *locale = Locale { language: language.into(), country: country.into(), visitor };
}

pub fn visitor() -> Option<String> {
    locale().visitor
}

fn request(endpoint: &str, mut body: Value) -> Result<Value> {
    let asked = account::moment();
    if let Answer::Known(response) = ask(endpoint, &mut body)? {
        return Ok(response);
    }
    // Site geçerli bir oturumu da ara sıra tanımaz; kullanıcıdan hemen yeniden oturum açması istenmez.
    account::freshen(asked);
    let response = match ask(endpoint, &mut body)? {
        Answer::Known(response) => return Ok(response),
        Answer::SignedOut(response) => response,
    };
    let code = if response.is_some() { "oturumsuz yanıt" } else { "401" };
    log::warn!("site oturumu tanımıyor: {endpoint}, {code}");
    // Her uç güvenilir yanıt vermez; son sözü hesap menüsü söyler.
    if account::headers().is_some_and(|(_, headers)| matches!(knows(&headers), Ok(false))) {
        account::expire(asked);
    }
    response.map_or_else(|| ask(endpoint, &mut body)?.response(), Ok)
}

/// Site bu oturumun hesabını tanıyor mu.
fn knows(headers: &[(&str, String)]) -> Result<bool> {
    Ok(match ask_as("account/account_menu", &mut json!({}), Some(headers))?.0 {
        Answer::Known(_) => true,
        Answer::SignedOut(response) => response.as_ref().and_then(parse::account).is_some(),
    })
}

enum Answer {
    Known(Value),
    /// Çerezler gönderildi ama site oturumu tanımadı. 401 geldiyse yanıt yoktur.
    SignedOut(Option<Value>),
}

impl Answer {
    fn response(self) -> Result<Value> {
        match self {
            Answer::Known(response) | Answer::SignedOut(Some(response)) => Ok(response),
            Answer::SignedOut(None) => Err(net::NetError::Status(401)),
        }
    }
}

fn ask(endpoint: &str, body: &mut Value) -> Result<Answer> {
    let signed = account::headers();
    let (answer, cookies) = ask_as(endpoint, body, signed.as_ref().map(|(_, headers)| headers.as_slice()))?;
    if let (Some((turn, _)), Answer::Known(_)) = (signed, &answer) {
        account::renew(turn, &cookies);
    }
    Ok(answer)
}

/// Verilen oturumla ya da oturumsuz sorar; sitenin yenilediği çerezleri de verir.
fn ask_as(endpoint: &str, body: &mut Value, signed: Option<&[(&str, String)]>) -> Result<(Answer, Vec<String>)> {
    let Locale { language, country, visitor } = locale();
    body["context"] = json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": CLIENT_VERSION,
            "hl": language,
            "gl": country,
            "visitorData": visitor,
        }
    });
    let mut headers = vec![("Origin", ORIGIN), ("X-Youtube-Client-Name", "67")];
    if let Some(visitor) = &visitor {
        headers.push(("X-Goog-Visitor-Id", visitor));
    }
    headers.extend(signed.iter().copied().flatten().map(|(name, value)| (*name, value.as_str())));
    let url = format!("{}/{endpoint}?prettyPrint=false", net::service("API", API));
    // Yanıtı kaybolan oluşturma isteği yinelenirse iki liste oluşur.
    let attempts = if endpoint == "playlist/create" { 1 } else { 3 };
    let result = net::retry(attempts, || net::post_for_cookies::<_, Value>(&url, &headers, &*body));
    if signed.is_some() && matches!(result, Err(net::NetError::Status(401))) {
        return Ok((Answer::SignedOut(None), Vec::new()));
    }
    let (response, cookies) = result?;
    if signed.is_some() && parse::logged_out(&response) {
        return Ok((Answer::SignedOut(Some(response)), Vec::new()));
    }
    if visitor.is_none()
        && let Some(found) = response["responseContext"]["visitorData"].as_str()
    {
        LOCALE.lock().unwrap_or_else(PoisonError::into_inner).visitor.get_or_insert_with(|| found.into());
    }
    Ok((Answer::Known(response), cookies))
}

fn ensure_visitor() -> Result<()> {
    if visitor().is_none() {
        request("music/get_search_suggestions", json!({ "input": "" }))?;
    }
    Ok(())
}

pub fn page(browse_id: &str, params: Option<&str>) -> Result<Page> {
    let mut page = parse::page(&request("browse", json!({ "browseId": browse_id, "params": params }))?);
    parse::complete_playlist(&mut page, browse_id);
    Ok(page)
}

pub fn continuation(token: &str) -> Result<Page> {
    Ok(parse::page(&request("browse", json!({ "continuation": token }))?))
}

pub fn search(query: &str, params: Option<&str>) -> Result<Page> {
    Ok(parse::page(&request("search", json!({ "query": query, "params": params }))?))
}

pub fn suggestions(input: &str) -> Result<Suggestions> {
    Ok(parse::suggestions(&request("music/get_search_suggestions", json!({ "input": input }))?))
}

/// Çalınacak şeyin sırası. Tek şarkı verilirse onunla başlayan radyo gelir.
pub fn queue(target: &PlayTarget) -> Result<QueuePage> {
    let mut playlist = target.playlist_id.clone();
    if playlist.is_none() {
        playlist = target.video_id.as_ref().map(|id| format!("RDAMVM{id}"));
    }
    let body = json!({
        "videoId": target.video_id,
        "playlistId": playlist,
        "params": target.params,
        "isAudioOnly": true,
        "enablePersistentPlaylistPanel": true,
    });
    Ok(parse::queue(&request("next", body)?))
}

pub fn queue_continuation(token: &str) -> Result<QueuePage> {
    let body = json!({ "continuation": token, "isAudioOnly": true, "enablePersistentPlaylistPanel": true });
    Ok(parse::queue(&request("next", body)?))
}

pub fn track_tabs(video_id: &str) -> Result<TrackTabs> {
    let body = json!({ "videoId": video_id, "isAudioOnly": true });
    Ok(parse::track_tabs(&request("next", body)?, video_id))
}

pub fn account_info() -> Result<Account> {
    parse::account(&request("account/account_menu", json!({}))?).ok_or(net::NetError::Unexpected)
}

/// Kullanıcının oynatma listeleri; kenar menüsünde görünür.
pub fn playlists() -> Result<Page> {
    Ok(parse::guide(&request("guide", json!({}))?))
}

/// Dinlenen şarkıyı hesabın geçmişine yazar; sitenin kendi oynatıcısının çaldıktan sonra yaptığı bildirim.
pub fn remember(video_id: &str) -> Result<()> {
    let player = request("player", json!({ "videoId": video_id }))?;
    let address = player["playbackTracking"]["videostatsPlaybackUrl"]["baseUrl"].as_str();
    let address = address.filter(|address| address.starts_with("https://")).ok_or(net::NetError::Unexpected)?;
    let Some((_, signed)) = account::headers() else { return Ok(()) };
    let headers: Vec<(&str, &str)> = signed.iter().map(|(name, value)| (*name, value.as_str())).collect();
    let playback: String = std::iter::repeat_with(fastrand::alphanumeric).take(16).collect();
    net::visit(&format!("{address}&ver=2&c=WEB_REMIX&cpn={playback}"), &headers)
}

/// Çalan şarkının beğeni durumu.
pub fn rating(video_id: &str) -> Result<LikeStatus> {
    Ok(parse::rating(&request("next", json!({ "videoId": video_id, "isAudioOnly": true }))?))
}

fn rate(target: Value, status: LikeStatus) -> Result<()> {
    let endpoint = match status {
        LikeStatus::Like => "like/like",
        LikeStatus::Dislike => "like/dislike",
        LikeStatus::Indifferent => "like/removelike",
    };
    change(endpoint, json!({ "target": target })).map(drop)
}

pub fn rate_song(video_id: &str, status: LikeStatus) -> Result<()> {
    rate(json!({ "videoId": video_id }), status)
}

/// Albüm ve listede beğeni, kitaplığa kaydetmektir.
pub fn save_list(playlist_id: &str, saved: bool) -> Result<()> {
    rate(json!({ "playlistId": playlist_id }), if saved { LikeStatus::Like } else { LikeStatus::Indifferent })
}

pub fn subscribe(channel_id: &str, on: bool) -> Result<()> {
    let endpoint = if on { "subscription/subscribe" } else { "subscription/unsubscribe" };
    change(endpoint, json!({ "channelIds": [channel_id] })).map(drop)
}

/// "Listeye kaydet" penceresindeki listeler.
pub fn playlist_options(video_id: &str) -> Result<Vec<PlaylistOption>> {
    let body = json!({ "videoIds": [video_id], "excludeWatchLater": true });
    Ok(parse::playlist_options(&request("playlist/get_add_to_playlist", body)?))
}

pub fn create_playlist(title: &str, privacy: Privacy, video_ids: &[String]) -> Result<String> {
    let body = json!({ "title": title, "privacyStatus": privacy, "videoIds": video_ids });
    let response = change("playlist/create", body)?;
    response["playlistId"].as_str().map(Into::into).ok_or(net::NetError::Unexpected)
}

pub fn delete_playlist(playlist_id: &str) -> Result<()> {
    change("playlist/delete", json!({ "playlistId": playlist_id })).map(drop)
}

pub fn edit_playlist(playlist_id: &str, edits: &[PlaylistEdit]) -> Result<()> {
    let actions: Vec<Value> = edits.iter().flat_map(edit_actions).collect();
    let playlist_id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
    change("browse/edit_playlist", json!({ "playlistId": playlist_id, "actions": actions })).map(drop)
}

fn edit_actions(edit: &PlaylistEdit) -> Vec<Value> {
    match edit {
        PlaylistEdit::Add { video_id } => {
            vec![
                json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": video_id, "dedupeOption": "DEDUPE_OPTION_SKIP" }),
            ]
        }
        PlaylistEdit::Remove { video_id, set_video_id } => {
            vec![json!({ "action": "ACTION_REMOVE_VIDEO", "removedVideoId": video_id, "setVideoId": set_video_id })]
        }
        PlaylistEdit::RemoveEvery { video_id } => {
            vec![json!({ "action": "ACTION_REMOVE_VIDEO_BY_VIDEO_ID", "removedVideoId": video_id })]
        }
        PlaylistEdit::Move { set_video_id, before } => vec![json!({
            "action": "ACTION_MOVE_VIDEO_BEFORE",
            "setVideoId": set_video_id,
            "movedSetVideoIdSuccessor": before,
        })],
        PlaylistEdit::Details { title, description, privacy } => vec![
            json!({ "action": "ACTION_SET_PLAYLIST_NAME", "playlistName": title }),
            json!({ "action": "ACTION_SET_PLAYLIST_DESCRIPTION", "playlistDescription": description }),
            json!({ "action": "ACTION_SET_PLAYLIST_PRIVACY", "playlistPrivacy": privacy }),
        ],
        PlaylistEdit::Order { value } => {
            vec![json!({ "action": "ACTION_SET_PLAYLIST_VIDEO_ORDER", "playlistVideoOrder": value })]
        }
        PlaylistEdit::SortPreference { value } => {
            vec![json!({ "action": "ACTION_SET_PLAYLIST_VIDEO_SORT_PREFERENCE", "playlistVideoSortPreference": value })]
        }
    }
}

/// Hesabı değiştiren istek. Oturum yoksa ya da site reddederse hata döner, sessizce geçilmez.
fn change(endpoint: &str, body: Value) -> Result<Value> {
    if !account::signed_in() {
        return Err(net::NetError::Status(401));
    }
    let response = request(endpoint, body)?;
    let failed = response["status"].as_str().is_some_and(|status| status != "STATUS_SUCCEEDED");
    if failed || !account::signed_in() { Err(net::NetError::Unexpected) } else { Ok(response) }
}

pub fn lyrics(browse_id: &str) -> Result<Option<Lyrics>> {
    Ok(parse::lyrics(&request("browse", json!({ "browseId": browse_id }))?))
}
