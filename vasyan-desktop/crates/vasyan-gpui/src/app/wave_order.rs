//! The fan follows the live desktop queue. Only confirmed starts belong on the left.
use super::{RepeatMode, VasyanApp};
use vasyan_core::models::Track;

#[derive(Default)]
pub(super) struct WaveHistory {
    played: Vec<usize>,
}

impl WaveHistory {
    pub(super) fn clear(&mut self) {
        self.played.clear();
    }

    // If we go back, the songs ahead of the playhead are upcoming again.
    // Wrapping at the end of a queue, however, keeps the end of the last lap.
    fn before(&self, current: usize, len: usize, repeat: RepeatMode) -> &[usize] {
        let last = self.played.last().copied();
        let wraps = repeat == RepeatMode::All && current == 0 && last == len.checked_sub(1);
        if !wraps && last.is_some_and(|i| current <= i) {
            if let Some(pos) = self.played.iter().rposition(|&i| i == current) {
                return &self.played[..pos];
            }
        }
        &self.played
    }

    pub(super) fn started(&mut self, current: usize, len: usize, repeat: RepeatMode) {
        if self.played.last() == Some(&current) {
            return;
        }
        self.played
            .truncate(self.before(current, len, repeat).len());
        self.played.retain(|&i| i != current);
        self.played.push(current);
    }

    pub(super) fn inserted(&mut self, at: usize) {
        for i in &mut self.played {
            if *i >= at {
                *i += 1;
            }
        }
    }

    pub(super) fn reordered(&mut self, before: &[Track], after: &[Track]) {
        // A shuffle starts a new ordering. Carry over just the two heard
        // neighbours and the current song, preserving duplicate occurrences.
        self.played.drain(..self.played.len().saturating_sub(3));
        self.played.retain_mut(|i| {
            let Some(song) = before.get(*i) else {
                return false;
            };
            let occurrence = before[..*i].iter().filter(|t| t.id == song.id).count();
            let Some((new, _)) = after
                .iter()
                .enumerate()
                .filter(|(_, t)| t.id == song.id)
                .nth(occurrence)
            else {
                return false;
            };
            *i = new;
            true
        });
    }

    // Front to back: centre, left, right, far left, far right. Never
    // compact missing slots or deduplicate by album/cover URL.
    fn slots(&self, current: usize, len: usize, repeat: RepeatMode) -> [Option<usize>; 5] {
        let mut previous = self
            .before(current, len, repeat)
            .iter()
            .rev()
            .copied()
            .filter(|&i| i < len && i != current);
        let next = |step: usize| {
            if step >= len || repeat == RepeatMode::One {
                return None;
            }
            let index = current + step;
            (index < len || repeat == RepeatMode::All).then(|| index % len)
        };
        [
            Some(current),
            previous.next(),
            next(1),
            previous.next(),
            next(2),
        ]
    }
}

impl VasyanApp {
    pub(crate) fn wave_slots(&self) -> Option<[Option<usize>; 5]> {
        let current = self.current_index?;
        if !self.is_wave_active || current >= self.queue.len() {
            return None;
        }
        Some(
            self.wave_history
                .slots(current, self.queue.len(), self.repeat_mode),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RepeatMode::*;
    #[test]
    fn wave_shuffle_keeps_listens_and_uses_the_reordered_future() {
        let song = |id: &str| Track {
            id: id.into(),
            title: id.into(),
            artists: vec![],
            album: None,
            duration_ms: 0,
            cover: None,
        };
        let old = ["a", "b", "c", "d", "e"].map(song);
        let shuffled = ["c", "d", "e", "b", "a"].map(song);
        let mut h = WaveHistory::default();
        for i in 0..3 {
            h.started(i, old.len(), Off);
        }
        h.reordered(&old, &shuffled);
        let ids = h
            .slots(0, shuffled.len(), Off)
            .map(|i| shuffled[i.unwrap()].id.as_str());
        assert_eq!(ids, ["c", "b", "d", "a", "e"]);
        h.clear();
        assert_eq!(h.slots(0, 1, Off), [Some(0), None, None, None, None]);
    }

    #[test]
    fn wave_centres_first_track_and_skips_failed_starts() {
        let mut h = WaveHistory::default();
        assert_eq!(h.slots(0, 5, Off), [Some(0), None, Some(1), None, Some(2)]);
        h.started(0, 5, Off);
        // Track 1 never started. It must not be presented as a previous listen.
        h.started(2, 5, Off);
        assert_eq!(
            h.slots(2, 5, Off),
            [Some(2), Some(0), Some(3), None, Some(4)]
        );
        h.started(3, 5, Off);
        assert_eq!(
            h.slots(3, 5, Off),
            [Some(3), Some(2), Some(4), Some(0), None]
        );
        h.started(2, 5, Off);
        assert_eq!(
            h.slots(2, 5, Off),
            [Some(2), Some(0), Some(3), None, Some(4)]
        );
    }

    #[test]
    fn wave_repeat_and_refill_keep_the_current_slot_fixed() {
        let mut h = WaveHistory::default();
        h.started(0, 3, Off);
        h.started(1, 3, Off);
        h.started(2, 3, Off);
        assert_eq!(h.slots(2, 3, Off), [Some(2), Some(1), None, Some(0), None]);
        assert_eq!(
            h.slots(2, 6, Off),
            [Some(2), Some(1), Some(3), Some(0), Some(4)]
        );
        assert_eq!(
            h.slots(2, 3, All),
            [Some(2), Some(1), Some(0), Some(0), Some(1)]
        );
        h.started(0, 3, All);
        assert_eq!(h.slots(0, 3, One), [Some(0), Some(2), None, Some(1), None]);
        h.inserted(1);
        assert_eq!(
            h.slots(0, 4, Off),
            [Some(0), Some(3), Some(1), Some(2), Some(2)]
        );
    }
}
