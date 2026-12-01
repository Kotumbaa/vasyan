#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod audio;
mod innertube;
mod logger;
mod models;
mod storage;
mod ui;
mod views;

use api::LinerApi;
use audio::{
    effective_audio_volume, normalization_gain, play_cached_bytes, play_from_source,
    prepare_and_play, ActiveStreamSource, AudioEngine,
};
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::{column, image, row};
use iced::{Color, Element, Length, Subscription, Task, Theme};
use models::{AuthSession, DailyMixItem, Track, UserPlaylist};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

const MAX_COVER_CACHE: usize = 80;
pub(crate) const WAVE_VIBES: &[(&str, &str)] = &[
    ("all", "Для меня"),
    ("favorite", "Любимое"),
    ("discover", "Незнакомое"),
    ("energy", "Бодрое"),
    ("calm", "Спокойное"),
];

fn main() -> iced::Result {
    #[cfg(target_os = "windows")]
    {
        if std::env::var_os("WGPU_BACKEND").is_none() {
            std::env::set_var("WGPU_BACKEND", "dx12");
        }
        if std::env::var_os("WGPU_POWER_PREF").is_none() {
            std::env::set_var("WGPU_POWER_PREF", "low");
        }
    }

    iced::application("vasyan", VasyanApp::update, VasyanApp::view)
        .subscription(VasyanApp::subscription)
        .theme(|_| Theme::Dark)
        .font(ui::theme::SF_PRO_REGULAR_BYTES)
        .font(ui::theme::SF_PRO_MEDIUM_BYTES)
        .font(ui::theme::SF_PRO_SEMIBOLD_BYTES)
        .font(ui::theme::SF_PRO_BOLD_BYTES)
        .default_font(ui::theme::FONT_REGULAR)
        .window(iced::window::Settings {
            size: iced::Size::new(1240.0, 800.0),
            min_size: Some(iced::Size::new(920.0, 620.0)),
            decorations: false,
            ..Default::default()
        })
        .run_with(VasyanApp::new)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Home,
    Search,
    Library,
    Queue,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepeatMode {
    Off,
    All,
    One,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    WindowDrag,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,

    EmailChanged(String),
    PasswordChanged(String),
    SubmitLogin,
    LoginFinished(Result<AuthSession, String>),
    Logout,
    LogoutFinished,

    SelectTab(Tab),
    HomeLoaded {
        mixes: Vec<DailyMixItem>,
        popular: Vec<Track>,
    },
    LibraryLoaded {
        liked: Vec<Track>,
        playlists: Vec<UserPlaylist>,
    },
    LikedIdsLoaded(Vec<Track>),
    ToggleLike(Track),
    LikeFinished {
        track_id: String,
        liked: bool,
        ok: bool,
    },
    OpenPlaylist(String, String),
    ClosePlaylist,
    PlaylistLoaded {
        playlist_id: String,
        result: Result<Vec<Track>, String>,
    },
    SelectWaveVibe(String),
    CoverLoaded(String, Option<ui::ambient::ProcessedCover>),

    SearchQueryChanged(String),
    SubmitSearch,
    SearchFinished(Result<Vec<Track>, String>),

    StartMyWave,
    WaveLoaded(Result<Vec<Track>, String>),
    WaveRefilled(Result<Vec<Track>, String>),
    PlayQueue(Vec<Track>, usize),
    StreamStarted {
        epoch: u64,
        track_id: String,
        source_label: String,
        norm_gain: f32,
        duration_ms: u64,
        active_stream: Option<ActiveStreamSource>,
        measured_loudness_db: Option<f32>,
        result: Result<(), String>,
    },
    Tick,
    SeekPreview(f32),
    SeekCommit,
    SeekFinished {
        epoch: u64,
        result: Result<(), String>,
    },
    TogglePlayPause,
    NextTrack,
    PrevTrack,
    ToggleShuffle,
    CycleRepeat,
    JumpToQueueIndex(usize),
    ClearQueue,
    SetPreferredPlatform(String),
    ClearAudioCache,
    KeyPressed(Key, Modifiers),
    VolumeChanged(f32),
    VolumeCommit,
    ToggleDebugLogs,
    RefreshLogs,
    ClearLogs,
}

pub(crate) struct VasyanApp {
    pub(crate) api: LinerApi,
    pub(crate) audio: AudioEngine,
    pub(crate) session: Option<AuthSession>,

    // Login state
    pub(crate) email: String,
    pub(crate) password: String,
    pub(crate) login_loading: bool,
    pub(crate) login_error: Option<String>,

    // Navigation & data
    pub(crate) active_tab: Tab,
    pub(crate) mixes: Vec<DailyMixItem>,
    pub(crate) popular: Vec<Track>,
    pub(crate) liked_tracks: Vec<Track>,
    pub(crate) liked_ids: HashSet<String>,
    pub(crate) playlists: Vec<UserPlaylist>,
    pub(crate) selected_playlist: Option<(String, String)>,
    pub(crate) playlist_tracks: Vec<Track>,
    pub(crate) playlist_loading: bool,
    pub(crate) home_loading: bool,
    pub(crate) library_loading: bool,
    pub(crate) wave_vibe: String,
    pub(crate) preferred_platform: String,
    pub(crate) cache_max_mb: u64,
    pub(crate) cache_stats: (usize, u64),
    pub(crate) loudness_map: HashMap<String, f32>,
    pub(crate) cover_cache: HashMap<String, image::Handle>,
    pub(crate) cover_ambient: HashMap<String, ui::ambient::CoverAmbient>,
    pub(crate) cover_order: VecDeque<String>,
    pub(crate) cover_loading: HashSet<String>,

    // Search
    pub(crate) search_query: String,
    pub(crate) search_results: Vec<Track>,
    pub(crate) search_loading: bool,

    // Player
    pub(crate) queue: Vec<Track>,
    pub(crate) original_queue: Vec<Track>,
    pub(crate) current_index: Option<usize>,
    pub(crate) repeat_mode: RepeatMode,
    pub(crate) is_shuffled: bool,
    pub(crate) is_playing: bool,
    pub(crate) is_buffering: bool,
    pub(crate) volume: f32,
    pub(crate) current_norm_gain: f32,
    pub(crate) active_source: Option<String>,
    pub(crate) active_stream: Option<ActiveStreamSource>,
    pub(crate) position_ms: u64,
    pub(crate) duration_ms: u64,
    pub(crate) is_seeking: bool,
    pub(crate) seek_preview_ms: u64,
    pub(crate) is_wave_active: bool,
    pub(crate) wave_refilling: bool,
    pub(crate) player_error: Option<String>,
    pub(crate) show_debug_logs: bool,
    pub(crate) debug_logs: Vec<String>,
}

impl VasyanApp {
    fn new() -> (Self, Task<Message>) {
        let saved_session = storage::load_session();
        let settings = storage::load_settings();
        let api = LinerApi::new(saved_session.clone());
        let audio = AudioEngine::new();
        let is_logged_in = saved_session.is_some();

        let app = Self {
            api: api.clone(),
            audio,
            session: saved_session,
            email: String::new(),
            password: String::new(),
            login_loading: false,
            login_error: None,
            active_tab: Tab::Home,
            mixes: Vec::new(),
            popular: Vec::new(),
            liked_tracks: Vec::new(),
            liked_ids: HashSet::new(),
            playlists: Vec::new(),
            selected_playlist: None,
            playlist_tracks: Vec::new(),
            playlist_loading: false,
            home_loading: is_logged_in,
            library_loading: false,
            wave_vibe: settings.wave_vibe,
            preferred_platform: settings.preferred_platform,
            cache_max_mb: settings.cache_max_mb,
            cache_stats: storage::audio_cache_stats(),
            loudness_map: storage::load_loudness_map(),
            cover_cache: HashMap::new(),
            cover_ambient: HashMap::new(),
            cover_order: VecDeque::new(),
            cover_loading: HashSet::new(),
            search_query: String::new(),
            search_results: Vec::new(),
            search_loading: false,
            queue: Vec::new(),
            original_queue: Vec::new(),
            current_index: None,
            repeat_mode: RepeatMode::Off,
            is_shuffled: false,
            is_playing: false,
            is_buffering: false,
            volume: settings.volume.clamp(0.0, 1.0),
            current_norm_gain: 0.90,
            active_source: None,
            active_stream: None,
            position_ms: 0,
            duration_ms: 0,
            is_seeking: false,
            seek_preview_ms: 0,
            is_wave_active: false,
            wave_refilling: false,
            player_error: None,
            show_debug_logs: false,
            debug_logs: logger::snapshot(),
        };

        let init_task = if is_logged_in {
            Task::batch([
                Self::load_home_task(api.clone()),
                Self::load_liked_ids_task(api),
            ])
        } else {
            Task::none()
        };

        (app, init_task)
    }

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
        let is_liked = self.liked_ids.contains(&track.id);
        let cover = track
            .cover
            .as_ref()
            .and_then(|c| c.url.as_deref())
            .and_then(|u| self.cover_cache.get(u));
        ui::components::track_row(
            track,
            cover,
            is_active,
            is_liked,
            accent,
            on_play,
            Message::ToggleLike(track.clone()),
        )
    }

    fn load_liked_ids_task(api: LinerApi) -> Task<Message> {
        Task::perform(
            async move { api.list_liked_tracks().await.unwrap_or_default() },
            Message::LikedIdsLoaded,
        )
    }

    fn enqueue_covers(&mut self, urls: impl IntoIterator<Item = String>) -> Task<Message> {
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

    fn load_home_task(api: LinerApi) -> Task<Message> {
        Task::perform(
            async move {
                let mixes = api.get_daily_mixes().await.unwrap_or_default();
                let popular = api.get_popular().await.unwrap_or_default();
                (mixes, popular)
            },
            |(mixes, popular)| Message::HomeLoaded { mixes, popular },
        )
    }

    fn load_library_task(api: LinerApi) -> Task<Message> {
        Task::perform(
            async move {
                let liked = api.list_liked_tracks().await.unwrap_or_default();
                let playlists = api.list_playlists().await.unwrap_or_default();
                (liked, playlists)
            },
            |(liked, playlists)| Message::LibraryLoaded { liked, playlists },
        )
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![iced::keyboard::on_key_press(|key, modifiers| {
            Some(Message::KeyPressed(key, modifiers))
        })];
        if self.is_playing {
            subs.push(iced::time::every(Duration::from_millis(250)).map(|_| Message::Tick));
        }
        Subscription::batch(subs)
    }

    fn save_settings_state(&self) {
        storage::save_settings(&storage::AppSettings {
            volume: self.volume,
            wave_vibe: self.wave_vibe.clone(),
            preferred_platform: self.preferred_platform.clone(),
            cache_max_mb: self.cache_max_mb,
        });
    }

    fn seek_to(&mut self, target_ms: u64) -> Task<Message> {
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

    fn maybe_refill_wave(&mut self, index: usize) -> Task<Message> {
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
        Task::perform(
            async move { api.get_my_wave(&vibe, exclude_ids).await },
            Message::WaveRefilled,
        )
    }

    fn play_index(&mut self, index: usize) -> Task<Message> {
        let Some(track) = self.queue.get(index).cloned() else {
            return Task::none();
        };
        self.current_index = Some(index);
        self.is_buffering = true;
        self.is_playing = false;
        self.position_ms = 0;
        self.duration_ms = track.duration_ms;
        self.is_seeking = false;
        self.active_stream = None;
        self.player_error = None;
        logger::log("player", format!("play_index({index}): {} — {}", track.artist_names(), track.title));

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

        Task::batch([play_task, self.maybe_refill_wave(index), cover_task])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowDrag => iced::window::get_latest()
                .then(|id| id.map(iced::window::drag).unwrap_or_else(Task::none)),
            Message::WindowMinimize => iced::window::get_latest().then(|id| {
                id.map(|w| iced::window::minimize(w, true))
                    .unwrap_or_else(Task::none)
            }),
            Message::WindowToggleMaximize => iced::window::get_latest()
                .then(|id| id.map(iced::window::toggle_maximize).unwrap_or_else(Task::none)),
            Message::WindowClose => {
                self.audio.stop();
                iced::window::get_latest()
                    .then(|id| id.map(iced::window::close).unwrap_or_else(Task::none))
            }
            Message::EmailChanged(v) => {
                self.email = v;
                Task::none()
            }
            Message::PasswordChanged(v) => {
                self.password = v;
                Task::none()
            }
            Message::SubmitLogin => {
                if self.email.trim().is_empty() || self.password.is_empty() || self.login_loading {
                    return Task::none();
                }
                self.login_loading = true;
                self.login_error = None;
                let api = self.api.clone();
                let email = self.email.trim().to_string();
                let password = self.password.clone();
                Task::perform(
                    async move { api.login(email, password).await },
                    Message::LoginFinished,
                )
            }
            Message::LoginFinished(res) => {
                self.login_loading = false;
                match res {
                    Ok(sess) => {
                        self.session = Some(sess);
                        self.password.clear();
                        self.home_loading = true;
                        Task::batch([
                            Self::load_home_task(self.api.clone()),
                            Self::load_liked_ids_task(self.api.clone()),
                        ])
                    }
                    Err(err) => {
                        self.login_error = Some(err);
                        Task::none()
                    }
                }
            }
            Message::Logout => {
                self.audio.stop();
                let api = self.api.clone();
                Task::perform(async move { api.logout().await }, |_| {
                    Message::LogoutFinished
                })
            }
            Message::LogoutFinished => {
                self.session = None;
                self.queue.clear();
                self.original_queue.clear();
                self.current_index = None;
                self.is_playing = false;
                self.is_buffering = false;
                self.active_stream = None;
                self.position_ms = 0;
                self.duration_ms = 0;
                self.is_seeking = false;
                self.is_wave_active = false;
                self.wave_refilling = false;
                self.is_shuffled = false;
                self.liked_ids.clear();
                self.liked_tracks.clear();
                self.playlists.clear();
                self.selected_playlist = None;
                self.playlist_tracks.clear();
                self.playlist_loading = false;
                Task::none()
            }
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                if tab == Tab::Settings {
                    self.cache_stats = storage::audio_cache_stats();
                    if self.show_debug_logs {
                        self.debug_logs = logger::snapshot();
                    }
                }
                if tab == Tab::Library && self.liked_tracks.is_empty() && !self.library_loading {
                    self.library_loading = true;
                    return Self::load_library_task(self.api.clone());
                }
                Task::none()
            }
            Message::HomeLoaded { mixes, popular } => {
                self.home_loading = false;
                let urls: Vec<String> = mixes
                    .iter()
                    .filter_map(|m| m.tracks.first()?.cover.as_ref()?.url.clone())
                    .chain(
                        popular
                            .iter()
                            .take(25)
                            .filter_map(|t| t.cover.as_ref()?.url.clone()),
                    )
                    .collect();
                self.mixes = mixes;
                self.popular = popular;
                self.enqueue_covers(urls)
            }
            Message::LibraryLoaded { liked, playlists } => {
                self.library_loading = false;
                self.liked_ids = liked.iter().map(|t| t.id.clone()).collect();
                let urls: Vec<String> = playlists
                    .iter()
                    .filter_map(|p| p.cover_urls.first().cloned())
                    .chain(
                        liked
                            .iter()
                            .take(24)
                            .filter_map(|t| t.cover.as_ref()?.url.clone()),
                    )
                    .collect();
                self.liked_tracks = liked;
                self.playlists = playlists;
                self.enqueue_covers(urls)
            }
            Message::LikedIdsLoaded(tracks) => {
                self.liked_ids = tracks.iter().map(|t| t.id.clone()).collect();
                let urls: Vec<String> = if self.liked_tracks.is_empty() {
                    let u: Vec<String> = tracks
                        .iter()
                        .take(24)
                        .filter_map(|t| t.cover.as_ref()?.url.clone())
                        .collect();
                    self.liked_tracks = tracks;
                    u
                } else {
                    Vec::new()
                };
                self.enqueue_covers(urls)
            }
            Message::ToggleLike(track) => {
                let was_liked = self.liked_ids.contains(&track.id);
                let now_liked = !was_liked;
                if now_liked {
                    self.liked_ids.insert(track.id.clone());
                    if !self.liked_tracks.iter().any(|t| t.id == track.id) {
                        self.liked_tracks.insert(0, track.clone());
                    }
                } else {
                    self.liked_ids.remove(&track.id);
                    self.liked_tracks.retain(|t| t.id != track.id);
                }
                let api = self.api.clone();
                let track_id = track.id.clone();
                Task::perform(
                    async move {
                        let res = if now_liked {
                            api.like_track(&track).await
                        } else {
                            api.unlike_track(&track.id).await
                        };
                        (track_id, now_liked, res.is_ok())
                    },
                    |(track_id, liked, ok)| Message::LikeFinished {
                        track_id,
                        liked,
                        ok,
                    },
                )
            }
            Message::LikeFinished {
                track_id,
                liked,
                ok,
            } => {
                if !ok {
                    if liked {
                        self.liked_ids.remove(&track_id);
                        self.liked_tracks.retain(|t| t.id != track_id);
                    } else {
                        self.liked_ids.insert(track_id);
                    }
                }
                Task::none()
            }
            Message::OpenPlaylist(id, title) => {
                self.selected_playlist = Some((id.clone(), title));
                self.playlist_tracks.clear();
                self.playlist_loading = true;
                let api = self.api.clone();
                Task::perform(
                    async move {
                        let res = api.get_playlist_tracks(&id).await;
                        (id, res)
                    },
                    |(playlist_id, result)| Message::PlaylistLoaded {
                        playlist_id,
                        result,
                    },
                )
            }
            Message::ClosePlaylist => {
                self.selected_playlist = None;
                self.playlist_tracks.clear();
                self.playlist_loading = false;
                Task::none()
            }
            Message::PlaylistLoaded {
                playlist_id,
                result,
            } => {
                if self
                    .selected_playlist
                    .as_ref()
                    .map(|(id, _)| id.as_str())
                    != Some(playlist_id.as_str())
                {
                    return Task::none();
                }
                self.playlist_loading = false;
                if let Ok(tracks) = result {
                    let urls: Vec<String> = tracks
                        .iter()
                        .take(24)
                        .filter_map(|t| t.cover.as_ref()?.url.clone())
                        .collect();
                    self.playlist_tracks = tracks;
                    return self.enqueue_covers(urls);
                }
                Task::none()
            }
            Message::SelectWaveVibe(vibe) => {
                self.wave_vibe = vibe;
                self.save_settings_state();
                Task::none()
            }
            Message::CoverLoaded(url, processed_opt) => {
                self.cover_loading.remove(&url);
                if let Some(processed) = processed_opt {
                    if !self.cover_cache.contains_key(&url) {
                        self.cover_order.push_back(url.clone());
                    }
                    self.cover_cache.insert(url.clone(), processed.rounded_handle);
                    self.cover_ambient.insert(url, processed.ambient);
                    while self.cover_order.len() > MAX_COVER_CACHE {
                        if let Some(oldest) = self.cover_order.pop_front() {
                            self.cover_cache.remove(&oldest);
                            self.cover_ambient.remove(&oldest);
                        }
                    }
                }
                Task::none()
            }
            Message::SearchQueryChanged(q) => {
                self.search_query = q;
                Task::none()
            }
            Message::SubmitSearch => {
                let q = self.search_query.trim().to_string();
                if q.is_empty() {
                    return Task::none();
                }
                self.search_loading = true;
                let api = self.api.clone();
                Task::perform(
                    async move { api.search_tracks(&q).await },
                    Message::SearchFinished,
                )
            }
            Message::SearchFinished(res) => {
                self.search_loading = false;
                if let Ok(tracks) = res {
                    let urls: Vec<String> = tracks
                        .iter()
                        .take(24)
                        .filter_map(|t| t.cover.as_ref()?.url.clone())
                        .collect();
                    self.search_results = tracks;
                    return self.enqueue_covers(urls);
                }
                Task::none()
            }
            Message::StartMyWave => {
                self.is_buffering = true;
                self.is_wave_active = true;
                self.wave_refilling = false;
                self.player_error = None;
                let api = self.api.clone();
                let vibe = self.wave_vibe.clone();
                Task::perform(
                    async move { api.get_my_wave(&vibe, Vec::new()).await },
                    Message::WaveLoaded,
                )
            }
            Message::WaveLoaded(res) => match res {
                Ok(tracks) if !tracks.is_empty() => {
                    self.is_shuffled = false;
                    self.original_queue = tracks.clone();
                    self.queue = tracks;
                    self.play_index(0)
                }
                Ok(_) => {
                    self.is_buffering = false;
                    self.player_error = Some("Моя волна вернула пустой список".to_string());
                    Task::none()
                }
                Err(e) => {
                    self.is_buffering = false;
                    self.player_error = Some(e);
                    Task::none()
                }
            },
            Message::WaveRefilled(res) => {
                self.wave_refilling = false;
                if let Ok(tracks) = res {
                    let mut existing: HashSet<String> =
                        self.queue.iter().map(|t| t.id.clone()).collect();
                    for t in tracks {
                        if existing.insert(t.id.clone()) {
                            self.original_queue.push(t.clone());
                            self.queue.push(t);
                        }
                    }
                }
                Task::none()
            }
            Message::PlayQueue(tracks, idx) => {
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
            Message::StreamStarted {
                epoch,
                track_id,
                source_label,
                norm_gain,
                duration_ms,
                active_stream,
                measured_loudness_db,
                result,
            } => {
                if epoch != self.audio.current_epoch() {
                    return Task::none();
                }
                self.is_buffering = false;
                match result {
                    Ok(()) => {
                        self.is_playing = true;
                        self.active_source = Some(source_label);
                        self.current_norm_gain = norm_gain;
                        if let Some(db) = measured_loudness_db {
                            self.loudness_map.insert(track_id, db);
                            storage::save_loudness_map(&self.loudness_map);
                            let updated_norm = normalization_gain(Some(db));
                            if (updated_norm - self.current_norm_gain).abs() > 0.01 {
                                self.current_norm_gain = updated_norm;
                                self.audio.set_volume(effective_audio_volume(
                                    self.volume,
                                    self.current_norm_gain,
                                ));
                            }
                        }
                        if duration_ms > 0 {
                            self.duration_ms = duration_ms;
                        }
                        self.active_stream = active_stream;
                        self.player_error = None;
                        logger::log("player", format!("StreamStarted OK (norm={:.2})", self.current_norm_gain));
                    }
                    Err(err) => {
                        self.is_playing = false;
                        logger::log("player", format!("StreamStarted ERROR: {err}"));
                        self.player_error = Some(err);
                    }
                }
                if self.show_debug_logs {
                    self.debug_logs = logger::snapshot();
                }
                Task::none()
            }
            Message::Tick => {
                if !self.is_seeking && !self.is_buffering {
                    self.position_ms = self.audio.position_ms();
                }
                if self.audio.take_finished() {
                    return self.update(Message::NextTrack);
                }
                Task::none()
            }
            Message::SeekPreview(val) => {
                self.is_seeking = true;
                self.seek_preview_ms = val.max(0.0) as u64;
                Task::none()
            }
            Message::SeekCommit => {
                self.is_seeking = false;
                let target_ms = self.seek_preview_ms;
                self.seek_to(target_ms)
            }
            Message::SeekFinished { epoch, result } => {
                if epoch != self.audio.current_epoch() {
                    return Task::none();
                }
                self.is_buffering = false;
                match result {
                    Ok(()) => {
                        self.is_playing = true;
                        self.position_ms = self.seek_preview_ms;
                        self.player_error = None;
                    }
                    Err(err) => {
                        self.is_playing = false;
                        self.player_error = Some(err);
                    }
                }
                Task::none()
            }
            Message::TogglePlayPause => {
                if self.current_index.is_none() {
                    return Task::none();
                }
                if self.is_playing {
                    self.audio.pause();
                    self.is_playing = false;
                } else {
                    self.audio.resume();
                    self.is_playing = true;
                }
                Task::none()
            }
            Message::NextTrack => {
                if self.repeat_mode == RepeatMode::One {
                    if let Some(idx) = self.current_index {
                        return self.play_index(idx);
                    }
                } else if let Some(idx) = self.current_index {
                    if idx + 1 < self.queue.len() {
                        return self.play_index(idx + 1);
                    } else if self.repeat_mode == RepeatMode::All && !self.queue.is_empty() {
                        return self.play_index(0);
                    }
                }
                self.is_playing = false;
                Task::none()
            }
            Message::PrevTrack => {
                if let Some(idx) = self.current_index {
                    let prev = idx.saturating_sub(1);
                    return self.play_index(prev);
                }
                Task::none()
            }
            Message::ToggleShuffle => {
                if self.queue.is_empty() {
                    return Task::none();
                }
                if !self.is_shuffled {
                    self.original_queue = self.queue.clone();
                    let cur_track = self.current_index.and_then(|i| self.queue.get(i).cloned());
                    let cur_id = cur_track.as_ref().map(|t| t.id.clone());
                    let mut rest: Vec<Track> = self
                        .queue
                        .iter()
                        .filter(|t| cur_id.as_ref() != Some(&t.id))
                        .cloned()
                        .collect();
                    let mut seed = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos() as u64)
                        .unwrap_or(0x9E37_79B9_7F4A_7C15)
                        | 1;
                    for i in (1..rest.len()).rev() {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        let j = (seed as usize) % (i + 1);
                        rest.swap(i, j);
                    }
                    let mut new_queue = Vec::with_capacity(self.queue.len());
                    if let Some(cur) = cur_track {
                        new_queue.push(cur);
                        self.current_index = Some(0);
                    }
                    new_queue.extend(rest);
                    self.queue = new_queue;
                    self.is_shuffled = true;
                } else {
                    let cur_id = self
                        .current_index
                        .and_then(|i| self.queue.get(i))
                        .map(|t| t.id.clone());
                    self.queue = self.original_queue.clone();
                    self.current_index =
                        cur_id.and_then(|cid| self.queue.iter().position(|t| t.id == cid));
                    self.is_shuffled = false;
                }
                Task::none()
            }
            Message::CycleRepeat => {
                self.repeat_mode = match self.repeat_mode {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                Task::none()
            }
            Message::JumpToQueueIndex(idx) => {
                if idx < self.queue.len() {
                    return self.play_index(idx);
                }
                Task::none()
            }
            Message::ClearQueue => {
                self.audio.stop();
                self.queue.clear();
                self.original_queue.clear();
                self.current_index = None;
                self.is_playing = false;
                self.is_buffering = false;
                self.active_stream = None;
                self.active_source = None;
                self.position_ms = 0;
                self.duration_ms = 0;
                self.is_shuffled = false;
                self.is_wave_active = false;
                Task::none()
            }
            Message::SetPreferredPlatform(p) => {
                self.preferred_platform = p;
                self.save_settings_state();
                Task::none()
            }
            Message::ClearAudioCache => {
                storage::clear_audio_cache();
                self.cache_stats = storage::audio_cache_stats();
                Task::none()
            }
            Message::KeyPressed(key, modifiers) => {
                if self.session.is_none() {
                    return Task::none();
                }
                if modifiers.control() {
                    match key {
                        Key::Named(Named::ArrowRight) => return self.update(Message::NextTrack),
                        Key::Named(Named::ArrowLeft) => return self.update(Message::PrevTrack),
                        _ => {}
                    }
                }
                if self.active_tab != Tab::Search {
                    match key {
                        Key::Named(Named::Space) => return self.update(Message::TogglePlayPause),
                        Key::Named(Named::ArrowRight) => {
                            let target = (self.position_ms + 5000).min(self.duration_ms);
                            return self.seek_to(target);
                        }
                        Key::Named(Named::ArrowLeft) => {
                            let target = self.position_ms.saturating_sub(5000);
                            return self.seek_to(target);
                        }
                        _ => {}
                    }
                }
                Task::none()
            }
            Message::VolumeChanged(v) => {
                self.volume = v.clamp(0.0, 1.0);
                self.audio
                    .set_volume(effective_audio_volume(self.volume, self.current_norm_gain));
                Task::none()
            }
            Message::VolumeCommit => {
                self.save_settings_state();
                Task::none()
            }
            Message::ToggleDebugLogs => {
                self.show_debug_logs = !self.show_debug_logs;
                if self.show_debug_logs {
                    self.debug_logs = logger::snapshot();
                }
                Task::none()
            }
            Message::RefreshLogs => {
                self.debug_logs = logger::snapshot();
                Task::none()
            }
            Message::ClearLogs => {
                logger::clear();
                self.debug_logs.clear();
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let ambient = self.active_ambient();
        let accent = ambient.accent_color;
        let is_login = self.session.is_none();
        let titlebar = ui::components::titlebar(
            is_login,
            Message::WindowDrag,
            Message::WindowMinimize,
            Message::WindowToggleMaximize,
            Message::WindowClose,
        );

        let body: Element<'_, Message> = if is_login {
            column![titlebar, views::login::view(self, accent)]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            let sidebar = views::sidebar::view(self, accent);
            let content = match self.active_tab {
                Tab::Home => views::home::view(self, accent),
                Tab::Search => views::search::view(self, accent),
                Tab::Library => views::library::view(self, accent),
                Tab::Queue => views::queue::view(self, accent),
                Tab::Settings => views::settings::view(self, accent),
            };
            let player_bar = views::player_bar::view(self, accent);
            let main_row = row![sidebar, content]
                .height(Length::Fill)
                .width(Length::Fill);

            column![titlebar, main_row, player_bar]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };

        ui::components::atmospheric_backdrop(&ambient, body)
    }
}

async fn resolve_with_priority(
    api: &LinerApi,
    track: &models::Track,
    preferred_platform: &str,
) -> Result<models::ResolvedRelayStream, String> {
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
