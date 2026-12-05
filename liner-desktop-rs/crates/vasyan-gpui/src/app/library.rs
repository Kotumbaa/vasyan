use super::VasyanApp;
use crate::runtime;
use gpui::Context;
use vasyan_core::models::{Track, UserPlaylist};

impl VasyanApp {    pub fn open_playlist(&mut self, playlist: UserPlaylist, cx: &mut Context<Self>) {
        let pid = playlist.id.clone();
        self.selected_playlist = Some(playlist);
        self.playlist_tracks.clear();
        self.playlist_loading = true;
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res =
                runtime::run_tokio(async move { api.get_playlist_tracks(&pid).await }).await;
            let _ = this.update(cx, |app, cx| {
                app.playlist_loading = false;
                if let Ok(tracks) = res {
                    app.playlist_tracks = tracks;
                    app.enqueue_missing_covers(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close_playlist(&mut self, cx: &mut Context<Self>) {
        self.selected_playlist = None;
        self.playlist_tracks.clear();
        cx.notify();
    }

    pub fn toggle_like(&mut self, track_id: String, cx: &mut Context<Self>) {
        let Some(track) = self.find_track_by_id(&track_id) else {
            return;
        };
        let was_liked = self.liked_ids.contains(&track_id);
        if was_liked {
            self.liked_ids.remove(&track_id);
            self.liked_tracks.retain(|t| t.id != track_id);
        } else {
            self.liked_ids.insert(track_id.clone());
            if !self.liked_tracks.iter().any(|t| t.id == track_id) {
                self.liked_tracks.insert(0, track.clone());
            }
            self.like_anim_gen = self.like_anim_gen.wrapping_add(1);
            self.last_liked_track_id = Some(track_id.clone());
        }
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move {
                if was_liked {
                    api.unlike_track(&track.id).await
                } else {
                    api.like_track(&track).await
                }
            })
            .await;
            if res.is_err() {
                let _ = this.update(cx, |app, cx| {
                    if was_liked {
                        app.liked_ids.insert(track_id);
                    } else {
                        app.liked_ids.remove(&track_id);
                        app.liked_tracks.retain(|t| t.id != track_id);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn find_track_by_id(&self, track_id: &str) -> Option<Track> {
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

}
