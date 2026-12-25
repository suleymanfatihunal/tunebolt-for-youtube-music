//! Motorun yaşam sinyallerini ölçer. Gizli pencerede yavaşlatmayı buradan görürüz.

use std::time::Instant;

use crate::model::{EngineHealth, EngineReport};

#[derive(Debug, Default)]
pub struct HealthMonitor {
    health: EngineHealth,
    last: Option<Beat>,
}

#[derive(Debug)]
struct Beat {
    at: Instant,
    video_id: Option<String>,
    playing: bool,
    position: f64,
}

impl HealthMonitor {
    pub fn record(&mut self, now: Instant, report: &EngineReport) {
        let snapshot = &report.snapshot;
        if let Some(last) = &self.last {
            let gap = u64::try_from(now.duration_since(last.at).as_millis()).unwrap_or(u64::MAX);
            self.health.longest_gap_ms = self.health.longest_gap_ms.max(gap);
            let same_track = last.video_id == snapshot.video_id;
            if last.playing && snapshot.playing && same_track && snapshot.position == last.position {
                self.health.stalled_ms += gap;
            }
        }
        self.health.ready = report.ready;
        self.health.heartbeats += 1;
        self.last = Some(Beat {
            at: now,
            video_id: snapshot.video_id.clone(),
            playing: snapshot.playing,
            position: snapshot.position,
        });
    }

    pub fn current(&self) -> EngineHealth {
        self.health.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::model::PlayerSnapshot;

    fn report(position: f64, playing: bool) -> EngineReport {
        EngineReport {
            ready: true,
            snapshot: PlayerSnapshot { video_id: Some("a".into()), playing, position, ..Default::default() },
            error: None,
        }
    }

    #[test]
    fn measures_gaps_and_stalls() {
        let start = Instant::now();
        let mut monitor = HealthMonitor::default();
        monitor.record(start, &report(1.0, true));
        monitor.record(start + Duration::from_secs(1), &report(2.0, true));
        monitor.record(start + Duration::from_secs(4), &report(2.0, true));
        let health = monitor.current();
        assert_eq!((health.heartbeats, health.longest_gap_ms, health.stalled_ms), (3, 3000, 3000));
    }

    #[test]
    fn paused_playback_is_not_a_stall() {
        let start = Instant::now();
        let mut monitor = HealthMonitor::default();
        monitor.record(start, &report(2.0, false));
        monitor.record(start + Duration::from_secs(1), &report(2.0, false));
        assert_eq!(monitor.current().stalled_ms, 0);
    }
}
