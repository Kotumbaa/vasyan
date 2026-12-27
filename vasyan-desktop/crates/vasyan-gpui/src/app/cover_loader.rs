use super::{Page, VasyanApp};
use crate::runtime;
use crate::theme::{self, DEFAULT_ACCENT, DEFAULT_BACKDROP};
use gpui::{Context, RenderImage};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};
use vasyan_core::cover::{process_cover_bytes, COVER_SIZE, SAMPLE_SIZE};
use vasyan_core::models::Track;

// 256 × (320² + 48²) × 4 bytes = 102.25 MiB of decoded pixel buffers.
const MAX_COVER_CACHE: usize = 256;
const BG_PRELOAD_LIMIT: usize = MAX_COVER_CACHE - 64;
const ACTIVE_LIST_COVER_LIMIT: usize = MAX_COVER_CACHE - 32;

fn high_res_cover_url(url: &str) -> Option<String> {
    if !(url.contains("googleusercontent.com/") || url.contains("ggpht.com/")) {
        return None;
    }
    for pat in ["=w120-h120", "=w180-h180", "=w226-h226", "=s120", "=s180", "=s226"] {
        if let Some(pos) = url.find(pat) {
            let mut upgraded = String::with_capacity(url.len() + 8);
            upgraded.push_str(&url[..pos]);
            upgraded.push_str("=w544-h544");
            upgraded.push_str(&url[pos + pat.len()..]);
            return Some(upgraded);
        }
    }
    None
}

impl VasyanApp {    pub fn cover_for_track(&self, track: &Track) -> Option<Arc<RenderImage>> {
        track
            .cover
            .as_ref()
            .and_then(|c| c.url.as_deref())
            .and_then(|u| self.cover_cache.get(u).cloned())
    }

    pub fn cover_for_url(&self, url: &str) -> Option<Arc<RenderImage>> {
        self.cover_cache.get(url).cloned()
    }

    pub fn current_blurred_cover(&self) -> Option<Arc<RenderImage>> {
        self.current_track()
            .and_then(|t| t.cover.as_ref())
            .and_then(|c| c.url.as_deref())
            .and_then(|u| self.cover_blurred.get(u).cloned())
    }

    pub fn cover_fade_key(&self, track: &Track, slot: &str) -> Option<u64> {
        if self.reduced_motion {
            return None;
        }
        let url = track.cover.as_ref()?.url.as_deref()?;
        let loaded_at = self.cover_loaded_at.get(url)?;
        if loaded_at.elapsed() >= Duration::from_millis(600) {
            return None;
        }
        let mut hasher = DefaultHasher::new();
        slot.hash(&mut hasher);
        url.hash(&mut hasher);
        Some(hasher.finish())
    }

    pub(super) fn sync_ambient(&mut self) {
        let (acc, back) = self
            .current_track()
            .and_then(|t| t.cover.as_ref())
            .and_then(|c| c.url.as_deref())
            .and_then(|u| self.cover_ambient.get(u).copied())
            .unwrap_or((DEFAULT_ACCENT, DEFAULT_BACKDROP));
        self.target_accent_rgb = acc;
        self.target_backdrop_rgb = back;
        if self.reduced_motion {
            self.accent_rgb = acc;
            self.backdrop_rgb = back;
        } else {
            self.wake_ticker();
        }
    }


    pub(super) fn push_candidate_url(
        &self,
        raw_url: Option<&str>,
        seen: &mut HashSet<String>,
        urls: &mut Vec<String>,
        allow_overflow: bool,
        cap: usize,
    ) -> bool {
        if !allow_overflow && (urls.len() >= cap || seen.len() >= ACTIVE_LIST_COVER_LIMIT) {
            return false;
        }
        if let Some(url) = raw_url {
            if !url.is_empty()
                && seen.insert(url.to_string())
                && !self.cover_cache.contains_key(url)
                && !self.cover_loading.contains(url)
                && self.cover_failed.get(url).copied().unwrap_or(0) < 2
            {
                urls.push(url.to_string());
            }
        }
        urls.len() < cap && seen.len() < ACTIVE_LIST_COVER_LIMIT
    }

    pub(super) fn enqueue_missing_covers(&mut self, cx: &mut Context<Self>) {
        const MAX_INFLIGHT_COVERS: usize = 8;

        let mut seen: HashSet<String> = HashSet::new();
        let mut urls: Vec<String> = Vec::new();
        let cap = MAX_INFLIGHT_COVERS.saturating_sub(self.cover_loading.len());

        // 1. Always prioritize the currently playing track immediately, even if cap == 0.
        let current_url = self
            .current_track()
            .and_then(|t| t.cover.as_ref())
            .and_then(|c| c.url.as_deref());
        self.push_candidate_url(current_url, &mut seen, &mut urls, true, cap);

        // 2. Visible sidebar playlists.
        if urls.len() < cap {
            for pl in self.playlists.iter().take(6) {
                if !self.push_candidate_url(
                    pl.cover_urls.first().map(String::as_str),
                    &mut seen,
                    &mut urls,
                    false,
                    cap,
                ) {
                    break;
                }
            }
        }

        // 3. Active Artist/Album detail view covers.
        if urls.len() < cap {
            if let Some(entry) = self.detail_stack.last() {
                self.push_candidate_url(
                    entry.cover_hint.as_deref(),
                    &mut seen,
                    &mut urls,
                    false,
                    cap,
                );
                if let Some(artist) = &entry.artist {
                    self.push_candidate_url(
                        artist.cover.as_ref().and_then(|c| c.url.as_deref()),
                        &mut seen,
                        &mut urls,
                        false,
                        cap,
                    );
                    for t in &artist.tracks {
                        if !self.push_candidate_url(
                            t.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                    for al in &artist.albums {
                        if !self.push_candidate_url(
                            al.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                    for s in &artist.singles {
                        if !self.push_candidate_url(
                            s.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                }
                if let Some(album) = &entry.album {
                    self.push_candidate_url(
                        album.cover.as_ref().and_then(|c| c.url.as_deref()),
                        &mut seen,
                        &mut urls,
                        false,
                        cap,
                    );
                    for t in &album.tracks {
                        if !self.push_candidate_url(
                            t.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                }
            }
        }

        // The detail page already owns this viewport.
        if self.detail_stack.is_empty() && urls.len() < cap {
            match self.page {
                Page::Home => {
                    for t in self.mixes.iter().filter_map(|m| m.tracks.first())
                        .chain(self.popular.iter().skip(self.cover_start))
                    {
                        if !self.push_candidate_url(
                            t.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                }
                Page::Search => {
                    for a in &self.search_artists {
                        if !self.push_candidate_url(
                            a.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                    for al in &self.search_albums {
                        if !self.push_candidate_url(
                            al.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                    for t in self.search_results.iter().skip(self.cover_start) {
                        if !self.push_candidate_url(
                            t.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                }
                Page::Library => {
                    let tracks = if self.library_tab == super::LibraryTab::Playlists && self.selected_playlist.is_some() {
                        &self.playlist_tracks
                    } else if self.library_tab == super::LibraryTab::History {
                        &self.history_tracks
                    } else {
                        &self.liked_tracks
                    };
                    for t in tracks.iter().skip(self.cover_start).take(ACTIVE_LIST_COVER_LIMIT) {
                        if !self.push_candidate_url(
                            t.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                }
                Page::Settings => {
                    let start = self.current_index.unwrap_or(0).min(self.queue.len());
                    for t in self.queue[start..].iter().chain(self.queue[..start].iter()) {
                        if !self.push_candidate_url(
                            t.cover.as_ref().and_then(|c| c.url.as_deref()),
                            &mut seen,
                            &mut urls,
                            false,
                            cap,
                        ) {
                            break;
                        }
                    }
                }
            }
        }

        // 5. All remaining track lists until background preload budget is reached.
        if urls.len() < cap
            && self.cover_cache.len() + self.cover_loading.len() + urls.len() < BG_PRELOAD_LIMIT
        {
            let start = self.current_index.unwrap_or(0).min(self.queue.len());
            for t in self.queue[start..]
                .iter()
                .chain(self.queue[..start].iter())
                .chain(self.popular.iter())
                .chain(self.liked_tracks.iter())
                .chain(self.playlist_tracks.iter())
                .chain(self.search_results.iter())
                .chain(self.mixes.iter().flat_map(|m| m.tracks.iter()))
            {
                if self.cover_cache.len() + self.cover_loading.len() + urls.len() >= BG_PRELOAD_LIMIT {
                    break;
                }
                if !self.push_candidate_url(
                    t.cover.as_ref().and_then(|c| c.url.as_deref()),
                    &mut seen,
                    &mut urls,
                    false,
                    cap,
                ) {
                    break;
                }
            }
        }

        for url in urls {
            self.cover_loading.insert(url.clone());
            let api = self.api.clone();
            cx.spawn(async move |this, cx| {
                let (u, processed) = runtime::run_tokio(async move {
                    let bytes_res = match high_res_cover_url(&url) {
                        Some(hi) => match api.fetch_image_bytes(&hi).await {
                            Ok(b) => Ok(b),
                            Err(_) => api.fetch_image_bytes(&url).await,
                        },
                        None => api.fetch_image_bytes(&url).await,
                    };
                    let data = match bytes_res {
                        Ok(bytes) => tokio::task::spawn_blocking(move || {
                            let p = process_cover_bytes(&bytes)?;
                            let cover = theme::rgba_to_render_image(p.rounded_rgba, COVER_SIZE, COVER_SIZE)?;
                            let blur = theme::rgba_to_render_image(p.blurred_rgba, SAMPLE_SIZE, SAMPLE_SIZE)?;
                            Some((cover, blur, p.accent_rgb, p.backdrop_rgb))
                        })
                            .await
                            .ok()
                            .flatten(),
                        Err(_) => None,
                    };
                    (url, data)
                })
                .await;

                let _ = this.update(cx, |app, cx| {
                    app.cover_loading.remove(&u);
                    if let Some((cover, blur, accent, backdrop)) = processed {
                        app.cover_failed.remove(&u);
                        app.cover_cache.insert(u.clone(), cover);
                        app.cover_loaded_at.insert(u.clone(), Instant::now());
                        app.cover_blurred.insert(u.clone(), blur);
                        app.cover_ambient.insert(u, (accent, backdrop));
                        app.evict_old_covers(cx);
                        app.sync_ambient();
                    } else {
                        let count = app.cover_failed.entry(u).or_insert(0);
                        *count = count.saturating_add(1);
                    }
                    app.enqueue_missing_covers(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn evict_old_covers(&mut self, cx: &mut Context<Self>) {
        if self.cover_cache.len() <= MAX_COVER_CACHE {
            return;
        }
        let keep_url = self
            .current_track()
            .and_then(|t| t.cover.as_ref())
            .and_then(|c| c.url.clone());
        let mut entries: Vec<(String, Instant)> = self
            .cover_loaded_at
            .iter()
            .filter(|(url, _)| keep_url.as_deref() != Some(url.as_str()))
            .map(|(url, ts)| (url.clone(), *ts))
            .collect();
        entries.sort_by_key(|(_, ts)| *ts);
        let to_remove = self.cover_cache.len().saturating_sub(MAX_COVER_CACHE);
        for (url, _) in entries.into_iter().take(to_remove) {
            for image in [self.cover_cache.remove(&url), self.cover_blurred.remove(&url)]
                .into_iter().flatten()
            {
                cx.drop_image(image, None);
            }
            self.cover_loaded_at.remove(&url);
            self.cover_ambient.remove(&url);
        }
    }
}
