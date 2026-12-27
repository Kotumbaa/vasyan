use super::{DetailKind, DetailPageEntry, VasyanApp};
use crate::runtime;
use crate::smooth_scroll::SmoothScroll;
use std::sync::Arc;
use gpui::Context;
use vasyan_core::models::{AlbumDetails, ArtistDetails, Track, TrackArtist};

impl VasyanApp {    fn collapse_now_playing_for_detail(&mut self) {
        if self.now_playing_open {
            if self.detail_stack.is_empty() {
                self.detail_return_to_now_playing = true;
            }
            self.now_playing_open = false;
            self.wake_ticker();
        }
    }

    pub fn navigate_detail_back(&mut self, cx: &mut Context<Self>) {
        self.detail_stack.pop();
        self.detail_scroll = self.detail_stack.last()
            .map(|entry| entry.scroll.clone())
            .unwrap_or_else(SmoothScroll::new);
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        if self.detail_stack.is_empty() && self.detail_return_to_now_playing {
            self.detail_return_to_now_playing = false;
            self.now_playing_open = true;
            self.wake_ticker();
        }
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

    pub fn open_artist_by_id(
        &mut self,
        artist_id: String,
        title_hint: String,
        cover_hint: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if artist_id.trim().is_empty() || artist_id == "unknown" {
            self.open_artist_for_ref(None, title_hint, cx);
            return;
        }
        self.collapse_now_playing_for_detail();
        self.detail_scroll = SmoothScroll::new();
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);

        if let Some(cached) = self.artist_cache.get(&artist_id).cloned() {
            self.detail_stack.push(DetailPageEntry {
                scroll: self.detail_scroll.clone(),
                kind: DetailKind::Artist,
                id: artist_id,
                title_hint,
                cover_hint,
                loading: false,
                error: None,
                artist: Some(cached),
                album: None,
                show_all_tracks: false,
                bio_expanded: false,
            });
            self.enqueue_missing_covers(cx);
            cx.notify();
            return;
        }

        let target_id = artist_id.clone();
        let fallback_name = title_hint.clone();
        self.detail_stack.push(DetailPageEntry {
            scroll: self.detail_scroll.clone(),
            kind: DetailKind::Artist,
            id: artist_id,
            title_hint,
            cover_hint,
            loading: true,
            error: None,
            artist: None,
            album: None,
            show_all_tracks: false,
            bio_expanded: false,
        });
        self.enqueue_missing_covers(cx);
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let fetch_id = target_id.clone();
            let (result, fallback) = runtime::run_tokio(async move {
                match api.get_artist(&fetch_id).await {
                    Err(_) if fetch_id.starts_with("sc:user:") => {
                        let tracks = api.soundcloud_artist_tracks(&fetch_id, &fallback_name)
                            .await.unwrap_or_default();
                        (Ok(ArtistDetails {
                            id: fetch_id, name: fallback_name, tracks,
                            bio: None, cover: None, monthly_listeners: None, followers: None,
                            verified: false, genius_image_url: None, genius_aka: None,
                            albums: vec![], singles: vec![],
                        }), true)
                    }
                    other => (other, false),
                }
            }).await;
            let _ = this.update(cx, |app, cx| {
                let res = result.map(|mut details| {
                    if fallback {
                        let mut seen: std::collections::HashSet<_> =
                            details.tracks.iter().map(|t| t.id.clone()).collect();
                        for track in app.search_results.iter().chain(&app.liked_tracks)
                            .chain(&app.playlist_tracks).chain(&app.queue).chain(&app.popular)
                        {
                            if track.id.starts_with("sc:") && track.artists.iter()
                                .any(|a| a.id.as_deref() == Some(target_id.as_str()))
                                && seen.insert(track.id.clone())
                            {
                                details.tracks.push(track.clone());
                            }
                        }
                        details.cover = details.tracks.iter().find_map(|t| t.cover.clone());
                    }
                    Arc::new(details)
                });
                if !fallback {
                    if let Ok(ref details) = res {
                        app.artist_cache.insert(target_id.clone(), details.clone());
                    }
                }
                for entry in &mut app.detail_stack {
                    if entry.kind == DetailKind::Artist && entry.id == target_id {
                        entry.loading = false;
                        match &res {
                            Ok(details) => {
                                entry.artist = Some(details.clone());
                                entry.error = None;
                            }
                            Err(e) => {
                                entry.error = Some(e.clone());
                            }
                        }
                    }
                }
                app.enqueue_missing_covers(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_album_by_id(
        &mut self,
        album_id: String,
        title_hint: String,
        cover_hint: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if album_id.trim().is_empty() || album_id == "unknown" {
            return;
        }
        self.collapse_now_playing_for_detail();
        self.detail_scroll = SmoothScroll::new();
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);

        if let Some(cached) = self.album_cache.get(&album_id).cloned() {
            self.detail_stack.push(DetailPageEntry {
                scroll: self.detail_scroll.clone(),
                kind: DetailKind::Album,
                id: album_id,
                title_hint,
                cover_hint,
                loading: false,
                error: None,
                artist: None,
                album: Some(cached),
                show_all_tracks: true,
                bio_expanded: false,
            });
            self.enqueue_missing_covers(cx);
            cx.notify();
            return;
        }

        let target_id = album_id.clone();
        self.detail_stack.push(DetailPageEntry {
            scroll: self.detail_scroll.clone(),
            kind: DetailKind::Album,
            id: album_id,
            title_hint,
            cover_hint,
            loading: true,
            error: None,
            artist: None,
            album: None,
            show_all_tracks: true,
            bio_expanded: false,
        });
        self.enqueue_missing_covers(cx);
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let fetch_id = target_id.clone();
            let res = runtime::run_tokio(async move { api.get_album(&fetch_id).await }).await.map(Arc::new);
            let _ = this.update(cx, |app, cx| {
                if let Ok(ref details) = res {
                    app.album_cache.insert(target_id.clone(), details.clone());
                }
                for entry in &mut app.detail_stack {
                    if entry.kind == DetailKind::Album && entry.id == target_id {
                        entry.loading = false;
                        match &res {
                            Ok(details) => {
                                entry.album = Some(details.clone());
                                entry.error = None;
                            }
                            Err(e) => {
                                entry.error = Some(e.clone());
                            }
                        }
                    }
                }
                app.enqueue_missing_covers(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_artist_for_ref(
        &mut self,
        artist_id: Option<String>,
        artist_name: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = artist_id {
            if !id.trim().is_empty() && id != "unknown" {
                self.open_artist_by_id(id, artist_name, None, cx);
                return;
            }
        }
        let key = artist_name.trim().to_lowercase();
        if key.is_empty() || artist_name == "Неизвестный артист" {
            return;
        }
        if let Some(cached_id) = self.resolved_artist_ids.get(&key).cloned() {
            self.open_artist_by_id(cached_id, artist_name, None, cx);
            return;
        }

        let api = self.api.clone();
        let name_for_query = artist_name.clone();
        cx.spawn(async move |this, cx| {
            let res =
                runtime::run_tokio(async move { api.resolve_artist_id(&name_for_query).await })
                    .await;
            if let Ok(resolved_id) = res {
                let _ = this.update(cx, |app, cx| {
                    app.resolved_artist_ids
                        .insert(key, resolved_id.clone());
                    app.open_artist_by_id(resolved_id, artist_name, None, cx);
                });
            }
        })
        .detach();
    }

    pub fn open_album_for_track(&mut self, track: Track, cx: &mut Context<Self>) {
        let cover_hint = track.cover.as_ref().and_then(|c| c.url.clone());
        if let Some(alb) = &track.album {
            if !alb.id.trim().is_empty() && alb.id != "unknown" {
                self.open_album_by_id(alb.id.clone(), alb.title.clone(), cover_hint, cx);
                return;
            }
        }
        let track_for_lookup = track.clone();
        let fallback_title = track
            .album
            .as_ref()
            .map(|a| a.title.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| track.title.clone());
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move {
                api.resolve_album_id_for_track(&track_for_lookup).await
            })
            .await;
            if let Ok(album_id) = res {
                let _ = this.update(cx, |app, cx| {
                    app.open_album_by_id(album_id, fallback_title, cover_hint, cx);
                });
            }
        })
        .detach();
    }

    pub fn toggle_detail_show_all_tracks(&mut self, cx: &mut Context<Self>) {
        if let Some(entry) = self.detail_stack.last_mut() {
            entry.show_all_tracks = !entry.show_all_tracks;
            cx.notify();
        }
    }

    pub fn toggle_detail_bio(&mut self, cx: &mut Context<Self>) {
        if let Some(entry) = self.detail_stack.last_mut() {
            entry.bio_expanded = !entry.bio_expanded;
            cx.notify();
        }
    }

    pub fn play_detail_collection(&mut self, shuffle: bool, cx: &mut Context<Self>) {
        let Some(entry) = self.detail_stack.last() else {
            return;
        };
        let tracks = match entry.kind {
            DetailKind::Artist => entry
                .artist
                .as_ref()
                .map(|a| a.tracks.clone())
                .unwrap_or_default(),
            DetailKind::Album | DetailKind::Mix => entry
                .album
                .as_ref()
                .map(|a| a.tracks.clone())
                .unwrap_or_default(),
        };
        if tracks.is_empty() {
            return;
        }
        self.play_list(tracks, 0, cx);
        if shuffle && !self.is_shuffled {
            self.toggle_shuffle(cx);
        }
    }

    pub fn open_mix_detail(&mut self, mix_index: usize, cx: &mut Context<Self>) {
        let Some(mix) = self.mixes.get(mix_index).cloned() else {
            return;
        };
        self.collapse_now_playing_for_detail();
        self.detail_scroll = SmoothScroll::new();
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);

        let mut artists: Vec<TrackArtist> = Vec::new();
        for t in &mix.tracks {
            for a in &t.artists {
                if !a.name.trim().is_empty() && !artists.iter().any(|x| x.name == a.name) {
                    artists.push(a.clone());
                }
                if artists.len() >= 4 {
                    break;
                }
            }
            if artists.len() >= 4 {
                break;
            }
        }

        let cover = mix.tracks.first().and_then(|t| t.cover.clone());
        let cover_hint = cover.as_ref().and_then(|c| c.url.clone());
        let duration_ms: u64 = mix.tracks.iter().map(|t| t.duration_ms).sum();
        let details = AlbumDetails {
            id: mix.id.clone(),
            title: mix.title.clone(),
            artists,
            year: None,
            cover,
            track_count: Some(mix.tracks.len()),
            duration_ms: Some(duration_ms),
            tracks: mix.tracks,
        };

        self.detail_stack.push(DetailPageEntry {
            scroll: self.detail_scroll.clone(),
            kind: DetailKind::Mix,
            id: details.id.clone(),
            title_hint: details.title.clone(),
            cover_hint,
            loading: false,
            error: None,
            artist: None,
            album: Some(Arc::new(details)),
            show_all_tracks: false,
            bio_expanded: false,
        });
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

}
