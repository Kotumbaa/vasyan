use super::VasyanApp;
use crate::runtime;
use gpui::Context;
use vasyan_core::models::{Track, UserPlaylist};

impl VasyanApp {
    pub fn open_playlist(&mut self, playlist: UserPlaylist, cx: &mut Context<Self>) {
        if self.selected_playlist.as_ref().map(|p| &p.id) != Some(&playlist.id) {
            self.playlist_tracks_scroll.reset();
        }
        let pid = playlist.id.clone();
        let requested_id = pid.clone();
        self.selected_playlist = Some(playlist);
        self.renaming_playlist = false;
        self.playlist_tracks.clear();
        self.playlist_item_ids.clear();
        self.playlist_loading = true;
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res =
                runtime::run_tokio(async move { api.get_playlist_items(&pid).await }).await;
            let _ = this.update(cx, |app, cx| {
                if app.selected_playlist.as_ref().map(|p| &p.id) != Some(&requested_id) {
                    return;
                }
                app.playlist_loading = false;
                if let Ok(items) = res {
                    let (ids, tracks): (Vec<String>, Vec<Track>) = items.into_iter().unzip();
                    app.playlist_item_ids = ids;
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
        self.renaming_playlist = false;
        self.playlist_tracks.clear();
        self.playlist_item_ids.clear();
        cx.notify();
    }

    pub fn create_playlist_from_input(&mut self, cx: &mut Context<Self>) {
        let title = self
            .playlist_title_input
            .read(cx)
            .value
            .trim()
            .to_string();
        if title.is_empty() || self.playlist_mutating {
            return;
        }
        self.playlist_mutating = true;
        self.library_notice = None;
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.create_playlist(&title).await }).await;
            let _ = this.update(cx, |app, cx| {
                app.playlist_mutating = false;
                match res {
                    Ok(created) => {
                        app.playlist_title_input
                            .update(cx, |inp, cx| inp.set_value(String::new(), cx));
                        app.playlists.insert(0, created);
                        app.library_notice = Some("Плейлист создан".into());
                    }
                    Err(e) => {
                        app.library_notice = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn start_rename_playlist(&mut self, cx: &mut Context<Self>) {
        let Some(pl) = &self.selected_playlist else {
            return;
        };
        let current_title = pl.title.clone();
        self.playlist_rename_input
            .update(cx, |inp, cx| inp.set_value(current_title, cx));
        self.renaming_playlist = true;
        cx.notify();
    }

    pub fn cancel_rename_playlist(&mut self, cx: &mut Context<Self>) {
        self.renaming_playlist = false;
        cx.notify();
    }

    pub fn commit_rename_playlist(&mut self, cx: &mut Context<Self>) {
        let Some(pid) = self.selected_playlist.as_ref().map(|p| p.id.clone()) else {
            return;
        };
        let new_title = self
            .playlist_rename_input
            .read(cx)
            .value
            .trim()
            .to_string();
        if new_title.is_empty() || self.playlist_mutating {
            return;
        }
        self.playlist_mutating = true;
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res =
                runtime::run_tokio(async move { api.rename_playlist(&pid, &new_title).await })
                    .await;
            let _ = this.update(cx, |app, cx| {
                app.playlist_mutating = false;
                if let Ok(updated) = res {
                    app.renaming_playlist = false;
                    if let Some(sel) = app.selected_playlist.as_mut() {
                        if sel.id == updated.id {
                            sel.title = updated.title.clone();
                        }
                    }
                    if let Some(existing) = app.playlists.iter_mut().find(|p| p.id == updated.id) {
                        existing.title = updated.title;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn delete_selected_playlist(&mut self, cx: &mut Context<Self>) {
        let Some(pid) = self.selected_playlist.as_ref().map(|p| p.id.clone()) else {
            return;
        };
        if self.playlist_mutating {
            return;
        }
        self.playlist_mutating = true;
        cx.notify();

        let api = self.api.clone();
        let pid_del = pid.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.delete_playlist(&pid_del).await }).await;
            let _ = this.update(cx, |app, cx| {
                app.playlist_mutating = false;
                if res.is_ok() {
                    app.playlists.retain(|p| p.id != pid);
                    app.selected_playlist = None;
                    app.renaming_playlist = false;
                    app.playlist_tracks.clear();
                    app.playlist_item_ids.clear();
                    app.library_notice = Some("Плейлист удалён".into());
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn add_track_to_playlist(
        &mut self,
        playlist_id: String,
        track: Track,
        cx: &mut Context<Self>,
    ) {
        let api = self.api.clone();
        let pid_clone = playlist_id.clone();
        let track_clone = track.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move {
                api.add_track_to_playlist(&pid_clone, &track_clone).await
            })
            .await;
            if let Ok(item_id) = res {
                let _ = this.update(cx, |app, cx| {
                    if let Some(pl) = app.playlists.iter_mut().find(|p| p.id == playlist_id) {
                        pl.track_count += 1;
                    }
                    if app.selected_playlist.as_ref().map(|p| p.id.as_str())
                        == Some(playlist_id.as_str())
                    {
                        app.playlist_item_ids.push(item_id);
                        app.playlist_tracks.push(track);
                        app.enqueue_missing_covers(cx);
                    }
                    app.library_notice = Some("Трек добавлен в плейлист".into());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn remove_playlist_item(
        &mut self,
        playlist_id: String,
        item_id: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(idx) = self.playlist_item_ids.iter().position(|id| id == &item_id) {
            self.playlist_item_ids.remove(idx);
            if idx < self.playlist_tracks.len() {
                self.playlist_tracks.remove(idx);
            }
        }
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
            pl.track_count = pl.track_count.saturating_sub(1);
        }
        if let Some(sel) = self.selected_playlist.as_mut() {
            if sel.id == playlist_id {
                sel.track_count = sel.track_count.saturating_sub(1);
            }
        }
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |_, _| {
            let _ =
                runtime::run_tokio(async move { api.remove_playlist_item(&playlist_id, &item_id).await })
                    .await;
        })
        .detach();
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
