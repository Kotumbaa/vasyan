use crate::models::Track;
use serde::Serialize;
use std::collections::{HashSet, VecDeque};

const MAX_WAVE_EXCLUDE_IDS: usize = 150;
const WAVE_REFILL_THRESHOLD: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RepeatMode {
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueSnapshot {
    pub tracks: Vec<Track>,
    pub current_index: Option<usize>,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
    pub wave_active: bool,
    pub wave_vibe: String,
}

/// Cross-platform playback queue and "My Wave" state machine shared by Desktop, Android, and iOS.
pub struct PlaybackCore {
    tracks: Vec<Track>,
    current_index: Option<usize>,
    shuffle: bool,
    repeat_mode: RepeatMode,
    wave_active: bool,
    wave_vibe: String,
    wave_history: VecDeque<String>,
    rng_state: u64,
}

impl Default for PlaybackCore {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackCore {
    pub fn new() -> Self {
        Self {
            tracks: Vec::new(),
            current_index: None,
            shuffle: false,
            repeat_mode: RepeatMode::Off,
            wave_active: false,
            wave_vibe: "all".to_string(),
            wave_history: VecDeque::new(),
            rng_state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    fn next_rand_usize(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        // Xorshift64* (deterministic, zero external crate overhead)
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D)) as usize) % upper
    }

    fn record_history(&mut self, track_id: &str) {
        if self.wave_history.back().map(String::as_str) == Some(track_id) {
            return;
        }
        self.wave_history.push_back(track_id.to_string());
        while self.wave_history.len() > MAX_WAVE_EXCLUDE_IDS {
            self.wave_history.pop_front();
        }
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            tracks: self.tracks.clone(),
            current_index: self.current_index,
            shuffle: self.shuffle,
            repeat_mode: self.repeat_mode,
            wave_active: self.wave_active,
            wave_vibe: self.wave_vibe.clone(),
        }
    }

    pub fn current_track(&self) -> Option<Track> {
        self.current_index.and_then(|i| self.tracks.get(i).cloned())
    }

    pub fn set_queue(&mut self, tracks: Vec<Track>, start_index: usize) -> Option<Track> {
        self.wave_active = false;
        self.tracks = tracks;
        if self.tracks.is_empty() {
            self.current_index = None;
            return None;
        }
        let idx = start_index.min(self.tracks.len() - 1);
        self.current_index = Some(idx);
        let track = self.tracks[idx].clone();
        self.record_history(&track.id);
        Some(track)
    }

    /// GPUI shuffles the queue itself. Follow its indices without starting a
    /// new session or recording the same listen again.
    pub fn sync_queue_order(&mut self, tracks: &[Track], current: usize) {
        self.tracks.clear();
        self.tracks.extend_from_slice(tracks);
        self.current_index = (current < tracks.len()).then_some(current);
    }

    pub fn play_index(&mut self, index: usize) -> Option<Track> {
        if index >= self.tracks.len() {
            return None;
        }
        self.current_index = Some(index);
        let track = self.tracks[index].clone();
        self.record_history(&track.id);
        Some(track)
    }

    pub fn next_track(&mut self, manual: bool) -> Option<Track> {
        if self.tracks.is_empty() {
            return None;
        }
        let cur = self.current_index.unwrap_or(0);
        if !manual && self.repeat_mode == RepeatMode::One {
            return self.tracks.get(cur).cloned();
        }

        let next_idx = if self.shuffle && self.tracks.len() > 1 {
            let mut pick = self.next_rand_usize(self.tracks.len());
            if pick == cur {
                pick = (pick + 1) % self.tracks.len();
            }
            Some(pick)
        } else if cur + 1 < self.tracks.len() {
            Some(cur + 1)
        } else if self.repeat_mode == RepeatMode::All || (manual && self.tracks.len() > 1) {
            Some(0)
        } else {
            None
        }?;

        self.current_index = Some(next_idx);
        let track = self.tracks[next_idx].clone();
        self.record_history(&track.id);
        Some(track)
    }

    pub fn prev_track(&mut self) -> Option<Track> {
        if self.tracks.is_empty() {
            return None;
        }
        let cur = self.current_index.unwrap_or(0);
        let prev_idx = if cur > 0 {
            cur - 1
        } else if self.repeat_mode == RepeatMode::All {
            self.tracks.len() - 1
        } else {
            0
        };
        self.current_index = Some(prev_idx);
        let track = self.tracks[prev_idx].clone();
        self.record_history(&track.id);
        Some(track)
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        self.shuffle = !self.shuffle;
        self.shuffle
    }

    pub fn set_repeat_mode(&mut self, mode: RepeatMode) {
        self.repeat_mode = mode;
    }

    pub fn cycle_repeat_mode(&mut self) -> RepeatMode {
        self.repeat_mode = self.repeat_mode.cycle();
        self.repeat_mode
    }

    pub fn add_to_queue(&mut self, track: Track) {
        self.tracks.push(track);
        if self.current_index.is_none() {
            self.current_index = Some(0);
        }
    }

    pub fn play_next(&mut self, track: Track) {
        match self.current_index {
            Some(cur) if cur + 1 <= self.tracks.len() => {
                self.tracks.insert(cur + 1, track);
            }
            _ => {
                self.tracks.push(track);
                if self.current_index.is_none() {
                    self.current_index = Some(0);
                }
            }
        }
    }

    pub fn remove_at(&mut self, index: usize) {
        if index >= self.tracks.len() {
            return;
        }
        self.tracks.remove(index);
        if self.tracks.is_empty() {
            self.current_index = None;
            return;
        }
        if let Some(cur) = self.current_index {
            if index < cur {
                self.current_index = Some(cur - 1);
            } else if index == cur {
                self.current_index = Some(cur.min(self.tracks.len() - 1));
            }
        }
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
        self.current_index = None;
        self.wave_active = false;
    }

    pub fn start_wave(&mut self, vibe: String, initial_tracks: Vec<Track>) -> Option<Track> {
        self.wave_active = true;
        self.wave_vibe = vibe;
        self.tracks = initial_tracks;
        if self.tracks.is_empty() {
            self.current_index = None;
            return None;
        }
        self.current_index = Some(0);
        let track = self.tracks[0].clone();
        self.record_history(&track.id);
        Some(track)
    }

    pub fn append_wave_tracks(&mut self, incoming: Vec<Track>) -> usize {
        let mut existing: HashSet<String> = self.tracks.iter().map(|t| t.id.clone()).collect();
        let mut added = 0;
        for t in incoming {
            if existing.insert(t.id.clone()) {
                self.tracks.push(t);
                added += 1;
            }
        }
        added
    }

    pub fn needs_wave_refill(&self) -> bool {
        if !self.wave_active {
            return false;
        }
        let Some(cur) = self.current_index else {
            return true;
        };
        let remaining = self.tracks.len().saturating_sub(cur + 1);
        remaining <= WAVE_REFILL_THRESHOLD
    }

    pub fn wave_exclude_ids(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for id in self.wave_history.iter().rev() {
            if seen.insert(id.clone()) {
                out.push(id.clone());
            }
            if out.len() >= MAX_WAVE_EXCLUDE_IDS {
                break;
            }
        }
        // A library queue may contain thousands of unplayed likes. Exclude
        // its listening history, not every track in the source collection.
        if !self.wave_active {
            return out;
        }
        for t in &self.tracks {
            if out.len() >= MAX_WAVE_EXCLUDE_IDS {
                break;
            }
            if seen.insert(t.id.clone()) {
                out.push(t.id.clone());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: &str) -> Track {
        Track {
            id: id.to_string(),
            title: format!("Track {id}"),
            artists: Vec::new(),
            album: None,
            duration_ms: 180_000,
            cover: None,
        }
    }

    #[test]
    fn queue_navigation_and_repeat_modes() {
        let mut core = PlaybackCore::new();
        let first = core.set_queue(vec![mk("a"), mk("b"), mk("c")], 0).unwrap();
        assert_eq!(first.id, "a");

        assert_eq!(core.next_track(false).unwrap().id, "b");
        core.set_repeat_mode(RepeatMode::One);
        assert_eq!(core.next_track(false).unwrap().id, "b");
        assert_eq!(core.next_track(true).unwrap().id, "c");

        core.set_repeat_mode(RepeatMode::Off);
        assert!(core.next_track(false).is_none());

        core.set_repeat_mode(RepeatMode::All);
        assert_eq!(core.next_track(false).unwrap().id, "a");
        assert_eq!(core.prev_track().unwrap().id, "c");
    }

    #[test]
    fn shuffled_wave_tracks_follow_the_displayed_order() {
        let mut core = PlaybackCore::new();
        core.start_wave("all".into(), vec![mk("a"), mk("b"), mk("c")]);
        core.sync_queue_order(&[mk("a"), mk("c"), mk("b")], 0);
        assert_eq!(core.play_index(1).unwrap().id, "c");
        assert_eq!(core.wave_exclude_ids()[..2], ["c", "a"]);
        assert!(core.needs_wave_refill());
    }

    #[test]
    fn restarting_wave_does_not_exclude_unplayed_library_tracks() {
        let mut core = PlaybackCore::new();
        core.set_queue(vec![mk("a"), mk("b")], 0);
        assert_eq!(core.wave_exclude_ids(), vec!["a"]);
        core.start_wave("all".into(), vec![mk("b"), mk("c")]);
        assert_eq!(core.wave_exclude_ids(), vec!["b", "a", "c"]);
    }

    #[test]
    fn play_next_remove_and_wave_refill() {
        let mut core = PlaybackCore::new();
        core.start_wave("energetic".to_string(), vec![mk("1"), mk("2"), mk("3"), mk("4")]);
        assert!(core.needs_wave_refill());
        let added = core.append_wave_tracks(vec![mk("3"), mk("5"), mk("6")]);
        assert_eq!(added, 2);
        assert!(core.needs_wave_refill());
        assert_eq!(core.append_wave_tracks(vec![mk("7"), mk("7")]), 1);
        assert!(!core.needs_wave_refill());

        core.play_next(mk("99"));
        assert_eq!(core.next_track(true).unwrap().id, "99");
        core.remove_at(0);
        assert_eq!(core.current_track().unwrap().id, "99");
        assert!(core.wave_exclude_ids().contains(&"99".to_string()));
    }
}
