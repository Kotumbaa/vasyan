use super::VasyanApp;
use crate::playback;
use crate::runtime;
use gpui::Context;
use vasyan_core::audio::{ActiveStreamSource, effective_audio_volume, play_from_source_with_autoplay};
use vasyan_core::logger;
use vasyan_core::storage;

fn lyrics_duration(catalog_ms: u64, source: Option<&ActiveStreamSource>) -> u64 {
    source.map(ActiveStreamSource::duration_ms).filter(|ms| *ms > 0).unwrap_or(catalog_ms)
}

#[test]
fn lyrics_use_measured_duration_even_when_shorter_than_catalog() {
    let stream = ActiveStreamSource::Progressive {
        bytes: Default::default(),
        duration_ms: 180_480,
    };
    assert_eq!(lyrics_duration(180_510, Some(&stream)), 180_480);
    assert_eq!(lyrics_duration(180_510, None), 180_510);
}

impl VasyanApp {
    pub(super) fn send_listening_event(&self, event: vasyan_core::listening::PlaybackEvent) {
        let api = self.api.clone();
        runtime::tokio_runtime().spawn(async move {
            if api.report_playback(&event).await.is_err() {
                logger::log("history", "Не удалось отправить событие прослушивания");
            }
        });
    }

    pub(super) fn finish_listening(&mut self, completed: bool, repeat: bool) {
        if let Some(event) = self.listening.finish(self.position_ms, completed, repeat) {
            self.send_listening_event(event);
        }
    }

    pub(super) fn begin_listening(&mut self) {
        if let Some(track) = self.current_track().cloned() {
            let duration = lyrics_duration(track.duration_ms, self.active_stream.as_ref());
            let event = self.listening.start(track, duration);
            self.send_listening_event(event);
        }
    }

    pub fn set_preferred_platform(&mut self, platform: String, cx: &mut Context<Self>) {
        self.preferred_platform = platform;
        self.refresh_streams();
        self.save_settings();
        cx.notify();
    }

    pub fn set_smooth_transition(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.smooth_transition = enabled;
        self.save_settings();
        cx.notify();
    }

    pub fn set_railway_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.use_railway_server == enabled {
            return;
        }
        self.use_railway_server = enabled;
        self.api.set_railway_mode(enabled);
        self.refresh_streams();
        self.cover_failed.clear();
        self.save_settings();
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

    pub fn prefetch_upcoming_from(&self, index: usize) {
        let mut upcoming = Vec::with_capacity(2);
        let len = self.queue.len();
        if index < len && self.repeat_mode != super::RepeatMode::One {
            for offset in 1..len.min(3) {
                let next = index + offset;
                if next >= len && self.repeat_mode != super::RepeatMode::All {
                    break;
                }
                let song = &self.queue[next % len];
                if song.id != self.queue[index].id {
                    upcoming.push(song.clone());
                }
            }
        }
        playback::schedule_prefetch_upcoming(
            self.api.clone(),
            upcoming,
            self.preferred_platform.clone(),
            self.cache_max_mb,
        );
    }

    pub(super) fn refresh_streams(&self) {
        playback::clear_streams();
        if let Some(index) = self.current_index {
            self.prefetch_upcoming_from(index);
        }
    }

    pub(super) fn try_transition(&mut self, cx: &mut Context<Self>) {
        if !self.smooth_transition || self.dragging_seek || self.duration_ms < 10000 || !self.audio.fully_queued()
            || self.repeat_mode == super::RepeatMode::One { return; }
        let remaining = self.duration_ms.saturating_sub(self.position_ms);
        if !(400..=1600).contains(&remaining) { return; }
        let Some(i) = self.current_index else { return };
        let next = if i + 1 < self.queue.len() { i + 1 }
            else if self.repeat_mode == super::RepeatMode::All && i > 0 { 0 }
            else { return };
        let Some(track) = self.queue.get(next) else { return };
        if let Some(ActiveStreamSource::ProgressiveLive { buffer, .. }) = &self.active_stream {
            if !buffer.is_finished() { return; }
        }
        if !storage::has_cached_audio(&track.id) && !playback::has_prepared_stream(&track.id) { return; }
        self.start_index(next, Some(remaining as u16), cx);
    }

    pub fn play_index(&mut self, index: usize, cx: &mut Context<Self>) {
        self.start_index(index, None, cx);
    }

    fn start_index(&mut self, index: usize, overlap: Option<u16>, cx: &mut Context<Self>) {
        let requested = std::time::Instant::now();
        let Some(track) = self.queue.get(index).cloned() else {
            return;
        };
        if matches!(self.context_menu, Some(super::ContextMenu::Lyrics { .. })) {
            self.context_menu = None;
        }
        self.finish_listening(overlap.is_some(), false);
        self.current_index = Some(index);
        self.claim_local_slave();
        self.lan_incoming = None;
        self.lan_outgoing = None;
        self.lan_pending_seek = None;
        self.set_playback_state(false, true);
        self.position_ms = 0;
        self.seek_preview_ms = None;
        self.dragging_seek = false;
        self.duration_ms = track.duration_ms;
        if let Some(ActiveStreamSource::ProgressiveLive { buffer, .. }) = self.active_stream.take() {
            if overlap.is_none() { buffer.cancel(); }
        }
        self.stream_source_label.clear();
        self.lyrics_request_gen = self.lyrics_request_gen.wrapping_add(1);
        self.lyrics_track_id = None;
        self.lyrics_lines.clear();
        self.lyrics_loading = false;
        self.lyrics_error = None;
        self.last_scrolled_lyric = None;
        self.prev_active_lyric = None;
        self.lyrics_scroll.reset();
        self.track_anim_gen = self.track_anim_gen.wrapping_add(1);
        self.sync_ambient();
        self.enqueue_missing_covers(cx);
        if self.now_playing_open {
            self.load_lyrics_for_current(cx);
        }
        self.maybe_refill_wave(index, cx);
        self.push_lan_state(true);
        cx.notify();

        let epoch = self.audio.next_track_epoch();
        let sample = self.audio.observe_start(epoch);
        let transition = overlap.is_some();
        playback::cancel_prefetches();
        let api = self.api.clone();
        let engine = self.audio.clone();
        let user_vol = self.volume;
        let preferred_platform = self.preferred_platform.clone();
        let cache_max_mb = self.cache_max_mb;
        let known_loudness = self.loudness_map.get(&track.id).copied();
        let fade_in_ms = overlap.unwrap_or(if self.smooth_transition { 120 } else { 0 });

        cx.spawn(async move |this, cx| {
            let audio = engine.clone();
            let (correction, levels) = tokio::sync::oneshot::channel();
            let id = track.id.clone();
            let outcome = runtime::run_tokio(playback::resolve_and_play_track(
                api,
                engine,
                track,
                epoch,
                user_vol,
                preferred_platform,
                cache_max_mb,
                known_loudness,
                fade_in_ms,
                correction,
            ))
            .await;

            let ready_ms = requested.elapsed().as_millis();
            let success = outcome.result.is_ok();
            let source = outcome.source_label.clone();
            let path = outcome.startup_path;
            let resolve_ms = outcome.resolve_ms;
            {
                runtime::tokio_runtime().spawn(async move {
                    let (status, total) = if audio.current_epoch() != epoch {
                        ("cancelled", ready_ms)
                    } else if !success {
                        ("failed", ready_ms)
                    } else {
                        match tokio::time::timeout(std::time::Duration::from_secs(12), sample).await {
                            Ok(Ok(at)) => ("started", at.duration_since(requested).as_millis()),
                            _ if audio.current_epoch() != epoch => ("cancelled", requested.elapsed().as_millis()),
                            _ => ("unconfirmed", requested.elapsed().as_millis()),
                        }
                    };
                    logger::log("startup", format!(
                        "epoch={epoch} status={status} source={source} path={path} overlap={transition} resolve_ms={resolve_ms} ready_ms={ready_ms} total_ms={total}"
                    ));
                });
            }

            let _ = this.update(cx, |app, cx| {
                if app.audio.current_epoch() != outcome.epoch {
                    return;
                }
                if let Some(db) = outcome.measured_loudness {
                    app.loudness_map.insert(outcome.track_id.clone(), db);
                    let snapshot = app.loudness_map.clone();
                    runtime::tokio_runtime().spawn_blocking(move || {
                        storage::save_loudness_map(&snapshot);
                    });
                }
                match outcome.result {
                    Ok(()) => {
                        #[cfg(target_os = "macos")]
                        if app.is_wave_active && let Some(current) = app.current_index {
                            app.wave_history.started(current, app.queue.len(), app.repeat_mode);
                        }
                        app.set_playback_state(true, false);
                        app.current_norm_gain = outcome.norm_gain;
                        if outcome.duration_ms > 0 {
                            app.duration_ms = outcome.duration_ms;
                        }
                        app.stream_source_label = outcome.source_label;
                        app.last_startup_ms = Some(outcome.startup_ms);
                        app.active_stream = outcome.active_stream;
                        app.begin_listening();
                        if app.now_playing_open {
                            app.load_lyrics_for_current(cx);
                        }
                        if let Some((pending_epoch, target_ms)) = app.lan_pending_seek.take() {
                            if pending_epoch == outcome.epoch && target_ms > 0 {
                                app.seek_to(target_ms, cx);
                            }
                        }
                        app.prefetch_upcoming_from(index);
                        app.push_lan_state(true);
                    }
                    Err(e) => {
                        logger::log(
                            "gpui-player",
                            format!("Playback error for {}: {e}", outcome.track_id),
                        );
                        app.audio.stop();
                        app.lan_incoming = None;
                        app.stream_source_label = "Недоступно".to_string();
                        app.set_playback_state(false, false);
                        app.push_lan_state(true);
                    }
                }
                cx.notify();
            });

            // A live download can finish after the next song has already started.
            let Ok((db, target)) = levels.await else { return };
            let Ok(start) = this.update(cx, |app, _| {
                app.loudness_map.insert(id, db);
                let map = app.loudness_map.clone();
                runtime::tokio_runtime().spawn_blocking(move || storage::save_loudness_map(&map));
                app.current_norm_gain
            }) else { return };
            for step in 1..=30 {
                let active = this.update(cx, |app, _| {
                    if app.audio.current_epoch() != epoch { return false; }
                    app.current_norm_gain = start * (target / start).powf(step as f32 / 30.);
                    app.audio.set_volume(effective_audio_volume(app.volume, app.current_norm_gain));
                    true
                }).unwrap_or(false);
                if !active { break; }
                gpui::Timer::after(std::time::Duration::from_millis(30)).await;
            }
        })
        .detach();
    }

    pub fn lyrics_offset_ms(&self) -> i32 {
        self.current_track().and_then(|t| self.lyrics_offsets.get(&t.id)).copied().unwrap_or(0)
    }

    pub fn recenter_lyrics(&mut self) {
        self.lyric_anim_gen = self.lyric_anim_gen.wrapping_add(1);
        self.last_scrolled_lyric = None;
        self.prev_active_lyric = None;
        self.lyrics_scroll.resume_following();
        if self.now_playing_open
            && crate::views::now_playing::active_lyric_index(self).is_none()
            && self.lyrics_lines.iter().any(|line| line.time_ms.is_some())
        {
            self.lyrics_scroll.reset();
        }
    }

    pub fn adjust_lyrics_offset(&mut self, delta_ms: i32, cx: &mut Context<Self>) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static REVISION: AtomicU64 = AtomicU64::new(0);
        let Some(id) = self.current_track().map(|track| track.id.clone()) else { return };
        let old = self.lyrics_offset_ms();
        let new = if delta_ms == 0 { 0 } else { (old + delta_ms).clamp(-60_000, 60_000) };
        if new == old { return; }
        if new == 0 {
            self.lyrics_offsets.remove(&id);
        } else {
            self.lyrics_offsets.insert(id, new);
        }
        let revision = REVISION.fetch_add(1, Ordering::Relaxed) + 1;
        let offsets = self.lyrics_offsets.clone();
        runtime::tokio_runtime().spawn_blocking(move || {
            if let Err(e) = storage::save_lyrics_offsets(revision, &offsets) {
                logger::log("lyrics", format!("Cannot save offsets: {e}"));
            }
        });
        self.recenter_lyrics();
        cx.notify();
    }

    pub fn load_lyrics_for_current(&mut self, cx: &mut Context<Self>) {
        let Some(mut track) = self.current_track().cloned() else {
            return;
        };
        // The display duration may include the longer catalog estimate.
        track.duration_ms = lyrics_duration(track.duration_ms, self.active_stream.as_ref());
        if self.lyrics_track_id.as_deref() == Some(track.id.as_str())
            && self.lyrics_duration_ms == track.duration_ms
            && (!self.lyrics_lines.is_empty()
                || self.lyrics_loading
                || self.lyrics_error.is_some())
        {
            return;
        }
        let track_id = track.id.clone();
        self.lyrics_request_gen = self.lyrics_request_gen.wrapping_add(1);
        let generation = self.lyrics_request_gen;
        self.lyrics_duration_ms = track.duration_ms;
        self.lyrics_track_id = Some(track_id.clone());
        self.lyrics_lines.clear();
        self.lyrics_loading = true;
        self.lyrics_error = None;
        self.last_scrolled_lyric = None;
        self.prev_active_lyric = None;
        let api = self.api.clone();

        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.search_lyrics(&track).await }).await;
            let _ = this.update(cx, |app, cx| {
                if app.lyrics_request_gen != generation
                    || app.lyrics_track_id.as_deref() != Some(track_id.as_str()) {
                    return;
                }
                app.lyrics_loading = false;
                match res {
                    Ok(lines) => app.lyrics_lines = lines,
                    Err(e) => app.lyrics_error = Some(e),
                }
                app.recenter_lyrics();
                app.wake_ticker();
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn pause_at_current_position(&mut self) {
        #[cfg(target_os = "macos")]
        if self.is_buffering && self.active_stream.is_none() {
            // Cancel initial loading. During a seek the active stream stays
            // available and its completion handler respects the paused state.
            self.audio.stop();
            self.lan_incoming = None;
            self.lan_pending_seek = None;
            self.set_playback_state(false, false);
            return;
        }
        self.audio.pause();
        if !self.is_buffering {
            self.position_ms = self.audio.position_ms();
            if let Some(event) = self.listening.progress(self.position_ms, true) {
                self.send_listening_event(event);
            }
        }
        self.recenter_lyrics();
        self.set_playback_state(false, self.is_buffering);
    }

    pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        if self.active_stream.is_none() {
            if !self.is_buffering {
                if let Some(index) = self.current_index {
                    self.play_index(index, cx);
                }
            }
            return;
        }
        if self.is_playing {
            self.pause_at_current_position();
        } else {
            self.claim_local_slave();
            self.audio.resume();
            self.set_playback_state(true, self.is_buffering);
        }
        self.push_lan_state(true);
        cx.notify();
    }


    pub fn seek_to(&mut self, target_ms: u64, cx: &mut Context<Self>) {
        self.wave_ended_at = None;
        let clamped_ms = target_ms.min(self.duration_ms);
        self.listening.seek(clamped_ms);
        self.position_ms = clamped_ms;
        self.recenter_lyrics();
        if let Some(src) = self.active_stream.clone() {
            let was_playing = self.is_playing;
            let epoch = self.audio.next_epoch();
            self.set_playback_state(was_playing, true);
            let api = self.api.clone();
            let engine = self.audio.clone();
            let effective_vol = effective_audio_volume(self.volume, self.current_norm_gain);
            let track_opt = self.current_track().cloned();
            let preferred_platform = self.preferred_platform.clone();
            let cache_max_mb = self.cache_max_mb;
            let is_live = matches!(src, ActiveStreamSource::ProgressiveLive { .. });
            cx.spawn(async move |this, cx| {
                let outcome = runtime::run_tokio(async move {
                    let first = play_from_source_with_autoplay(
                        api.http().clone(),
                        engine.clone(),
                        &src,
                        epoch,
                        clamped_ms,
                        effective_vol,
                        was_playing,
                    )
                    .await;
                    match first {
                        Ok(()) => (Ok(()), None),
                        Err(err) if is_live && err.contains("403") => {
                            if let Some(track) = track_opt {
                                logger::log(
                                    "seek",
                                    format!(
                                        "Seek to {clamped_ms}ms hit 403 on live buffer; recovering stream"
                                    ),
                                );
                                match playback::recover_and_seek(
                                    api,
                                    engine,
                                    track,
                                    epoch,
                                    clamped_ms,
                                    effective_vol,
                                    was_playing,
                                    preferred_platform,
                                    cache_max_mb,
                                )
                                .await
                                {
                                    Ok(replacement) => (Ok(()), Some(replacement)),
                                    Err(rec_err) => (Err(rec_err), None),
                                }
                            } else {
                                (Err(err), None)
                            }
                        }
                        Err(err) => (Err(err), None),
                    }
                })
                .await;
                let (res, replacement) = outcome;
                let _ = this.update(cx, |app, cx| {
                    if app.audio.current_epoch() == epoch {
                        if let Some((new_src, new_label)) = replacement {
                            app.active_stream = Some(new_src);
                            app.stream_source_label = new_label;
                        }
                        if let Err(ref err) = res {
                            // Do not confirm a transfer if the requested position failed.
                            if app.lan_incoming.take().is_some() {
                                app.pause_at_current_position();
                                app.set_playback_state(false, false);
                            }
                            logger::log(
                                "seek",
                                format!("Seek to {clamped_ms}ms failed: {err}"),
                            );
                        }
                        // Pause/resume may have changed while the seek was being decoded.
                        // On error, preserve current playing state instead of falsely showing paused
                        // while the previous sink continues playing.
                        let playing = app.is_playing;
                        if res.is_ok() && playing != was_playing {
                            if playing {
                                app.audio.resume();
                            } else {
                                app.audio.pause();
                            }
                        }
                        app.set_playback_state(playing, false);
                        app.push_lan_state(true);
                        app.recenter_lyrics();
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.push_lan_state(true);
        cx.notify();
    }

    pub fn set_volume_live(&mut self, vol: f32, cx: &mut Context<Self>) {
        self.volume = vol.clamp(0.0, 1.0);
        if self.volume > 0.001 {
            self.last_nonzero_volume = self.volume;
        }
        let eff = effective_audio_volume(self.volume, self.current_norm_gain);
        self.audio.set_volume(eff);
        self.push_lan_state(false);
        cx.notify();
    }

}
