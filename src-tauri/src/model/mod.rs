//! Arayüz, çekirdek ve motor arasındaki ortak sözleşmeler.

pub mod content;

use serde::{Deserialize, Serialize};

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
    pub logged_in: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineReport {
    pub ready: bool,
    pub snapshot: PlayerSnapshot,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineHealth {
    pub ready: bool,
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
    Seek { seconds: f64 },
    SetVolume { volume: u8 },
    Open { video_id: String },
}

impl PlayerCommand {
    /// Motora gitmeden önce değer aralıklarını denetler.
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Seek { seconds } => seconds.is_finite() && *seconds >= 0.0,
            Self::SetVolume { volume } => *volume <= 100,
            Self::Open { video_id } => {
                video_id.len() == 11 && video_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            }
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_use_the_bridge_wire_format() {
        let json = serde_json::to_value(PlayerCommand::Open { video_id: "OW666AK0_YA".into() }).ok();
        assert_eq!(json, Some(serde_json::json!({"kind": "open", "videoId": "OW666AK0_YA"})));
        let json = serde_json::to_value(PlayerCommand::SetVolume { volume: 40 }).ok();
        assert_eq!(json, Some(serde_json::json!({"kind": "setVolume", "volume": 40})));
    }

    #[test]
    fn rejects_out_of_range_values() {
        assert!(!PlayerCommand::Open { video_id: "a\");x(\"".into() }.is_valid());
        assert!(!PlayerCommand::Seek { seconds: f64::NAN }.is_valid());
        assert!(!PlayerCommand::SetVolume { volume: 101 }.is_valid());
        assert!(PlayerCommand::Open { video_id: "OW666AK0_YA".into() }.is_valid());
    }
}
