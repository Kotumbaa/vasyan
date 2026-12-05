use super::VasyanApp;
use crate::runtime;
use gpui::Context;
use vasyan_core::lan_connect::extract_user_id_from_session;
use vasyan_core::storage::{self, AppSettings};

impl VasyanApp {
    pub(crate) fn save_settings(&self) {
        let settings = AppSettings {
            volume: self.volume,
            wave_vibe: self.wave_vibe.clone(),
            preferred_platform: self.preferred_platform.clone(),
            cache_max_mb: self.cache_max_mb,
        };
        runtime::tokio_runtime().spawn(async move {
            let _ = tokio::task::spawn_blocking(move || storage::save_settings(&settings)).await;
        });
    }

    pub fn refresh_cache_stats(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let stats = runtime::run_tokio(async move {
                tokio::task::spawn_blocking(storage::audio_cache_stats)
                    .await
                    .unwrap_or((0, 0))
            })
            .await;
            let _ = this.update(cx, |app, cx| {
                app.cache_stats = stats;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear_audio_cache_async(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let stats = runtime::run_tokio(async move {
                tokio::task::spawn_blocking(|| {
                    storage::clear_audio_cache();
                    storage::audio_cache_stats()
                })
                .await
                .unwrap_or((0, 0))
            })
            .await;
            let _ = this.update(cx, |app, cx| {
                app.cache_stats = stats;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn submit_login(&mut self, cx: &mut Context<Self>) {
        let password = self.password_input.read(cx).value.clone();
        self.submit_login_with_password(password, cx);
    }

    pub fn submit_login_with_password(&mut self, password: String, cx: &mut Context<Self>) {
        if self.login_loading {
            return;
        }
        let email = self.email_input.read(cx).value.trim().to_string();
        if email.is_empty() || password.is_empty() {
            self.login_error = Some("Введите email и пароль".to_string());
            cx.notify();
            return;
        }
        self.login_loading = true;
        self.login_error = None;
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.login(email, password).await }).await;
            let _ = this.update(cx, |app, cx| {
                app.login_loading = false;
                match res {
                    Ok(session) => {
                        storage::save_session(Some(&session));
                        app.logged_in = true;
                        app.login_error = None;
                        app.lan.set_user_id(extract_user_id_from_session(&session));
                        app.load_initial_data(cx);
                    }
                    Err(e) => {
                        app.login_error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn logout(&mut self, cx: &mut Context<Self>) {
        self.audio.stop();
        self.set_playback_state(false, false);
        self.current_index = None;
        self.queue.clear();
        self.original_queue.clear();
        self.active_stream = None;
        self.logged_in = false;
        self.now_playing_open = false;
        self.queue_open = false;
        self.now_playing_spring.set_target(0.0, true);
        self.queue_spring.set_target(0.0, true);
        self.dragging_seek = false;
        self.seek_preview_ms = None;
        self.dragging_vol = false;
        storage::save_session(None);
        self.lan_is_local_slave = false;
        self.lan_pending_seek = None;
        self.lan.set_user_id(None);
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.artist_cache.clear();
        self.album_cache.clear();
        self.resolved_artist_ids.clear();
        self.search_artists.clear();
        self.search_albums.clear();
        let api = self.api.clone();
        cx.spawn(async move |_, _| {
            runtime::run_tokio(async move { api.logout().await }).await;
        })
        .detach();
        cx.notify();
    }

    pub fn load_initial_data(&mut self, cx: &mut Context<Self>) {
        self.home_loading = true;
        self.home_error = None;
        self.library_loading = true;
        let api = self.api.clone();

        cx.spawn(async move |this, cx| {
            let (pop, mixes, liked, playlists) = runtime::run_tokio(async move {
                tokio::join!(
                    api.get_popular(),
                    api.get_daily_mixes(),
                    api.list_liked_tracks(),
                    api.list_playlists()
                )
            })
            .await;

            let _ = this.update(cx, |app, cx| {
                app.home_loading = false;
                app.library_loading = false;
                match pop {
                    Ok(tracks) => app.popular = tracks,
                    Err(e) => app.home_error = Some(e),
                }
                if let Ok(m) = mixes {
                    app.mixes = m;
                }
                if let Ok(l) = liked {
                    app.liked_ids = l.iter().map(|t| t.id.clone()).collect();
                    app.liked_tracks = l;
                }
                if let Ok(p) = playlists {
                    app.playlists = p;
                }
                app.enqueue_missing_covers(cx);
                cx.notify();
            });
        })
        .detach();
    }

}
