use super::VasyanApp;
use crate::runtime;
use gpui::Context;
use vasyan_core::models::{Track, UserPlaylist};

impl VasyanApp {
    pub fn refresh_library(&mut self, force: bool, cx: &mut Context<Self>) {
        if !self.logged_in || self.library_loading { return; }
        if !force && self.last_library_sync.is_some_and(|t| t.elapsed().as_secs() < 5) { return; }
        let generation = self.account_generation;
        let likes = self.likes_revision;
        let lists = self.lists_revision;
        let read_likes = self.pending_likes.is_empty();
        let read_lists = !self.playlist_mutating;
        let selected = self.selected_playlist.as_ref().map(|p| p.id.clone()).filter(|_| !self.playlist_loading);
        let api = self.api.clone();
        self.library_loading = true;
        self.library_issue = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let pid = selected.clone();
            let (liked, playlists, detail) = runtime::run_tokio(async move {
                tokio::join!(
                    api.list_liked_tracks(),
                    api.list_playlists(),
                    async { match pid { Some(id) => Some(api.get_playlist_items(&id).await), None => None } }
                )
            }).await;
            let _ = this.update(cx, |app, cx| {
                if app.account_generation != generation { return; }
                app.library_loading = false;
                let stale = !read_likes || likes != app.likes_revision;
                let failed = liked.is_err() || playlists.is_err();
                if !stale {
                    if let Ok(tracks) = liked {
                        app.liked_ids = tracks.iter().map(|t| t.id.clone()).collect();
                        app.liked_tracks = tracks;
                    }
                }
                if read_lists && lists == app.lists_revision && !app.playlist_mutating {
                    if let Ok(rows) = playlists {
                        app.playlists = rows;
                        if let Some(id) = selected.filter(|id| app.selected_playlist.as_ref().is_some_and(|p| p.id == *id)) {
                            if let Some(current) = app.playlists.iter().find(|p| p.id == id) {
                                app.selected_playlist = Some(current.clone());
                                if let Some(Ok(items)) = detail {
                                    (app.playlist_item_ids, app.playlist_tracks) = items.into_iter().unzip();
                                } else { app.library_issue = Some("Не удалось обновить плейлист".into()); }
                            } else { app.close_playlist(cx); }
                        }
                    }
                }
                if failed { app.library_issue = Some("Не удалось обновить медиатеку".into()); }
                app.last_library_sync = (!failed && !stale).then(std::time::Instant::now);
                if stale && app.pending_likes.is_empty() { app.refresh_library(true, cx); }
                app.enqueue_missing_covers(cx);
                cx.notify();
            });
        }).detach();
    }

    pub fn load_history(&mut self, more: bool, cx: &mut Context<Self>) {
        if !self.logged_in || self.history_loading || (more && self.history_cursor.is_none()) { return; }
        self.history_loading = true;
        self.history_error = false;
        let cursor = if more { self.history_cursor.clone() } else { None };
        let generation = self.account_generation;
        let api = self.api.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = runtime::run_tokio(async move { api.listening_history(cursor.as_deref()).await }).await;
            let _ = this.update(cx, |app, cx| {
                if app.account_generation != generation { return; }
                app.history_loading = false;
                if let Ok((tracks, next)) = result {
                    if !more { app.history_tracks.clear(); }
                    app.history_tracks.extend(tracks);
                    app.history_cursor = next.filter(|v| !v.is_empty());
                    app.enqueue_missing_covers(cx);
                } else { app.history_error = true; }
                cx.notify();
            });
        }).detach();
    }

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

        let generation = self.account_generation;
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res =
                runtime::run_tokio(async move { api.get_playlist_items(&pid).await }).await;
            let _ = this.update(cx, |app, cx| {
                if generation != app.account_generation { return; }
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
        self.lists_revision = self.lists_revision.wrapping_add(1);
        self.playlist_mutating = true;
        self.library_notice = None;
        cx.notify();

        let generation = self.account_generation;
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.create_playlist(&title).await }).await;
            let _ = this.update(cx, |app, cx| {
                if generation != app.account_generation { return; }
                app.lists_revision = app.lists_revision.wrapping_add(1);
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
        self.lists_revision = self.lists_revision.wrapping_add(1);
        self.playlist_mutating = true;
        cx.notify();

        let generation = self.account_generation;
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res =
                runtime::run_tokio(async move { api.rename_playlist(&pid, &new_title).await })
                    .await;
            let _ = this.update(cx, |app, cx| {
                if generation != app.account_generation { return; }
                app.lists_revision = app.lists_revision.wrapping_add(1);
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
        self.lists_revision = self.lists_revision.wrapping_add(1);
        self.playlist_mutating = true;
        cx.notify();

        let generation = self.account_generation;
        let api = self.api.clone();
        let pid_del = pid.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.delete_playlist(&pid_del).await }).await;
            let _ = this.update(cx, |app, cx| {
                if generation != app.account_generation { return; }
                app.lists_revision = app.lists_revision.wrapping_add(1);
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
        let generation = self.account_generation;
        let api = self.api.clone();
        let pid_clone = playlist_id.clone();
        let track_clone = track.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move {
                api.add_track_to_playlist(&pid_clone, &track_clone).await
            })
            .await;
            let _ = this.update(cx, |app, cx| {
                if generation != app.account_generation { return; }
                app.lists_revision = app.lists_revision.wrapping_add(1);
                if let Ok(item_id) = res {
                    if !app.playlist_item_ids.contains(&item_id) {
                        if let Some(pl) = app.playlists.iter_mut().find(|p| p.id == playlist_id) {
                            pl.track_count += 1;
                        }
                        if let Some(pl) = app.selected_playlist.as_mut().filter(|p| p.id == playlist_id) {
                            pl.track_count += 1;
                            app.playlist_item_ids.push(item_id);
                            app.playlist_tracks.push(track);
                            app.enqueue_missing_covers(cx);
                        }
                    }
                    app.library_notice = Some("Трек добавлен в плейлист".into());
                } else {
                    app.library_issue = Some("Не удалось добавить трек".into());
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn remove_playlist_item(
        &mut self,
        playlist_id: String,
        item_id: String,
        cx: &mut Context<Self>,
    ) {
        if self.playlist_mutating { return; }
        self.playlist_mutating = true;
        self.lists_revision = self.lists_revision.wrapping_add(1);
        let generation = self.account_generation;
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let (pid, id) = (playlist_id.clone(), item_id.clone());
            let res = runtime::run_tokio(async move { api.remove_playlist_item(&pid, &id).await }).await;
            let _ = this.update(cx, |app, cx| {
                if generation != app.account_generation { return; }
                app.playlist_mutating = false;
                app.lists_revision = app.lists_revision.wrapping_add(1);
                if res.is_ok() {
                    if let Some(pl) = app.playlists.iter_mut().find(|p| p.id == playlist_id) {
                        pl.track_count = pl.track_count.saturating_sub(1);
                    }
                    if let Some(sel) = app.selected_playlist.as_mut().filter(|p| p.id == playlist_id) {
                        if let Some(idx) = app.playlist_item_ids.iter().position(|id| id == &item_id) {
                            app.playlist_item_ids.remove(idx);
                            app.playlist_tracks.remove(idx);
                            sel.track_count = sel.track_count.saturating_sub(1);
                        }
                    }
                } else { app.library_issue = Some("Не удалось удалить трек".into()); }
                cx.notify();
            });
        }).detach();
    }

    pub fn toggle_like(&mut self, track_id: String, cx: &mut Context<Self>) {
        let Some(track) = self.find_track_by_id(&track_id) else {
            return;
        };
        if !self.pending_likes.insert(track_id.clone()) { return; }
        self.likes_revision = self.likes_revision.wrapping_add(1);
        let original = self.liked_tracks.iter().position(|t| t.id == track_id);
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

        let generation = self.account_generation;
        let api = self.api.clone();
        let saved = track.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move {
                if was_liked { api.unlike_track(&track.id).await } else { api.like_track(&track).await }
            }).await;
            let _ = this.update(cx, |app, cx| {
                if generation != app.account_generation { return; }
                app.pending_likes.remove(&track_id);
                if res.is_err() {
                    if was_liked {
                        app.liked_ids.insert(track_id);
                        let at = original.unwrap_or(0).min(app.liked_tracks.len());
                        app.liked_tracks.insert(at, saved);
                    } else {
                        app.liked_ids.remove(&track_id);
                        app.liked_tracks.retain(|t| t.id != track_id);
                    }
                    app.library_issue = Some("Изменение избранного не сохранилось".into());
                }
                if app.pending_likes.is_empty() && app.last_library_sync.is_none() {
                    app.refresh_library(true, cx);
                }
                #[cfg(target_os = "macos")]
                if app.page == super::Page::Home && app.detail_stack.is_empty() {
                    app.enqueue_missing_covers(cx);
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn find_track_by_id(&self, track_id: &str) -> Option<Track> {
        self.queue
            .iter()
            .chain(self.popular.iter())
            .chain(self.liked_tracks.iter())
            .chain(self.history_tracks.iter())
            .chain(self.playlist_tracks.iter())
            .chain(self.search_results.iter())
            .chain(self.mixes.iter().flat_map(|m| m.tracks.iter()))
            .find(|t| t.id == track_id)
            .cloned()
    }

}
