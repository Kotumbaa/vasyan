//! Cumulative snapshots. Seeking moves the cursor but contributes no listening time.
use crate::models::Track;
use serde::Serialize;
use uuid::Uuid;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackEvent {
    playback_session_id: String,
    listening_session_id: String,
    track_id: String,
    track_snapshot: Track,
    track_duration_ms: u64,
    played_duration_ms: u64,
    completion_rate: f64,
    completed: bool,
    skipped: bool,
    loop_count: u32,
    has_seek_backward: bool,
    event_type: &'static str,
    #[serde(skip)]
    pub(crate) final_snapshot: bool,
}

pub struct Listening {
    session: String,
    active: Option<PlaybackEvent>,
    cursor: u64,
    reported: u64,
}

impl Default for Listening {
    fn default() -> Self {
        Self {
            session: Uuid::new_v4().to_string(),
            active: None,
            cursor: 0,
            reported: 0,
        }
    }
}

impl Listening {
    pub fn start(&mut self, track: Track, duration: u64) -> PlaybackEvent {
        self.cursor = 0;
        self.reported = 0;
        let event = PlaybackEvent {
            playback_session_id: self.session.clone(),
            listening_session_id: Uuid::new_v4().to_string(),
            track_id: track.id.clone(),
            track_snapshot: track,
            track_duration_ms: duration,
            played_duration_ms: 0,
            completion_rate: 0.0,
            completed: false,
            skipped: false,
            loop_count: 0,
            has_seek_backward: false,
            event_type: "start",
            final_snapshot: false,
        };
        self.active = Some(event.clone());
        event
    }

    pub fn seek(&mut self, position: u64) {
        if let Some(e) = self.active.as_mut() {
            e.has_seek_backward |= position < self.cursor;
        }
        self.cursor = position;
    }

    fn advance(&mut self, position: u64) -> Option<&mut PlaybackEvent> {
        let e = self.active.as_mut()?;
        e.played_duration_ms = e.played_duration_ms.saturating_add(position.saturating_sub(self.cursor));
        self.cursor = position;
        if e.track_duration_ms > 0 {
            e.completion_rate = (e.played_duration_ms as f64 / e.track_duration_ms as f64).min(1.0);
        }
        Some(e)
    }

    pub fn progress(&mut self, position: u64, flush: bool) -> Option<PlaybackEvent> {
        let reported = self.reported;
        let e = self.advance(position)?;
        if e.played_duration_ms - reported < if flush { 1 } else { 30_000 } {
            return None;
        }
        e.event_type = "progress";
        let snapshot = e.clone();
        self.reported = snapshot.played_duration_ms;
        Some(snapshot)
    }

    pub fn finish(&mut self, position: u64, finished: bool, repeat: bool) -> Option<PlaybackEvent> {
        self.advance(position)?;
        let mut e = self.active.take()?;
        e.final_snapshot = true;
        e.completed = e.completion_rate >= 0.9 || (finished && e.track_duration_ms == 0);
        // A partial listen is useful history. Only an early manual change is
        // negative feedback, never a natural end or most of a short song.
        e.skipped = !finished && !repeat && !e.completed
            && e.played_duration_ms < 30_000 && e.completion_rate < 0.5;
        e.loop_count = u32::from(repeat);
        e.event_type = if repeat {
            "repeat"
        } else if e.completed {
            "complete"
        } else if e.skipped {
            "skip"
        } else {
            "progress"
        };
        Some(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_server_gets_only_the_final_snapshot_even_for_partial_listens() {
        let track = serde_json::from_str(r#"{"id":"a","title":"A"}"#).unwrap();
        let mut log = Listening::default();
        assert!(!log.start(track, 200_000).final_snapshot);
        assert!(!log.progress(30_000, false).unwrap().final_snapshot);
        let last = log.finish(40_000, false, false).unwrap();
        assert_eq!(last.event_type, "progress");
        assert!(last.final_snapshot);
        assert!(serde_json::to_value(last).unwrap().get("finalSnapshot").is_none());
    }
    #[test]
    fn only_a_short_manual_listen_is_a_skip() {
        let track: Track = serde_json::from_str(r#"{"id":"a","title":"A"}"#).unwrap();
        let mut log = Listening::default();
        for (duration, played, ended, expected) in [
            (200_000, 29_999, false, "skip"),
            (200_000, 30_000, false, "progress"),
            (200_000, 160_000, false, "progress"),
            (20_000, 16_000, false, "progress"),
            (200_000, 10_000, true, "progress"),
            (200_000, 192_000, false, "complete"),
            (0, 20_000, true, "complete"),
        ] {
            log.start(track.clone(), duration);
            let event = log.finish(played, ended, false).unwrap();
            assert_eq!(event.event_type, expected);
            assert_eq!(event.skipped, expected == "skip");
            assert!(log.finish(played, ended, false).is_none());
        }
    }

    #[test]
    fn listening_counts_audio_not_seeks_and_emits_one_terminal_event() {
        let track: Track = serde_json::from_str(r#"{"id":"a","title":"A","durationMs":100000}"#).unwrap();
        let mut log = Listening::default();
        let first = log.start(track.clone(), 100_000);
        assert!(log.progress(10_000, false).is_none());
        log.seek(80_000);
        let skip = log.finish(81_000, false, false).unwrap();
        assert_eq!(skip.played_duration_ms, 11_000);
        assert!(skip.skipped && !skip.completed);
        assert!(log.finish(81_000, true, false).is_none());
        let next = log.start(track, 100_000);
        assert_eq!(first.playback_session_id, next.playback_session_id);
        assert_ne!(first.listening_session_id, next.listening_session_id);
        assert_eq!(log.progress(30_000, false).unwrap().event_type, "progress");
        log.seek(5_000);
        let repeat = log.finish(100_000, true, true).unwrap();
        assert!(repeat.completed && repeat.has_seek_backward && !repeat.skipped);
        assert_eq!(repeat.loop_count, 1);
        assert_eq!(serde_json::to_value(repeat).unwrap()["completionRate"], 1.0);
    }
}
