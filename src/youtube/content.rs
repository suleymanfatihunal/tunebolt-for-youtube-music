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
    /// Podcast bölümü.
    Episode,
    /// Yalnızca bir sayfaya götüren düğme (ruh hali, tür, keşfet başlığı).
    Button,
    #[default]
    Other,
}

/// Oturumu açık olan hesap.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub name: String,
    /// Kanal adı (`@…`) veya e-posta.
    pub detail: Option<String>,
    pub photo: Option<String>,
}

/// Kullanıcının bir şarkı, albüm veya liste için verdiği oy. Albüm ve listede beğeni, kitaplığa kaydetmektir.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LikeStatus {
    Like,
    Dislike,
    #[default]
    #[serde(other)]
    Indifferent,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Privacy {
    Public,
    Unlisted,
    #[default]
    #[serde(other)]
    Private,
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
    /// Şarkı mı klip mi (`MUSIC_VIDEO_TYPE_…`). Bilinmezse site önce klibi yükleyip sonra şarkıya dönüyor.
    pub video_type: Option<String>,
}

/// Oynatıcı sayfasındaki sekmelerin sayfa kimlikleri.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackTabs {
    pub lyrics: Option<String>,
    pub related: Option<String>,
    pub track: Option<Track>,
}

/// Zamanlı sözleri aramak için şarkının künyesi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub title: String,
    /// Birden çok sanatçı varsa ilki.
    pub artist: String,
    pub duration: u32,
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
    #[serde(default)]
    pub video_type: Option<String>,
    pub link: Option<PageLink>,
    pub duration: Option<String>,
    pub index: Option<String>,
    pub explicit: bool,
    pub like: Option<LikeStatus>,
    /// Şarkının bu listedeki yeri; aynı şarkı bir listede birden çok kez bulunabilir.
    pub set_video_id: Option<String>,
    /// Düğmenin sol kenarındaki renk (`#rrggbb`).
    #[serde(default)]
    pub color: Option<String>,
    /// Düğmenin simgesi; sitenin simge adı.
    #[serde(default)]
    pub icon: Option<String>,
    /// "Hızlı arama"ya sabitlenmiş.
    #[serde(default)]
    pub pinned: bool,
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
    /// Adı kapağın üstünde yazan kartlar ("Hızlı arama"); sayfa sayfa kayar.
    SpeedDial,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shelf {
    pub layout: ShelfLayout,
    pub title: Option<String>,
    pub strapline: Option<String>,
    pub more: Option<PageLink>,
    /// `more` düğmesinin yazısı ("Daha fazla", "Geçmiş").
    #[serde(default)]
    pub more_label: Option<String>,
    /// "Tümünü oynat" düğmesi.
    #[serde(default)]
    pub play_all: Option<PlayTarget>,
    /// "Sırala" menüsü; sıralanamayan raflarda boştur.
    #[serde(default)]
    pub sorts: Vec<SortOption>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortOption {
    pub label: String,
    pub selected: bool,
    /// Listenin bu sırayla yeniden istenmesi için belirteç.
    pub token: Option<String>,
    /// Kullanıcının kendi listesinde sıra, listenin bir ayarıdır ve düzenleme isteğiyle değişir.
    pub edit: Option<PlaylistEdit>,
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
    pub library: Option<LibraryState>,
    pub subscription: Option<Subscription>,
    /// Yalnızca kullanıcının kendi listesinde dolu.
    pub editable: Option<EditablePlaylist>,
    /// Listeyi oluşturan kişi.
    #[serde(default)]
    pub owner: Option<Owner>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Owner {
    pub name: String,
    pub photo: Option<String>,
    pub browse_id: Option<String>,
}

/// Albüm veya listenin kitaplıkta olup olmadığı.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryState {
    pub playlist_id: String,
    pub saved: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub channel_id: String,
    pub subscribed: bool,
    pub count: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditablePlaylist {
    pub playlist_id: String,
    pub privacy: Privacy,
}

/// "Oynatma listesine kaydet" penceresindeki bir liste.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistOption {
    pub playlist_id: String,
    pub title: String,
    pub detail: Option<String>,
    pub thumbnail: Option<String>,
    pub contains: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlaylistEdit {
    Add {
        video_id: String,
    },
    Remove {
        video_id: String,
        set_video_id: String,
    },
    /// Şarkıyı listedeki her yerinden çıkarır.
    RemoveEvery {
        video_id: String,
    },
    /// `before` boşsa listenin sonuna taşır.
    Move {
        set_video_id: String,
        before: Option<String>,
    },
    Details {
        title: String,
        description: String,
        privacy: Privacy,
    },
    /// Elle, eklenme zamanına veya oya göre; sayılar sitenindir.
    Order {
        value: u64,
    },
    /// Başlık, sanatçı veya albüme göre.
    SortPreference {
        value: u64,
    },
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
    /// `continuation` bitince istenecek bölümler (uzun listenin ardından gelen öneriler).
    #[serde(default)]
    pub after: Option<String>,
}

/// Arama kutusuna yazarken gelen öneriler.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Suggestions {
    pub texts: Vec<String>,
    /// Aramadan doğrudan açılabilen şarkı, sanatçı ve albümler
    pub items: Vec<Item>,
}

/// Sıradaki bir şarkı.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueueTrack {
    pub video_id: String,
    pub title: String,
    pub artists: Vec<Credit>,
    pub album: Option<Credit>,
    /// Saniye
    pub duration: u32,
    pub thumbnail: Option<String>,
    pub video_type: Option<String>,
    /// Aynı kaydın öbür hali: şarkının klibi ya da klibin şarkısı.
    pub counterpart: Option<Box<QueueTrack>>,
}

impl QueueTrack {
    pub fn artist_line(&self) -> String {
        self.artists.iter().map(|artist| artist.name.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// Kaydın öbür haline (klip ya da şarkı) geçer.
    pub fn swap(&mut self) -> bool {
        let Some(other) = self.counterpart.take() else { return false };
        let this = std::mem::replace(self, *other);
        self.counterpart = Some(Box::new(this));
        true
    }

    /// Kapağı kare olan, görüntüsüz kayıt mı.
    pub fn is_song(&self) -> bool {
        self.video_type.as_deref() == Some("MUSIC_VIDEO_TYPE_ATV")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credit {
    pub name: String,
    pub browse_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueuePage {
    pub tracks: Vec<QueueTrack>,
    /// Çalınması istenen şarkının listedeki yeri.
    pub selected: usize,
    pub playlist_id: Option<String>,
    pub continuation: Option<String>,
    /// Liste bitince sürecek radyo.
    pub autoplay: Option<PlayTarget>,
    pub tabs: TrackTabs,
}
