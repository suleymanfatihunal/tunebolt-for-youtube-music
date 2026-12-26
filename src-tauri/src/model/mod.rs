//! Arayüz, çekirdek ve motor arasındaki ortak sözleşmeler.

pub mod content;

use serde::{Deserialize, Serialize};

use content::{LikeStatus, PlayTarget};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSnapshot {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub artwork: Option<String>,
    pub playing: bool,
    pub ad_playing: bool,
    pub position: f64,
    pub duration: f64,
    pub volume: u8,
    pub muted: bool,
    pub ready: bool,
    /// Oynatıcı yüklenmeden önce de içerik istenebilir.
    pub content_ready: bool,
    pub logged_in: bool,
    /// Çalan şarkının oyu; site henüz bildirmediyse boş.
    pub like: Option<LikeStatus>,
    /// Sitenin oynatıcısında görüntü var: klip ya da reklam.
    #[serde(default)]
    pub video_shown: bool,
    /// Çalan parçanın hem şarkı hem video sürümü var.
    #[serde(default)]
    pub can_switch: bool,
    #[serde(default)]
    pub video_mode: bool,
    /// Google'ın oturum sayfası açık; bunu köprü değil çekirdek belirler.
    #[serde(skip_deserializing)]
    pub signing_in: bool,
}

/// Ana pencerede, mantıksal piksel olarak bir alan.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub fn is_valid(&self) -> bool {
        [self.x, self.y, self.width, self.height].iter().all(|value| value.is_finite())
            && self.width >= 1.0
            && self.height >= 1.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RepeatMode {
    All,
    One,
    #[default]
    #[serde(other)]
    None,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub video_id: Option<String>,
    /// Aynı parçanın diğer sürümü (şarkı ya da video); site hesabın tercihine göre bunu çalabilir.
    pub counterpart_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub thumbnail: Option<String>,
    pub duration: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    pub items: Vec<QueueItem>,
    /// Otomatik oynatmanın ekleyeceği şarkılar.
    pub automix: Vec<QueueItem>,
    /// Önce `items`, sonra `automix` sayılarak çalan sıranın yeri.
    pub selected: Option<usize>,
    pub repeat: RepeatMode,
    pub shuffle: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineReport {
    /// Süreler ve köprünün kendiliğinden düzelttiği durumlar; yalnızca günlüğe yazılır.
    #[serde(default)]
    pub notice: Option<String>,
    pub snapshot: PlayerSnapshot,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineHealth {
    pub heartbeats: u64,
    pub longest_gap_ms: u64,
    pub stalled_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlayerCommand {
    Play,
    Pause,
    Next,
    Previous,
    Seek {
        seconds: f64,
    },
    SetVolume {
        volume: u8,
    },
    Open {
        #[serde(flatten)]
        target: PlayTarget,
    },
    ToggleShuffle,
    CycleRepeat,
    ToggleMute,
    /// Aynı parçanın video ya da şarkı sürümüne geçer.
    SetVideoMode {
        video: bool,
    },
    /// Kuyruktaki (sonra otomatik oynatmadaki) sıraya atlar. Kuyruk o sırada değiştiyse `video_id` esas alınır.
    PlayQueueItem {
        index: usize,
        video_id: Option<String>,
    },
    /// Şarkıyı, albümü veya listeyi çalan şarkının ardına ya da kuyruğun sonuna ekler.
    AddToQueue {
        #[serde(flatten)]
        target: PlayTarget,
        next: bool,
    },
    RemoveFromQueue {
        index: usize,
        video_id: Option<String>,
    },
    MoveInQueue {
        index: usize,
        to: usize,
        video_id: Option<String>,
    },
}

impl PlayerCommand {
    /// Motora gitmeden önce değer aralıklarını denetler.
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Seek { seconds } => seconds.is_finite() && *seconds >= 0.0,
            Self::SetVolume { volume } => *volume <= 100,
            Self::Open { target } | Self::AddToQueue { target, .. } => {
                let is_id = |id: &String| {
                    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                };
                (target.video_id.is_some() || target.playlist_id.is_some())
                    && target.video_id.as_ref().is_none_or(|id| id.len() == 11 && is_id(id))
                    && target.playlist_id.as_ref().is_none_or(is_id)
                    && target.video_type.as_ref().is_none_or(is_id)
            }
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(video_id: Option<&str>, playlist_id: Option<&str>) -> PlayerCommand {
        let target = PlayTarget {
            video_id: video_id.map(Into::into),
            playlist_id: playlist_id.map(Into::into),
            ..Default::default()
        };
        PlayerCommand::Open { target }
    }

    #[test]
    fn the_site_cannot_claim_to_be_the_sign_in_page() {
        let mut json = serde_json::to_value(PlayerSnapshot::default()).unwrap_or_default();
        json["signingIn"] = true.into();
        assert_eq!(serde_json::from_value::<PlayerSnapshot>(json).ok(), Some(PlayerSnapshot::default()));
    }

    #[test]
    fn unknown_repeat_modes_fall_back_to_off() {
        let parse = |text: &str| serde_json::from_str::<RepeatMode>(text).ok();
        assert_eq!((parse("\"ONE\""), parse("\"NEW\"")), (Some(RepeatMode::One), Some(RepeatMode::None)));
    }

    #[test]
    fn commands_use_the_bridge_wire_format() {
        let json = serde_json::to_value(open(Some("OW666AK0_YA"), Some("RDAMVM"))).ok();
        let expected = serde_json::json!({
            "kind": "open", "videoId": "OW666AK0_YA", "playlistId": "RDAMVM", "params": null, "videoType": null
        });
        assert_eq!(json, Some(expected));
        // Arayüz boş alanları göndermeyebilir.
        let parsed: Option<PlayerCommand> = serde_json::from_str(r#"{"kind":"open","videoId":"OW666AK0_YA"}"#).ok();
        assert_eq!(parsed, Some(open(Some("OW666AK0_YA"), None)));
        let json = serde_json::to_value(PlayerCommand::SetVolume { volume: 40 }).ok();
        assert_eq!(json, Some(serde_json::json!({"kind": "setVolume", "volume": 40})));
    }

    #[test]
    fn rejects_out_of_range_values() {
        assert!(!open(Some("a\");x(\""), None).is_valid());
        assert!(!PlayerCommand::Seek { seconds: f64::NAN }.is_valid());
        assert!(!PlayerCommand::SetVolume { volume: 101 }.is_valid());
        assert!(!open(None, None).is_valid());
        assert!(!open(Some("OW666AK0_YA"), Some("bad id")).is_valid());
        assert!(open(Some("OW666AK0_YA"), None).is_valid());
        assert!(open(None, Some("OLAK5uy_x")).is_valid());
    }
}
