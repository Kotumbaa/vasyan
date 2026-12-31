use super::{DetailKind, RepeatMode, VasyanApp};
use crate::runtime;
use crate::views::components::TrackClickAction;
use gpui::Context;
use std::collections::HashSet;
use vasyan_core::models::Track;

fn resume_after_refill(ended_at: Option<usize>, current: Option<usize>, old_len: usize) -> bool {
    ended_at.is_some() && ended_at == current && ended_at == old_len.checked_sub(1)
}

#[test]
fn refill_resumes_only_the_exhausted_queue() {
    assert!(resume_after_refill(Some(2), Some(2), 3));
    assert!(!resume_after_refill(None, Some(2), 3)); // paused or still playing
    assert!(!resume_after_refill(Some(2), Some(1), 3));
    assert!(!resume_after_refill(Some(2), Some(2), 4));
    assert!(!resume_after_refill(None, None, 0));
}

#[cfg(target_os = "macos")]
enum WaveCommand {
    Start,
    Toggle,
    Next,
    Refill,
    Wait,
}

#[cfg(target_os = "macos")]
impl VasyanApp {
    fn wave_control(&self) -> (WaveCommand, &'static str) {
        use WaveCommand::*;
        if self.wave_loading || (self.is_wave_active && self.is_buffering) {
            return (Wait, "Подбираем…");
        }
        let retry = self.wave_error.is_some();
        if !self.is_wave_active || self.current_track().is_none() {
            return (Start, if retry { "Повторить" } else { "Слушать" });
        }
        if self.wave_ended_at.is_some() {
            // A song may have been queued manually after the last one finished.
            if self.current_index.is_some_and(|i| i + 1 < self.queue.len()) {
                return (Next, "Продолжить");
            }
            if self.wave_refilling {
                return (Wait, "Подбираем…");
            }
            return (Refill, if retry { "Повторить" } else { "Продолжить" });
        }
        // A background refill must not take transport controls away. Toggle also
        // retries the current track if its stream failed before playback began.
        if self.is_playing {
            (Toggle, "Пауза")
        } else if self.active_stream.is_none() {
            (Toggle, "Повторить")
        } else {
            (Toggle, "Продолжить")
        }
    }

    pub fn wave_action(&self) -> &'static str {
        self.wave_control().1
    }

    pub fn activate_wave(&mut self, cx: &mut Context<Self>) {
        match self.wave_control().0 {
            WaveCommand::Start => self.start_wave(cx),
            WaveCommand::Toggle => self.toggle_play_pause(cx),
            WaveCommand::Next => self.next_track(cx),
            WaveCommand::Refill => {
                self.wave_ended_at = self.current_index;
                self.request_wave(true, cx);
            }
            WaveCommand::Wait => {}
        }
    }
}

impl VasyanApp {
    pub(super) fn cancel_wave(&mut self) {
        #[cfg(target_os = "macos")]
        self.wave_history.clear();
        self.wave_ended_at = None;
        self.wave_generation = self.wave_generation.wrapping_add(1);
        self.wave_loading = false;
        self.wave_refilling = false;
        self.is_wave_active = false;
        self.wave_error = None;
    }

    pub fn set_wave_vibe(&mut self, vibe: String, cx: &mut Context<Self>) {
        if self.wave_vibe != vibe {
            self.wave_vibe = vibe;
            self.save_settings();
            if self.is_wave_active || self.wave_loading {
                self.request_wave(false, cx);
            }
            cx.notify();
        }
    }

    pub fn start_wave(&mut self, cx: &mut Context<Self>) {
        if !self.wave_loading && !self.wave_refilling {
            let retry_refill = self.is_wave_active && self.wave_error.is_some();
            self.request_wave(retry_refill, cx);
        }
    }

    pub(super) fn maybe_refill_wave(&mut self, index: usize, cx: &mut Context<Self>) {
        self.playback_core.play_index(index);
        if self.is_wave_active && !self.wave_loading && !self.wave_refilling
            && self.playback_core.needs_wave_refill()
        {
            self.request_wave(true, cx);
        }
    }

    fn request_wave(&mut self, refill: bool, cx: &mut Context<Self>) {
        self.wave_generation = self.wave_generation.wrapping_add(1);
        let generation = self.wave_generation;
        self.wave_loading = !refill;
        self.wave_refilling = refill;
        self.wave_error = None;
        cx.notify();
        let api = self.api.clone();
        let vibe = self.wave_vibe.clone();
        let exploration = self.wave_exploration;
        let mut exclude = self.playback_core.wave_exclude_ids();
        if let Some(current) = self.current_track() {
            if !exclude.contains(&current.id) {
                exclude.push(current.id.clone());
            }
        }
        cx.spawn(async move |this, cx| {
            let result = runtime::run_tokio(async move {
                let mut seen: HashSet<_> = exclude.iter().cloned().collect();
                let mut tracks = api.get_my_wave(&vibe, exclude, exploration).await?;
                tracks.retain(|t| !t.id.is_empty() && seen.insert(t.id.clone()));
                Ok::<_, String>(tracks)
            }).await;
            let _ = this.update(cx, |app, cx| {
                if app.wave_generation != generation || !app.logged_in {
                    return;
                }
                app.wave_loading = false;
                app.wave_refilling = false;
                let mut tracks = result.unwrap_or_default();
                if refill {
                    let existing: HashSet<_> = app.queue.iter().map(|t| t.id.as_str()).collect();
                    tracks.retain(|t| !existing.contains(t.id.as_str()));
                }
                if tracks.is_empty() {
                    if !refill {
                        app.is_wave_active = false;
                    }
                    app.wave_error = Some("Персональная подборка недоступна");
                } else if refill {
                    let first_new = app.queue.len();
                    let resume = resume_after_refill(
                        app.wave_ended_at.take(), app.current_index, first_new,
                    );
                    app.playback_core.append_wave_tracks(tracks.clone());
                    app.original_queue.extend(tracks.iter().cloned());
                    app.queue.extend(tracks);
                    if resume {
                        app.play_index(first_new, cx);
                    } else if let Some(cur) = app.current_index {
                        app.prefetch_upcoming_from(cur);
                    }
                    app.enqueue_missing_covers(cx);
                } else {
                    app.playback_core.start_wave(app.wave_vibe.clone(), tracks.clone());
                    #[cfg(target_os = "macos")]
                    app.wave_history.clear();
                    app.is_wave_active = true;
                    app.is_shuffled = false;
                    app.original_queue = tracks.clone();
                    app.queue = tracks;
                    app.play_index(0, cx);
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn handle_track_click(&mut self, action: TrackClickAction, cx: &mut Context<Self>) {
        match action {
            TrackClickAction::PlayPopular(idx) => {
                self.play_list(self.popular.clone(), idx, cx);
            }
            TrackClickAction::PlayHistory(idx) => {
                self.play_list(self.history_tracks.clone(), idx, cx);
            }
            TrackClickAction::PlayLiked(idx) => {
                self.play_list(self.liked_tracks.clone(), idx, cx);
            }
            TrackClickAction::PlayPlaylist(idx) => {
                self.play_list(self.playlist_tracks.clone(), idx, cx);
            }
            TrackClickAction::PlaySearch(idx) => {
                self.play_list(self.search_results.clone(), idx, cx);
            }
            TrackClickAction::PlayMix(mix_idx, idx) => {
                if let Some(mix) = self.mixes.get(mix_idx) {
                    self.play_list(mix.tracks.clone(), idx, cx);
                }
            }
            TrackClickAction::PlayDetail(idx) => {
                let tracks = self
                    .detail_stack
                    .last()
                    .and_then(|entry| match entry.kind {
                        DetailKind::Artist => entry.artist.as_ref().map(|a| a.tracks.clone()),
                        DetailKind::Album | DetailKind::Mix => {
                            entry.album.as_ref().map(|a| a.tracks.clone())
                        }
                    })
                    .unwrap_or_default();
                if !tracks.is_empty() {
                    self.play_list(tracks, idx, cx);
                }
            }
        }
    }

    pub fn play_next(&mut self, track: Track, cx: &mut Context<Self>) {
        if self.queue.is_empty() {
            self.play_list(vec![track], 0, cx);
            return;
        }
        self.playback_core.play_next(track.clone());
        let insert_idx = self
            .current_index
            .map(|i| (i + 1).min(self.queue.len()))
            .unwrap_or(0);
        self.queue.insert(insert_idx, track.clone());
        #[cfg(target_os = "macos")]
        self.wave_history.inserted(insert_idx);
        self.original_queue.push(track);
        if let Some(cur) = self.current_index {
            self.prefetch_upcoming_from(cur);
        }
        cx.notify();
    }

    pub fn add_to_queue(&mut self, track: Track, cx: &mut Context<Self>) {
        if self.queue.is_empty() {
            self.play_list(vec![track], 0, cx);
            return;
        }
        self.playback_core.add_to_queue(track.clone());
        self.queue.push(track.clone());
        self.original_queue.push(track);
        if let Some(cur) = self.current_index {
            if self.queue.len().saturating_sub(cur) <= 3 {
                self.prefetch_upcoming_from(cur);
            }
        }
        cx.notify();
    }

    pub(super) fn play_list(&mut self, tracks: Vec<Track>, idx: usize, cx: &mut Context<Self>) {
        if tracks.is_empty() {
            return;
        }
        self.cancel_wave();
        self.is_shuffled = false;
        self.original_queue = tracks.clone();
        let target = idx.min(tracks.len() - 1);
        self.playback_core.set_queue(tracks.clone(), target);
        self.queue = tracks;
        self.play_index(target, cx);
    }


    pub fn next_track(&mut self, cx: &mut Context<Self>) {
        if self.queue.is_empty() {
            return;
        }
        let next = match self.current_index {
            Some(i) if i + 1 < self.queue.len() => Some(i + 1),
            Some(_) if self.repeat_mode == RepeatMode::All => Some(0),
            None => Some(0),
            _ => None,
        };
        if let Some(idx) = next {
            self.play_index(idx, cx);
        }
    }

    pub fn prev_track(&mut self, cx: &mut Context<Self>) {
        if self.position_ms > 3000 || self.current_index == Some(0) {
            self.finish_listening(false, true);
            self.begin_listening();
            self.seek_to(0, cx);
            return;
        }
        if let Some(i) = self.current_index {
            self.play_index(i - 1, cx);
        }
    }

    pub(super) fn on_track_finished(&mut self, cx: &mut Context<Self>) {
        self.finish_listening(true, self.repeat_mode == RepeatMode::One);
        if self.repeat_mode == RepeatMode::One {
            if let Some(idx) = self.current_index {
                self.play_index(idx, cx);
                return;
            }
        }
        if let Some(i) = self.current_index {
            if i + 1 < self.queue.len() {
                self.play_index(i + 1, cx);
                return;
            }
            if self.repeat_mode == RepeatMode::All && !self.queue.is_empty() {
                self.play_index(0, cx);
                return;
            }
        }
        self.set_playback_state(false, false);
        if self.is_wave_active {
            self.wave_ended_at = self.current_index;
        }
        self.position_ms = 0;
        self.push_lan_state(true);
    }


    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        if self.queue.len() <= 1 {
            return;
        }
        #[cfg(target_os = "macos")]
        let current = self.current_index.filter(|&i| i < self.queue.len());
        #[cfg(not(target_os = "macos"))]
        let current_id = self.current_track().map(|t| t.id.clone());
        self.is_shuffled = !self.is_shuffled;
        if self.is_shuffled {
            #[cfg(target_os = "macos")]
            let mut rest = {
                // Keep duplicate songs in the fan and restore the exact pre-shuffle order.
                self.original_queue = self.queue.clone();
                let mut rest = self.queue.clone();
                if let Some(i) = current {
                    rest.remove(i);
                }
                rest
            };
            #[cfg(not(target_os = "macos"))]
            let mut rest: Vec<Track> = self
                .queue
                .iter()
                .filter(|t| Some(&t.id) != current_id.as_ref())
                .cloned()
                .collect();
            let mut seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as u64)
                .unwrap_or(42);
            for i in (1..rest.len()).rev() {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let j = (seed as usize) % (i + 1);
                rest.swap(i, j);
            }
            if let Some(cur) = self.current_track().cloned() {
                rest.insert(0, cur);
                self.current_index = Some(0);
            }
            #[cfg(target_os = "macos")]
            self.wave_history.reordered(&self.queue, &rest);
            self.queue = rest;
        } else {
            #[cfg(target_os = "macos")]
            let restored = current.and_then(|i| {
                let id = &self.queue[i].id;
                let occurrence = self.queue[..i].iter().filter(|t| &t.id == id).count();
                self.original_queue.iter().enumerate().filter(|(_, t)| &t.id == id)
                    .nth(occurrence).map(|(i, _)| i)
            });
            #[cfg(target_os = "macos")]
            {
                self.current_index = restored;
                self.wave_history.reordered(&self.queue, &self.original_queue);
            }
            self.queue = self.original_queue.clone();
            #[cfg(not(target_os = "macos"))]
            if let Some(id) = current_id {
                self.current_index = self.queue.iter().position(|t| t.id == id);
            }
        }
        if let Some(cur) = self.current_index {
            self.playback_core.sync_queue_order(&self.queue, cur);
            self.prefetch_upcoming_from(cur);
        }
        cx.notify();
    }

    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.repeat_mode = self.playback_core.cycle_repeat_mode();
        if let Some(cur) = self.current_index {
            self.prefetch_upcoming_from(cur);
        }
        cx.notify();
    }

}
