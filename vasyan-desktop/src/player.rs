use crate::api::VasyanApi;
use crate::audio::{
    effective_audio_volume, normalization_gain, play_cached_bytes, play_from_source,
    prepare_and_play,
};
use crate::models::{ResolvedRelayStream, Track};
use crate::ui::anim::{self, AnimTarget};
use crate::{innertube, logger, storage, ui, Message, PlaySource, VasyanApp};
use iced::{Color, Element, Task};
use std::collections::HashSet;
use std::time::Duration;

impl VasyanApp {
    pub(crate) fn current_track(&self) -> Option<&Track> {
        self.current_index.and_then(|i| self.queue.get(i))
    }

    pub(crate) fn active_ambient(&self) -> ui::ambient::CoverAmbient {
        self.current_track()
            .and_then(|t| t.cover.as_ref())
            .and_then(|c| c.url.as_deref())
            .and_then(|u| self.cover_ambient.get(u))
            .cloned()
            .unwrap_or_else(ui::ambient::default_ambient)
    }

    pub(crate) fn sync_ambient_animation(&mut self) {
        let ambient = self.active_ambient();
        self.anim.set_ambient(&ambient);
    }

    pub(crate) fn find_track_by_id(&self, track_id: &str) -> Option<Track> {
        self.queue
            .iter()
            .chain(self.popular.iter())
            .chain(self.liked_tracks.iter())
            .chain(self.playlist_tracks.iter())
            .chain(self.search_results.iter())
            .chain(self.mixes.iter().flat_map(|m| m.tracks.iter()))
            .find(|t| t.id == track_id)
            .cloned()
    }

    pub(crate) fn render_track_row_el<'a>(
        &'a self,
        track: &'a Track,
        on_play: Message,
        accent: Color,
    ) -> Element<'a, Message> {
        let is_active = self
            .current_track()
            .map(|t| t.id == track.id)
            .unwrap_or(false);
        self.render_track_row_with_active(track, is_active, on_play, accent)
    }

    pub(crate) fn render_track_row_with_active<'a>(
        &'a self,
        track: &'a Track,
        is_active: bool,
        on_play: Message,
        accent: Color,
    ) -> Element<'a, Message> {
        let is_liked = self.liked_ids.contains(&track.id);
        let cover = track
            .cover
            .as_ref()
            .and_then(|c| c.url.as_deref())
            .and_then(|u| self.cover_cache.get(u));
        let h = anim::track_id_hash(&track.id);
        let row_target = AnimTarget::TrackRow(h);
        let like_target = AnimTarget::LikeBtn(h);
        ui::components::track_row(
            track,
            cover,
            is_active,
            is_liked,
            accent,
            self.anim.hover(row_target),
            self.anim.hover(like_target),
            on_play,
            Message::ToggleLike(track.id.clone()),
            row_target,
            like_target,
        )
    }

    pub(crate) fn enqueue_covers(&mut self, urls: impl IntoIterator<Item = String>) -> Task<Message> {
        let mut tasks = Vec::new();
        let mut seen = HashSet::new();
        for url in urls {
            if url.is_empty()
                || !seen.insert(url.clone())
                || self.cover_cache.contains_key(&url)
                || self.cover_loading.contains(&url)
            {
                continue;
            }
            if tasks.len() >= 24 {
                break;
            }
            self.cover_loading.insert(url.clone());
            let api = self.api.clone();
            tasks.push(Task::perform(
                async move {
                    let processed = match api.fetch_image_bytes(&url).await {
                        Ok(bytes) => tokio::task::spawn_blocking(move || {
                            ui::ambient::process_cover_bytes(&bytes)
                        })
                        .await
                        .ok()
                        .flatten(),
                        Err(_) => None,
                    };
                    (url, processed)
                },
                |(u, p)| Message::CoverLoaded(u, p),
            ));
        }
        Task::batch(tasks)
    }

    pub(crate) fn seek_to(&mut self, target_ms: u64) -> Task<Message> {
        self.position_ms = target_ms;
        self.seek_preview_ms = target_ms;
        if let Some(src) = self.active_stream.clone() {
            let epoch = self.audio.next_epoch();
            self.is_buffering = true;
            let api = self.api.clone();
            let engine = self.audio.clone();
            let effective_vol = effective_audio_volume(self.volume, self.current_norm_gain);
            return Task::perform(
                async move {
                    let res = play_from_source(
                        api.http().clone(),
                        engine,
                        &src,
                        epoch,
                        target_ms,
                        effective_vol,
                    )
                    .await;
                    (epoch, res)
                },
                |(epoch, result)| Message::SeekFinished { epoch, result },
            );
        }
        Task::none()
    }

    pub(crate) fn maybe_refill_wave(&mut self, index: usize) -> Task<Message> {
        if !self.is_wave_active
            || self.wave_refilling
            || self.queue.len().saturating_sub(index + 1) > 3
        {
            return Task::none();
        }
        self.wave_refilling = true;
        let start = self.queue.len().saturating_sub(150);
        let exclude_ids: Vec<String> = self.queue[start..].iter().map(|t| t.id.clone()).collect();
        let api = self.api.clone();
        let vibe = self.wave_vibe.clone();
        let exploration = self.wave_exploration;
        Task::perform(
            async move { api.get_my_wave(&vibe, exclude_ids, exploration).await },
            Message::WaveRefilled,
        )
    }

    pub(crate) fn play_from_source(&mut self, source: PlaySource, idx: usize) -> Task<Message> {
        let tracks = match source {
            PlaySource::Popular => self.popular.clone(),
            PlaySource::Liked => self.liked_tracks.clone(),
            PlaySource::Playlist => self.playlist_tracks.clone(),
            PlaySource::Search => self.search_results.clone(),
            PlaySource::Mix(mix_idx) => self
                .mixes
                .get(mix_idx)
                .map(|m| m.tracks.clone())
                .unwrap_or_default(),
        };
        if tracks.is_empty() {
            return Task::none();
        }
        self.is_wave_active = false;
        self.wave_refilling = false;
        self.is_shuffled = false;
        self.original_queue = tracks.clone();
        self.queue = tracks;
        self.play_index(idx.min(self.queue.len() - 1))
    }

    pub(crate) fn load_lyrics_for_current(&mut self) -> Task<Message> {
        let Some(track) = self.current_track().cloned() else {
            self.lyrics_track_id = None;
            self.lyrics_lines.clear();
            self.lyrics_loading = false;
            self.lyrics_error = None;
            return Task::none();
        };

        if self.lyrics_track_id.as_deref() == Some(track.id.as_str())
            && (!self.lyrics_lines.is_empty()
                || self.lyrics_loading
                || self.lyrics_error.is_some())
        {
            return Task::none();
        }

        let track_id = track.id.clone();
        self.lyrics_track_id = Some(track_id.clone());
        self.lyrics_lines.clear();
        self.lyrics_loading = true;
        self.lyrics_error = None;
        let api = self.api.clone();

        Task::perform(
            async move { (track_id, api.search_lyrics(&track).await) },
            |(track_id, result)| Message::LyricsLoaded { track_id, result },
        )
    }

    pub(crate) fn play_index(&mut self, index: usize) -> Task<Message> {
        let Some(track) = self.queue.get(index).cloned() else {
            return Task::none();
        };
        self.current_index = Some(index);
        self.is_buffering = true;
        self.is_playing = false;
        self.anim.set_playing(false);
        self.anim.trigger_track_switch();
        self.anim.reset_lyrics();
        self.sync_ambient_animation();
        self.position_ms = 0;
        self.duration_ms = track.duration_ms;
        self.is_seeking = false;
        self.active_stream = None;
        self.player_error = None;
        self.lyrics_track_id = None;
        self.lyrics_lines.clear();
        self.lyrics_loading = false;
        self.lyrics_error = None;
        logger::log(
            "player",
            format!("play_index({index}): {} — {}", track.artist_names(), track.title),
        );

        let epoch = self.audio.next_epoch();
        let api = self.api.clone();
        let engine = self.audio.clone();
        let user_vol = self.volume;
        let track_dur = track.duration_ms;
        let track_cover = track.cover.as_ref().and_then(|c| c.url.clone());
        let track_id = track.id.clone();
        let preferred_platform = self.preferred_platform.clone();
        let cache_max_mb = self.cache_max_mb;
        let known_loudness = self.loudness_map.get(&track.id).copied();

        let play_task = Task::perform(
            async move {
                let cached_opt = tokio::task::spawn_blocking({
                    let id = track_id.clone();
                    move || storage::load_cached_audio(&id)
                })
                .await
                .ok()
                .flatten();

                if let Some(cached_bytes) = cached_opt {
                    let norm_gain = normalization_gain(known_loudness);
                    let effective_vol = effective_audio_volume(user_vol, norm_gain);
                    match play_cached_bytes(
                        engine.clone(),
                        cached_bytes,
                        epoch,
                        effective_vol,
                        track_dur,
                        known_loudness.is_none(),
                    )
                    .await
                    {
                        Ok((src, resolved_dur, measured)) => {
                            let final_measured = if known_loudness.is_none() {
                                if let Some(db) = measured {
                                    let rep_api = api.clone();
                                    let rep_id = track_id.clone();
                                    tokio::spawn(async move {
                                        rep_api.report_track_loudness(&rep_id, db).await;
                                    });
                                }
                                measured
                            } else {
                                None
                            };
                            return (
                                epoch,
                                track_id,
                                "CACHE".to_string(),
                                normalization_gain(known_loudness.or(measured)),
                                resolved_dur.max(track_dur),
                                Some(src),
                                final_measured,
                                Ok(()),
                            );
                        }
                        Err(e) => {
                            logger::log("cache", format!("Cached decode failed ({track_id}): {e}"));
                        }
                    }
                }

                let resolved = resolve_with_priority(&api, &track, &preferred_platform).await;
                let resolved = match resolved {
                    Ok(s) => s,
                    Err(e) => {
                        return (
                            epoch,
                            track_id,
                            String::new(),
                            0.90_f32,
                            track_dur,
                            None,
                            None,
                            Err(e),
                        );
                    }
                };
                let mut current_stream = resolved;
                let mut retried_relay = false;
                loop {
                    let source_label = if current_stream.source == "soundcloud" {
                        "SC".to_string()
                    } else {
                        "YT".to_string()
                    };
                    let initial_loudness = current_stream.loudness_db.or(known_loudness);
                    let norm_gain = normalization_gain(initial_loudness);
                    let effective_vol = effective_audio_volume(user_vol, norm_gain);
                    let resolved_loudness = current_stream.loudness_db;
                    let stream_source = current_stream.source.clone();

                    match prepare_and_play(
                        api.http().clone(),
                        engine.clone(),
                        current_stream,
                        epoch,
                        effective_vol,
                        track_dur,
                        initial_loudness.is_none(),
                    )
                    .await
                    {
                        Ok((src, resolved_dur, measured, prog_bytes)) => {
                            if let Some(bytes) = prog_bytes {
                                let save_id = track_id.clone();
                                tokio::task::spawn_blocking(move || {
                                    storage::save_cached_audio(&save_id, &bytes, cache_max_mb);
                                });
                            }
                            let store_db = if initial_loudness.is_some() {
                                resolved_loudness
                            } else {
                                if let Some(db) = measured {
                                    let rep_api = api.clone();
                                    let rep_id = track_id.clone();
                                    tokio::spawn(async move {
                                        rep_api.report_track_loudness(&rep_id, db).await;
                                    });
                                }
                                measured
                            };
                            break (
                                epoch,
                                track_id,
                                source_label,
                                norm_gain,
                                resolved_dur.max(track_dur),
                                Some(src),
                                store_db,
                                Ok(()),
                            );
                        }
                        Err(e) => {
                            if !retried_relay
                                && stream_source == "youtube"
                                && engine.current_epoch() == epoch
                            {
                                retried_relay = true;
                                logger::log(
                                    "resolve",
                                    format!("YouTube stream failed ({e}), falling back to relay"),
                                );
                                match api.resolve_stream(&track).await {
                                    Ok(fb) => {
                                        current_stream = fb;
                                        continue;
                                    }
                                    Err(fb_err) => {
                                        break (
                                            epoch,
                                            track_id,
                                            source_label,
                                            norm_gain,
                                            track_dur,
                                            None,
                                            None,
                                            Err(format!("{e}; relay fallback: {fb_err}")),
                                        );
                                    }
                                }
                            }
                            break (
                                epoch,
                                track_id,
                                source_label,
                                norm_gain,
                                track_dur,
                                None,
                                None,
                                Err(e),
                            );
                        }
                    }
                }
            },
            |(
                epoch,
                track_id,
                source_label,
                norm_gain,
                duration_ms,
                active_stream,
                measured_loudness_db,
                result,
            )| {
                Message::StreamStarted {
                    epoch,
                    track_id,
                    source_label,
                    norm_gain,
                    duration_ms,
                    active_stream,
                    measured_loudness_db,
                    result,
                }
            },
        );

        let cover_task = self.enqueue_covers(track_cover.into_iter());
        let lyrics_task = if self.show_now_playing {
            self.load_lyrics_for_current()
        } else {
            Task::none()
        };

        Task::batch([play_task, self.maybe_refill_wave(index), cover_task, lyrics_task])
    }
}

async fn resolve_with_priority(
    api: &VasyanApi,
    track: &Track,
    preferred_platform: &str,
) -> Result<ResolvedRelayStream, String> {
    let allow_direct_yt = !track.id.starts_with("sp:") && !track.id.starts_with("sc:");
    if !allow_direct_yt {
        return api.resolve_stream(track).await;
    }

    match preferred_platform {
        "youtube" => match innertube::resolve_youtube_audio(api.http(), &track.id).await {
            Ok(yt) => Ok(yt),
            Err(yt_err) => {
                logger::log("resolve", format!("YouTube fallback to relay: {yt_err}"));
                api.resolve_stream(track).await
            }
        },
        "soundcloud" => match api.resolve_stream(track).await {
            Ok(sc) => Ok(sc),
            Err(sc_err) => {
                logger::log("resolve", format!("Relay fallback to YouTube: {sc_err}"));
                innertube::resolve_youtube_audio(api.http(), &track.id).await
            }
        },
        _ => match tokio::time::timeout(
            Duration::from_millis(2500),
            innertube::resolve_youtube_audio(api.http(), &track.id),
        )
        .await
        {
            Ok(Ok(yt)) => Ok(yt),
            _ => api.resolve_stream(track).await,
        },
    }
}
