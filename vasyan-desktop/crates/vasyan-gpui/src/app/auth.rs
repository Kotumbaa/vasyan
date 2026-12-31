use super::VasyanApp;
use crate::runtime;
use gpui::Context;
use vasyan_core::lan_connect::extract_user_id_from_session;
use vasyan_core::storage::{self, AppSettings};

pub(super) fn settings_writer() -> tokio::sync::watch::Sender<Option<AppSettings>> {
    let (tx, mut rx) = tokio::sync::watch::channel(None::<AppSettings>);
    runtime::tokio_runtime().spawn(async move {
        while rx.changed().await.is_ok() {
            // Coalesce bursts and serialize disk writes so older snapshots cannot win.
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            let latest = rx.borrow_and_update().clone();
            if let Some(settings) = latest {
                let _ = tokio::task::spawn_blocking(move || storage::save_settings(&settings)).await;
            }
        }
    });
    tx
}

impl VasyanApp {
    pub(crate) fn save_settings(&self) {
        let settings = AppSettings {
            #[cfg(any(windows, target_os = "macos"))]
            update_channel: self.updates.channel,
            #[cfg(any(windows, target_os = "macos"))]
            dismissed_version: self.updates.dismissed_version.clone(),
            #[cfg(target_os = "macos")]
            opaque_background: self.opaque_background,
            volume: self.volume,
            wave_vibe: self.wave_vibe.clone(),
            wave_exploration: self.wave_exploration,
            preferred_platform: self.preferred_platform.clone(),
            cache_max_mb: self.cache_max_mb,
            smooth_transition: self.smooth_transition,
            use_railway_server: self.use_railway_server,
        };
        self.settings_writer.send_replace(Some(settings));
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

    fn reset_auth_form(&mut self, registering: bool, cx: &mut Context<Self>) {
        self.registering = registering;
        self.register_ambiguous = false;
        self.login_error = None;
        self.email_input.update(cx, |input, cx| {
            input.placeholder = if registering { "Почта" } else { "Почта или имя пользователя" }.into();
            cx.notify();
        });
        self.password_input.update(cx, |input, cx| {
            input.placeholder = if registering { "Пароль от 6 символов" } else { "Пароль" }.into();
            input.set_value(String::new(), cx);
        });
        cx.notify();
    }

    pub fn toggle_registration(&mut self, cx: &mut Context<Self>) {
        if !self.login_loading {
            self.reset_auth_form(!self.registering, cx);
        }
    }

    /// Switches from registration to login while preserving typed email and password,
    /// then attempts sign-in without re-submitting `POST /v1/auth/register`.
    pub fn try_login_after_register_error(&mut self, cx: &mut Context<Self>) {
        if self.login_loading {
            return;
        }
        self.registering = false;
        self.register_ambiguous = false;
        self.login_error = None;
        self.email_input.update(cx, |input, cx| {
            input.placeholder = "Почта или имя пользователя".into();
            cx.notify();
        });
        self.password_input.update(cx, |input, cx| {
            input.placeholder = "Пароль".into();
            cx.notify();
        });
        self.submit_login(cx);
    }

    pub fn run_network_diagnostics(&mut self, cx: &mut Context<Self>) {
        if self.diag_running {
            return;
        }
        self.diag_running = true;
        cx.notify();
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let results = runtime::run_tokio(async move { api.run_network_diagnostics().await }).await;
            let _ = this.update(cx, |app, cx| {
                app.diag_running = false;
                app.diag_results = results;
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
        let username = self.registering.then(|| self.username_input.read(cx).value.trim().to_owned());
        if email.is_empty() || password.is_empty() {
            self.login_error = Some(if self.registering {
                "Введите почту и придумайте пароль."
            } else {
                "Введите почту или имя пользователя и пароль."
            }.to_string());
            cx.notify();
            return;
        }
        self.login_loading = true;
        self.login_error = None;
        self.register_ambiguous = false;
        let was_registering = username.is_some();
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move {
                match username {
                    Some(name) => api.register(email, password, name).await,
                    None => api.login(email, password).await,
                }
            }).await;
            let _ = this.update(cx, |app, cx| {
                app.login_loading = false;
                match res {
                    Ok(session) => {
                        app.reset_auth_form(false, cx);
                        app.username_input.update(cx, |input, cx| input.set_value(String::new(), cx));
                        app.email_input.update(cx, |input, cx| input.set_value(String::new(), cx));
                        app.logged_in = true;
                        app.search_owner = extract_user_id_from_session(&session);
                        app.recent_queries = app.search_owner.as_deref().map(storage::load_searches).unwrap_or_default();
                        app.lan.set_user_id(app.search_owner.clone());
                        app.load_initial_data(cx);
                    }
                    Err(e) => {
                        app.register_ambiguous = was_registering
                            && (e.contains("Попробовать войти")
                                || e.contains("Ответ от сервера прервался"));
                        app.login_error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn logout(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        {
            self.sleep_timer = None;
        }
        crate::playback::cancel_prefetches();
        self.cancel_wave();
        self.account_generation = self.account_generation.wrapping_add(1);
        self.popular_timer = None;
        self.popular_loading = false;
        self.home_loading = false;
        self.search_generation = self.search_generation.wrapping_add(1);
        self.search_task = None;
        self.search_loading = false;
        self.search_results.clear();
        self.library_scroll.reset();
        self.playlists_scroll.reset();
        self.playlist_tracks_scroll.reset();
        self.listening = Default::default();
        self.playback_core = vasyan_core::playback_core::PlaybackCore::new();
        #[cfg(target_os = "macos")]
        self.wave_art.clear(cx);
        self.liked_tracks.clear();
        self.pending_likes.clear();
        self.history_tracks.clear();
        self.history_loading = false;
        self.history_error = false;
        self.history_cursor = None;
        self.last_library_sync = None;
        self.library_issue = None;
        self.library_notice = None;
        self.library_loading = false;
        self.playlist_loading = false;
        self.playlist_mutating = false;
        self.playlist_item_ids.clear();
        self.liked_ids.clear();
        self.mixes.clear();
        self.playlists.clear();
        self.playlist_tracks.clear();
        self.selected_playlist = None;
        self.audio.next_track_epoch();
        self.audio.stop();
        self.set_playback_state(false, false);
        self.current_index = None;
        self.queue.clear();
        self.original_queue.clear();
        if let Some(vasyan_core::audio::ActiveStreamSource::ProgressiveLive { buffer, .. }) =
            self.active_stream.take()
        {
            buffer.cancel();
        }
        self.search_owner = None;
        self.recent_queries.clear();
        self.show_queries = true;
        self.search_input.update(cx, |input, cx| input.set_value(String::new(), cx));
        self.logged_in = false;
        self.now_playing_open = false;
        self.queue_open = false;
        self.queue_spring.set_target(0.0, true);
        self.dragging_seek = false;
        self.seek_preview_ms = None;
        self.dragging_vol = false;
        self.lan_is_local_slave = false;
        self.lan_incoming = None;
        self.lan_outgoing = None;
        self.lan_pending_seek = None;
        self.lan.set_user_id(None);
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.artist_cache.clear();
        self.album_cache.clear();
        self.resolved_artist_ids.clear();
        self.search_artists.clear();
        self.search_albums.clear();
        // Outstanding requests keep the old session and cannot use the next account.
        let api = std::mem::replace(
            &mut self.api,
            vasyan_core::api::VasyanApi::from_settings(self.use_railway_server, None),
        );
        cx.spawn(async move |_, _| {
            runtime::run_tokio(async move { api.logout().await }).await;
        })
        .detach();
        cx.notify();
    }

    pub(super) fn refresh_popular(&mut self, cx: &mut Context<Self>) {
        if !self.logged_in { return; }
        // Replacing the task cancels the previous timer on focus and navigation.
        self.popular_timer = Some(cx.spawn(async move |this, cx| {
            loop {
                gpui::Timer::after(std::time::Duration::from_secs(300)).await;
                if this.update(cx, |app, cx| {
                    if app.page == super::Page::Home { app.fetch_popular(cx); }
                }).is_err() { break; }
            }
        }));
        self.fetch_popular(cx);
    }

    fn fetch_popular(&mut self, cx: &mut Context<Self>) {
        if self.popular_loading || !self.logged_in { return; }
        self.popular_loading = true;
        self.home_error = None;
        let generation = self.account_generation;
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let result = runtime::run_tokio(async move { api.get_popular().await }).await;
            let _ = this.update(cx, |app, cx| {
                if generation != app.account_generation { return; }
                app.popular_loading = false;
                match result {
                    Ok(tracks) => app.popular = tracks,
                    Err(e) => app.home_error = Some(e),
                }
                app.enqueue_missing_covers(cx);
                cx.notify();
            });
        }).detach();
    }

    pub fn load_initial_data(&mut self, cx: &mut Context<Self>) {
        let generation = self.account_generation;
        self.home_loading = true;
        self.refresh_popular(cx);
        self.refresh_library(true, cx);
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let mixes = runtime::run_tokio(async move { api.get_daily_mixes().await }).await;
            let _ = this.update(cx, |app, cx| {
                if generation != app.account_generation { return; }
                app.home_loading = false;
                if let Ok(m) = mixes { app.mixes = m; }
                app.enqueue_missing_covers(cx);
                cx.notify();
            });
        }).detach();
    }

    pub fn submit_yandex_token(&mut self, cx: &mut Context<Self>) {
        if self.yandex_loading {
            return;
        }
        let raw_token = self.yandex_token_input.read(cx).value.trim().to_string();
        if raw_token.is_empty() {
            self.yandex_status_message =
                Some("Вставьте OAuth-токен или ссылку редиректа Яндекс Музыки".to_string());
            cx.notify();
            return;
        }
        self.yandex_loading = true;
        self.yandex_status_message = Some("Проверяем токен Яндекс Музыки…".to_string());
        cx.notify();

        let http = self.api.http().clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move {
                vasyan_core::yandex_music::verify_and_save_token(&http, &raw_token).await
            })
            .await;
            let _ = this.update(cx, |app, cx| {
                app.yandex_loading = false;
                match res {
                    Ok(status) => {
                        app.yandex_connected = true;
                        app.yandex_account_label = Some(if status.has_plus {
                            format!("{} · Плюс", status.login)
                        } else {
                            status.login
                        });
                        app.yandex_status_message = Some("Яндекс Музыка подключена".to_string());
                        app.yandex_token_input.update(cx, |input, cx| {
                            input.value.clear();
                            cx.notify();
                        });
                        app.refresh_streams();
                    }
                    Err(err) => {
                        app.yandex_status_message = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn disconnect_yandex_music(&mut self, cx: &mut Context<Self>) {
        vasyan_core::yandex_music::disconnect();
        self.yandex_connected = false;
        self.yandex_account_label = None;
        self.yandex_status_message = Some("Яндекс Музыка отключена".to_string());
        if self.preferred_platform == "yandex" {
            self.preferred_platform = "youtube".to_string();
            self.save_settings();
        }
        self.refresh_streams();
        cx.notify();
    }

    pub fn start_youtube_oauth(&mut self, cx: &mut Context<Self>) {
        if self.yt_oauth_loading {
            return;
        }
        vasyan_core::logger::log("yt_auth", "Starting YouTube TV OAuth device flow");
        self.yt_oauth_gen = self.yt_oauth_gen.wrapping_add(1);
        let oauth_gen = self.yt_oauth_gen;
        self.yt_oauth_loading = true;
        self.yt_oauth_error = None;
        self.yt_oauth_device = None;
        cx.notify();

        let http = self.api.http().clone();
        cx.spawn(async move |this, cx| {
            let start_http = http.clone();
            let start_res = runtime::run_tokio(async move {
                vasyan_core::youtube_auth::start_device_flow(&start_http).await
            })
            .await;
            let info = match start_res {
                Ok(info) => {
                    vasyan_core::logger::log(
                        "yt_auth",
                        format!("Received device code for {}", info.verification_url),
                    );
                    info
                }
                Err(err) => {
                    vasyan_core::logger::log("yt_auth", format!("start_device_flow error: {err}"));
                    let _ = this.update(cx, |app, cx| {
                        if app.yt_oauth_gen == oauth_gen {
                            app.yt_oauth_loading = false;
                            app.yt_oauth_error = Some(err);
                            cx.notify();
                        }
                    });
                    return;
                }
            };

            let _ = this.update(cx, |app, cx| {
                if app.yt_oauth_gen != oauth_gen {
                    return;
                }
                app.yt_oauth_loading = false;
                app.yt_oauth_device = Some(info.clone());
                cx.open_url(&info.verification_url);
                cx.notify();
            });

            let mut interval_secs = info.interval.max(3);
            let deadline =
                std::time::Instant::now() + std::time::Duration::from_secs(info.expires_in);

            loop {
                runtime::run_tokio(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(interval_secs)).await;
                })
                .await;

                let active = this
                    .update(cx, |app, _| app.yt_oauth_gen == oauth_gen)
                    .unwrap_or(false);
                if !active || std::time::Instant::now() >= deadline {
                    let _ = this.update(cx, |app, cx| {
                        if app.yt_oauth_gen == oauth_gen {
                            app.yt_oauth_device = None;
                            app.yt_oauth_error =
                                Some("Время ожидания кода истекло, попробуйте снова".to_string());
                            cx.notify();
                        }
                    });
                    break;
                }

                let poll_http = http.clone();
                let poll_info = info.clone();
                match runtime::run_tokio(async move {
                    vasyan_core::youtube_auth::poll_device_token(&poll_http, &poll_info).await
                })
                .await
                {
                    Ok(vasyan_core::youtube_auth::DevicePollStatus::Pending) => {}
                    Ok(vasyan_core::youtube_auth::DevicePollStatus::SlowDown) => {
                        interval_secs = (interval_secs + 5).min(20);
                    }
                    Ok(vasyan_core::youtube_auth::DevicePollStatus::Authorized(_)) => {
                        let _ = this.update(cx, |app, cx| {
                            if app.yt_oauth_gen == oauth_gen {
                                app.yt_oauth_signed_in = true;
                                app.yt_oauth_device = None;
                                app.yt_oauth_error = None;
                                cx.notify();
                            }
                        });
                        break;
                    }
                    Ok(vasyan_core::youtube_auth::DevicePollStatus::Expired(msg)) => {
                        let _ = this.update(cx, |app, cx| {
                            if app.yt_oauth_gen == oauth_gen {
                                app.yt_oauth_device = None;
                                app.yt_oauth_error = Some(msg);
                                cx.notify();
                            }
                        });
                        break;
                    }
                    Err(err) => {
                        let _ = this.update(cx, |app, cx| {
                            if app.yt_oauth_gen == oauth_gen {
                                app.yt_oauth_device = None;
                                app.yt_oauth_error = Some(err);
                                cx.notify();
                            }
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    pub fn cancel_youtube_oauth(&mut self, cx: &mut Context<Self>) {
        self.yt_oauth_gen = self.yt_oauth_gen.wrapping_add(1);
        self.yt_oauth_loading = false;
        self.yt_oauth_device = None;
        self.yt_oauth_error = None;
        cx.notify();
    }

    pub fn sign_out_youtube_oauth(&mut self, cx: &mut Context<Self>) {
        self.yt_oauth_gen = self.yt_oauth_gen.wrapping_add(1);
        self.yt_oauth_signed_in = false;
        self.yt_oauth_loading = false;
        self.yt_oauth_device = None;
        self.yt_oauth_error = None;
        cx.notify();

        runtime::tokio_runtime().spawn(async {
            vasyan_core::youtube_auth::set_session(None).await;
        });
    }
}
