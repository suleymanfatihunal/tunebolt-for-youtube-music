//! Sayfa içeriği: arayüzün çizdiği, YouTube'un yanıt biçiminden bağımsız modeller.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Track,
    Album,
    Artist,
    Playlist,
    Podcast,
    #[default]
    Other,
}

/// Bir metin parçası; tıklanabiliyorsa gideceği sayfayla birlikte.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRun {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub browse_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageLink {
    pub browse_id: String,
    pub params: Option<String>,
}

/// Çalınacak şey: bir şarkı, bir liste veya ikisi. `params` karışık çalma gibi seçenekleri taşır.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayTarget {
    pub video_id: Option<String>,
    pub playlist_id: Option<String>,
    pub params: Option<String>,
}

/// Oynatıcı sayfasındaki sekmelerin sayfa kimlikleri.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackTabs {
    pub lyrics: Option<String>,
    pub related: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    pub text: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub kind: ItemKind,
    pub title: String,
    /// Başlıktan sonraki sütunlar (sanatçı, dinlenme, albüm) veya kartın alt yazısı.
    pub columns: Vec<Vec<TextRun>>,
    pub thumbnail: Option<String>,
    pub video_id: Option<String>,
    pub playlist_id: Option<String>,
    pub link: Option<PageLink>,
    pub duration: Option<String>,
    pub index: Option<String>,
    pub explicit: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShelfLayout {
    #[default]
    List,
    Carousel,
    RowCarousel,
    Grid,
    TopResult,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shelf {
    pub layout: ShelfLayout,
    pub title: Option<String>,
    pub strapline: Option<String>,
    pub more: Option<PageLink>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageHeader {
    pub kind: ItemKind,
    pub title: String,
    pub strapline: Vec<TextRun>,
    pub subtitle: Vec<TextRun>,
    pub second_subtitle: Vec<TextRun>,
    pub description: Option<String>,
    pub thumbnail: Option<String>,
    pub play: Option<PlayTarget>,
    pub shuffle: Option<PlayTarget>,
    pub radio: Option<PlayTarget>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chip {
    pub label: String,
    pub selected: bool,
    pub params: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub header: Option<PageHeader>,
    pub chips: Vec<Chip>,
    pub shelves: Vec<Shelf>,
    /// Sayfanın devamını istemek için belirteç.
    pub continuation: Option<String>,
}
