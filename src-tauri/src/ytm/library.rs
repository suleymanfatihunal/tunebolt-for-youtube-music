//! Kullanıcının hesabını değiştiren istekler: beğeni, kitaplık, abonelik ve çalma listeleri.
//! Yalnızca kullanıcının arayüzde başlattığı işlemler için çağrılır.

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::{Endpoint, parse, request};
use crate::engine::EngineState;
use crate::error::{AppError, Result};
use crate::model::content::{LikeStatus, PlayTarget, PlaylistEdit, PlaylistOption, Privacy};

/// Sitenin sıra değiştirirken gönderdiği sabit değer.
const ORDER_PARAMS: &str = "CAE%3D";

async fn signed_in_request(app: &AppHandle, endpoint: Endpoint, body: Value) -> Result<Value> {
    if !app.state::<EngineState>().snapshot().logged_in {
        return Err(AppError::SignInRequired);
    }
    request(app, endpoint, body).await
}

pub async fn set_like(app: &AppHandle, target: &PlayTarget, status: LikeStatus) -> Result<()> {
    let (endpoint, body) = like_request(target, status)?;
    signed_in_request(app, endpoint, body).await.map(drop)
}

/// Şarkı verildiyse şarkı, yoksa liste oylanır.
fn like_request(target: &PlayTarget, status: LikeStatus) -> Result<(Endpoint, Value)> {
    let endpoint = match status {
        LikeStatus::Like => Endpoint::Like,
        LikeStatus::Dislike => Endpoint::Dislike,
        LikeStatus::Indifferent => Endpoint::RemoveLike,
    };
    let target = match (&target.video_id, &target.playlist_id) {
        (Some(id), _) => json!({ "videoId": id }),
        (None, Some(id)) => json!({ "playlistId": id }),
        (None, None) => return Err(AppError::InvalidCommand),
    };
    Ok((endpoint, json!({ "target": target })))
}

pub async fn set_subscription(app: &AppHandle, channel_id: &str, subscribed: bool) -> Result<()> {
    let endpoint = if subscribed { Endpoint::Subscribe } else { Endpoint::Unsubscribe };
    signed_in_request(app, endpoint, json!({ "channelIds": [channel_id] })).await.map(drop)
}

pub async fn playlist_options(app: &AppHandle, video_id: &str) -> Result<Vec<PlaylistOption>> {
    let body = json!({ "videoIds": [video_id] });
    Ok(parse::playlist_options(&signed_in_request(app, Endpoint::PlaylistOptions, body).await?))
}

/// Yeni listenin kimliğini döndürür.
pub async fn create_playlist(
    app: &AppHandle,
    title: &str,
    description: &str,
    privacy: Privacy,
    video_id: Option<&str>,
) -> Result<String> {
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::InvalidCommand);
    }
    let mut body = json!({ "title": title, "description": description.trim(), "privacyStatus": privacy });
    if let Some(id) = video_id {
        body["videoIds"] = json!([id]);
    }
    let reply = signed_in_request(app, Endpoint::CreatePlaylist, body).await?;
    reply["playlistId"].as_str().map(str::to_owned).ok_or(AppError::EditRejected)
}

pub async fn delete_playlist(app: &AppHandle, playlist_id: &str) -> Result<()> {
    let body = json!({ "playlistId": bare_id(playlist_id) });
    signed_in_request(app, Endpoint::DeletePlaylist, body).await.map(drop)
}

pub async fn edit_playlist(app: &AppHandle, playlist_id: &str, edit: &PlaylistEdit) -> Result<()> {
    let mut body = json!({ "playlistId": bare_id(playlist_id), "actions": edit_actions(edit) });
    if matches!(edit, PlaylistEdit::Order { .. }) {
        body["params"] = ORDER_PARAMS.into();
    }
    let reply = signed_in_request(app, Endpoint::EditPlaylist, body).await?;
    if reply["status"] == "STATUS_SUCCEEDED" { Ok(()) } else { Err(AppError::EditRejected) }
}

/// Sayfa kimliğindeki `VL` öneki düzenleme isteklerinde kullanılmaz.
fn bare_id(playlist_id: &str) -> &str {
    playlist_id.strip_prefix("VL").unwrap_or(playlist_id)
}

fn edit_actions(edit: &PlaylistEdit) -> Value {
    match edit {
        PlaylistEdit::Add { video_id } => json!([{ "action": "ACTION_ADD_VIDEO", "addedVideoId": video_id }]),
        PlaylistEdit::Remove { video_id, set_video_id } => {
            json!([{ "action": "ACTION_REMOVE_VIDEO", "removedVideoId": video_id, "setVideoId": set_video_id }])
        }
        PlaylistEdit::Move { set_video_id, before } => {
            let mut action = json!({ "action": "ACTION_MOVE_VIDEO_BEFORE", "setVideoId": set_video_id });
            if let Some(before) = before {
                action["movedSetVideoIdSuccessor"] = json!(before);
            }
            json!([action])
        }
        PlaylistEdit::Details { title, description, privacy } => json!([
            { "action": "ACTION_SET_PLAYLIST_NAME", "playlistName": title.trim() },
            { "action": "ACTION_SET_PLAYLIST_DESCRIPTION", "playlistDescription": description.trim() },
            { "action": "ACTION_SET_PLAYLIST_PRIVACY", "playlistPrivacy": privacy },
        ]),
        PlaylistEdit::Order { value } => {
            json!([{ "action": "ACTION_SET_PLAYLIST_VIDEO_ORDER", "playlistVideoOrder": value }])
        }
        PlaylistEdit::SortPreference { value } => {
            json!([{ "action": "ACTION_SET_PLAYLIST_DYNAMIC_SORT_PREFERENCE", "playlistDynamicSortPreference": value }])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn likes_a_track_before_its_playlist() {
        let track = PlayTarget { video_id: Some("v".into()), playlist_id: Some("p".into()), ..Default::default() };
        let request = like_request(&track, LikeStatus::Like).ok();
        assert_eq!(request, Some((Endpoint::Like, json!({ "target": { "videoId": "v" } }))));
        let album = PlayTarget { playlist_id: Some("p".into()), ..Default::default() };
        let request = like_request(&album, LikeStatus::Indifferent).ok();
        assert_eq!(request, Some((Endpoint::RemoveLike, json!({ "target": { "playlistId": "p" } }))));
        assert!(like_request(&PlayTarget::default(), LikeStatus::Like).is_err());
    }

    #[test]
    fn builds_playlist_edits() {
        let last = PlaylistEdit::Move { set_video_id: "s".into(), before: None };
        assert_eq!(edit_actions(&last), json!([{ "action": "ACTION_MOVE_VIDEO_BEFORE", "setVideoId": "s" }]));
        let details =
            PlaylistEdit::Details { title: " Ad ".into(), description: String::new(), privacy: Privacy::Unlisted };
        assert_eq!(edit_actions(&details)[0]["playlistName"], "Ad");
        assert_eq!(edit_actions(&details)[2]["playlistPrivacy"], "UNLISTED");
        assert_eq!(edit_actions(&PlaylistEdit::Order { value: 1 })[0]["playlistVideoOrder"], 1);
        assert_eq!((bare_id("VLPL1"), bare_id("PL1")), ("PL1", "PL1"));
    }
}
