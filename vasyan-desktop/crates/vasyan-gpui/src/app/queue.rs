use super::{DetailKind, RepeatMode, VasyanApp};
use crate::runtime;
use crate::views::components::TrackClickAction;
use gpui::Context;
use std::collections::HashSet;
use vasyan_core::models::Track;

impl VasyanApp {    pub fn set_wave_vibe(&mut self, vibe: String, cx: &mut Context<Self>) {
        self.wave_vibe = vibe;
        self.save_settings();
        if self.is_wave_active {
            self.start_wave(cx);
        } else {
            cx.notify();
        }
    }


    pub fn start_wave(&mut self, cx: &mut Context<Self>) {
        if self.wave_loading {
            return;
        }
        self.wave_loading = true;
        cx.notify();
        let api = self.api.clone();
        let vibe = self.wave_vibe.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.get_my_wave(&vibe, vec![]).await }).await;
            let _ = this.update(cx, |app, cx| {
                app.wave_loading = false;
                if let Ok(tracks) = res {
                    if !tracks.is_empty() {
                        app.playback_core
                            .start_wave(app.wave_vibe.clone(), tracks.clone());
                        app.is_wave_active = true;
                        app.is_shuffled = false;
                        app.original_queue = tracks.clone();
                        app.queue = tracks;
                        app.enqueue_missing_covers(cx);
                        app.play_index(0, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn maybe_refill_wave(&mut self, index: usize, cx: &mut Context<Self>) {
        self.playback_core.play_index(index);
        if !self.is_wave_active
            || self.wave_refilling
            || !self.playback_core.needs_wave_refill()
        {
            return;
        }
        self.wave_refilling = true;
        let exclude_ids = self.playback_core.wave_exclude_ids();
        let api = self.api.clone();
        let vibe = self.wave_vibe.clone();
        cx.spawn(async move |this, cx| {
            let res =
                runtime::run_tokio(async move { api.get_my_wave(&vibe, exclude_ids).await }).await;
            let _ = this.update(cx, |app, cx| {
                app.wave_refilling = false;
                if let Ok(more) = res {
                    app.playback_core.append_wave_tracks(more.clone());
                    let existing: HashSet<String> =
                        app.queue.iter().map(|t| t.id.clone()).collect();
                    for t in more {
                        if !existing.contains(&t.id) {
                            app.queue.push(t);
                        }
                    }
                    app.enqueue_missing_covers(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }


    pub fn handle_track_click(&mut self, action: TrackClickAction, cx: &mut Context<Self>) {
        match action {
            TrackClickAction::PlayPopular(idx) => {
                self.play_list(self.popular.clone(), idx, cx);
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
        cx.notify();
    }

    pub(super) fn play_list(&mut self, tracks: Vec<Track>, idx: usize, cx: &mut Context<Self>) {
        if tracks.is_empty() {
            return;
        }
        self.is_wave_active = false;
        self.wave_refilling = false;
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
        if self.position_ms > 3000 {
            self.seek_to(0, cx);
            return;
        }
        if let Some(i) = self.current_index {
            if i > 0 {
                self.play_index(i - 1, cx);
            } else {
                self.seek_to(0, cx);
            }
        }
    }

    pub(super) fn on_track_finished(&mut self, cx: &mut Context<Self>) {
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
        self.position_ms = 0;
        self.push_lan_state(true);
    }


    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        if self.queue.len() <= 1 {
            return;
        }
        let current_id = self.current_track().map(|t| t.id.clone());
        self.is_shuffled = !self.is_shuffled;
        if self.is_shuffled {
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
            self.queue = rest;
        } else {
            self.queue = self.original_queue.clone();
            if let Some(id) = current_id {
                self.current_index = self.queue.iter().position(|t| t.id == id);
            }
        }
        if let Some(cur) = self.current_index {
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
