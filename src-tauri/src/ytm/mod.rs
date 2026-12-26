//! YouTube Music içeriği. İstekleri motor sayfasının kendi ağ katmanı yapar;
//! oturum bilgisi bu modüle hiç gelmez.

mod library;
mod parse;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use crate::engine;
use crate::error::{AppError, Result};
pub use library::{create_playlist, delete_playlist, edit_playlist, playlist_options, set_like, set_subscription};

use crate::model::content::{Account, Lyrics, Page, TrackTabs};

/// Kenar menüsü; kendi uç noktasından gelse de diğer sayfalar gibi istenir ve saklanır.
const GUIDE: &str = "guide";
const RELATED_PREFIX: &str = "MPTR";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum Endpoint {
    #[serde(rename = "browse")]
    Browse,
    #[serde(rename = "guide")]
    Guide,
    #[serde(rename = "search")]
    Search,
    #[serde(rename = "next")]
    Next,
    #[serde(rename = "music/get_search_suggestions")]
    Suggestions,
    #[serde(rename = "account/account_menu")]
    Account,
    #[serde(rename = "playlist/get_add_to_playlist")]
    PlaylistOptions,
    #[serde(rename = "like/like")]
    Like,
    #[serde(rename = "like/dislike")]
    Dislike,
    #[serde(rename = "like/removelike")]
    RemoveLike,
    #[serde(rename = "subscription/subscribe")]
    Subscribe,
    #[serde(rename = "subscription/unsubscribe")]
    Unsubscribe,
    #[serde(rename = "playlist/create")]
    CreatePlaylist,
    #[serde(rename = "playlist/delete")]
    DeletePlaylist,
    #[serde(rename = "browse/edit_playlist")]
    EditPlaylist,
}

type Reply = std::result::Result<Value, String>;

/// Motora gönderilmiş, yanıt bekleyen istekler.
#[derive(Default)]
pub struct Requests {
    next_id: AtomicU64,
    pending: Mutex<HashMap<u64, oneshot::Sender<Reply>>>,
}

impl Requests {
    fn lock(&self) -> MutexGuard<'_, HashMap<u64, oneshot::Sender<Reply>>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn register(&self) -> (PendingRequest<'_>, oneshot::Receiver<Reply>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        self.lock().insert(id, sender);
        (PendingRequest { requests: self, id }, receiver)
    }

    /// Süresi dolmuş veya bilinmeyen isteklerin yanıtı sessizce atılır.
    pub fn resolve(&self, id: u64, reply: Reply) {
        if let Some(sender) = self.lock().remove(&id) {
            let _ = sender.send(reply);
        }
    }
}

/// İstek nasıl biterse bitsin bekleyenler listesinden silinmesini sağlar.
struct PendingRequest<'a> {
    requests: &'a Requests,
    id: u64,
}

impl Drop for PendingRequest<'_> {
    fn drop(&mut self) {
        self.requests.lock().remove(&self.id);
    }
}

async fn request(app: &AppHandle, endpoint: Endpoint, body: Value) -> Result<Value> {
    let requests = app.state::<Requests>();
    let (pending, receiver) = requests.register();
    engine::request(app, &json!({ "id": pending.id, "endpoint": endpoint, "body": body }))?;
    match tokio::time::timeout(REQUEST_TIMEOUT, receiver).await {
        Ok(Ok(Ok(value))) => Ok(value),
        Ok(Ok(Err(message))) => {
            tracing::warn!(?endpoint, %message, "YouTube Music isteği başarısız");
            Err(AppError::ContentRequest)
        }
        Ok(Err(_)) => Err(AppError::ContentRequest),
        Err(_) => Err(AppError::ContentTimeout),
    }
}

pub async fn page(app: &AppHandle, browse_id: &str, params: Option<&str>) -> Result<Page> {
    if browse_id == GUIDE {
        return Ok(parse::guide(&request(app, Endpoint::Guide, json!({})).await?));
    }
    let mut body = json!({ "browseId": browse_id });
    if let Some(params) = params {
        body["params"] = params.into();
    }
    let response = request(app, Endpoint::Browse, body).await?;
    let mut page = parse::page(&response);
    parse::complete_playlist(&mut page, browse_id);
    if page.header.is_some() || !page.shelves.is_empty() {
        return Ok(page);
    }
    // Yalnızca alan adları yazılır; içerik günlüğe girmez.
    let keys = |value: &Value| value.as_object().map(|map| map.keys().cloned().collect::<Vec<_>>());
    tracing::warn!(response = ?keys(&response), contents = ?keys(&response["contents"]), "sayfada tanınan içerik yok");
    // Az bilinen şarkıların "Benzer" sayfası boş gelebiliyor; bu bir hata değildir.
    if browse_id.starts_with(RELATED_PREFIX) { Ok(page) } else { Err(AppError::UnexpectedContent) }
}

pub async fn continuation(app: &AppHandle, token: &str) -> Result<Page> {
    Ok(parse::page(&request(app, Endpoint::Browse, json!({ "continuation": token })).await?))
}

pub async fn search(app: &AppHandle, query: &str, params: Option<&str>) -> Result<Page> {
    let mut body = json!({ "query": query });
    if let Some(params) = params {
        body["params"] = params.into();
    }
    // Sonuçsuz arama hata değildir; arayüz bunu ayrı gösterir.
    Ok(parse::page(&request(app, Endpoint::Search, body).await?))
}

pub async fn suggestions(app: &AppHandle, input: &str) -> Result<Vec<String>> {
    Ok(parse::suggestions(&request(app, Endpoint::Suggestions, json!({ "input": input })).await?))
}

pub async fn track_tabs(app: &AppHandle, video_id: &str) -> Result<TrackTabs> {
    let body = json!({ "videoId": video_id, "isAudioOnly": true });
    Ok(parse::track_tabs(&request(app, Endpoint::Next, body).await?, video_id))
}

pub async fn account(app: &AppHandle) -> Result<Account> {
    parse::account(&request(app, Endpoint::Account, json!({})).await?).ok_or(AppError::UnexpectedContent)
}

/// Şarkının sözü yoksa `None` döner.
pub async fn lyrics(app: &AppHandle, browse_id: &str) -> Result<Option<Lyrics>> {
    Ok(parse::lyrics(&request(app, Endpoint::Browse, json!({ "browseId": browse_id })).await?))
}

/// Yalnızca hata ayıklama derlemesi: gerçek yanıtları ayrıştırıp sayıları günlüğe yazar.
/// Başlıklar gibi kişisel içerik günlüğe girmez.
#[cfg(debug_assertions)]
pub async fn self_check(app: &AppHandle) {
    const PAGES: [(&str, &str); 8] = [
        ("ana sayfa", "FEmusic_home"),
        ("keşfet", "FEmusic_explore"),
        ("kitaplık", "FEmusic_library_landing"),
        ("beğenilenler", "VLLM"),
        ("geçmiş", "FEmusic_history"),
        ("sanatçı", "UCeHch28L__s_rBqZAqKa0zA"),
        ("albüm", "MPREb_WINQRepcZuX"),
        ("liste", "VLRDCLAK5uy_kU6iew6hnFmZF_pJzm7eqQlp7puLBF4uA"),
    ];
    let log = |name: &str, result: &Result<Page>| match result {
        Ok(page) => {
            let items: Vec<_> = page.shelves.iter().flat_map(|shelf| &shelf.items).collect();
            tracing::info!(
                name,
                header = page.header.is_some(),
                chips = page.chips.len(),
                shelves = page.shelves.len(),
                items = items.len(),
                without_target = items.iter().filter(|i| i.video_id.is_none() && i.link.is_none()).count(),
                without_thumbnail = items.iter().filter(|i| i.thumbnail.is_none()).count(),
                continues = page.continuation.is_some(),
                "içerik denemesi"
            );
        }
        Err(error) => tracing::error!(name, %error, "içerik denemesi başarısız"),
    };
    for (name, browse_id) in PAGES {
        let result = page(app, browse_id, None).await;
        log(name, &result);
        if let Ok(Page { continuation: Some(token), .. }) = &result {
            log(&format!("{name} devamı"), &continuation(app, token).await);
        }
    }
    log("arama", &search(app, "mabel matiz", None).await);
    match suggestions(app, "mabel").await {
        Ok(found) => tracing::info!(count = found.len(), "öneri denemesi"),
        Err(error) => tracing::error!(%error, "öneri denemesi başarısız"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_reach_their_own_request_and_dropped_requests_are_forgotten() {
        let requests = Requests::default();
        let (first, mut first_reply) = requests.register();
        let (second, mut second_reply) = requests.register();
        requests.resolve(second.id, Ok(json!(2)));
        assert_eq!(second_reply.try_recv().ok(), Some(Ok(json!(2))));
        assert!(first_reply.try_recv().is_err());
        let id = first.id;
        drop(first);
        requests.resolve(id, Ok(json!(1)));
        assert!(requests.lock().is_empty());
    }
}
