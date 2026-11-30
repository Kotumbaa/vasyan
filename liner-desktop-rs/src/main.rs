#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod audio;
mod logger;
mod models;
mod storage;

use api::LinerApi;
use audio::{
    effective_audio_volume, normalization_gain, play_from_source, prepare_and_play,
    ActiveStreamSource, AudioEngine,
};
use iced::widget::{
    button, column, container, horizontal_space, image, row, scrollable, slider, text, text_input,
    vertical_space,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Subscription, Task,
    Theme,
};
use models::{format_duration, AuthSession, DailyMixItem, Track, UserPlaylist};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

const MAX_COVER_CACHE: usize = 80;
const WAVE_VIBES: &[(&str, &str)] = &[
    ("all", "Для меня"),
    ("favorite", "Любимое"),
    ("discover", "Незнакомое"),
    ("energy", "Бодрое"),
    ("calm", "Спокойное"),
];

const BG_CANVAS: Color = Color::from_rgb(0.051, 0.059, 0.078); // #0D0F14
const BG_ELEVATED: Color = Color::from_rgb(0.078, 0.090, 0.122); // #14171F
const BG_PANEL: Color = Color::from_rgb(0.094, 0.110, 0.149); // #181C26
const FILL: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.07);
const FILL_HOVER: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.12);
const TEXT_PRIMARY: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.95);
const TEXT_SECONDARY: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.60);
const TEXT_TERTIARY: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.45);
const BTN_PRIMARY_BG: Color = Color::WHITE;
const BTN_PRIMARY_TEXT: Color = BG_CANVAS;
const DANGER: Color = Color::from_rgb(0.937, 0.267, 0.267);

fn main() -> iced::Result {
    iced::application("vasyan", VasyanApp::update, VasyanApp::view)
        .subscription(VasyanApp::subscription)
        .theme(|_| Theme::Dark)
        .window_size((1180.0, 760.0))
        .run_with(VasyanApp::new)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Home,
    Search,
    Library,
    Debug,
}

#[derive(Debug, Clone)]
enum Message {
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
    CoverLoaded(String, Option<image::Handle>),

    SearchQueryChanged(String),
    SubmitSearch,
    SearchFinished(Result<Vec<Track>, String>),

    StartMyWave,
    WaveLoaded(Result<Vec<Track>, String>),
    WaveRefilled(Result<Vec<Track>, String>),
    PlayQueue(Vec<Track>, usize),
    StreamStarted {
        epoch: u64,
        source_label: String,
        norm_gain: f32,
        duration_ms: u64,
        active_stream: Option<ActiveStreamSource>,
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
    VolumeChanged(f32),
    VolumeCommit,
    RefreshLogs,
    ClearLogs,
}

struct VasyanApp {
    api: LinerApi,
    audio: AudioEngine,
    session: Option<AuthSession>,

    // Login state
    email: String,
    password: String,
    login_loading: bool,
    login_error: Option<String>,

    // Navigation & data
    active_tab: Tab,
    mixes: Vec<DailyMixItem>,
    popular: Vec<Track>,
    liked_tracks: Vec<Track>,
    liked_ids: HashSet<String>,
    playlists: Vec<UserPlaylist>,
    selected_playlist: Option<(String, String)>,
    playlist_tracks: Vec<Track>,
    playlist_loading: bool,
    home_loading: bool,
    library_loading: bool,
    wave_vibe: String,
    cover_cache: HashMap<String, image::Handle>,
    cover_order: VecDeque<String>,
    cover_loading: HashSet<String>,

    // Search
    search_query: String,
    search_results: Vec<Track>,
    search_loading: bool,

    // Player
    queue: Vec<Track>,
    current_index: Option<usize>,
    is_playing: bool,
    is_buffering: bool,
    volume: f32,
    current_norm_gain: f32,
    active_source: Option<String>,
    active_stream: Option<ActiveStreamSource>,
    position_ms: u64,
    duration_ms: u64,
    is_seeking: bool,
    seek_preview_ms: u64,
    is_wave_active: bool,
    wave_refilling: bool,
    player_error: Option<String>,
    debug_logs: Vec<String>,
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
            cover_cache: HashMap::new(),
            cover_order: VecDeque::new(),
            cover_loading: HashSet::new(),
            search_query: String::new(),
            search_results: Vec::new(),
            search_loading: false,
            queue: Vec::new(),
            current_index: None,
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
                    let handle = api
                        .fetch_image_bytes(&url)
                        .await
                        .ok()
                        .map(image::Handle::from_bytes);
                    (url, handle)
                },
                |(u, h)| Message::CoverLoaded(u, h),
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
        if self.is_playing {
            iced::time::every(Duration::from_millis(250)).map(|_| Message::Tick)
        } else {
            Subscription::none()
        }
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

        let play_task = Task::perform(
            async move {
                let resolved = match api.resolve_stream(&track).await {
                    Ok(s) => s,
                    Err(e) => {
                        return (epoch, String::new(), 0.90_f32, track_dur, None, Err(e));
                    }
                };
                let source_label = if resolved.source == "soundcloud" {
                    "SC".to_string()
                } else {
                    "YT".to_string()
                };
                let norm_gain = normalization_gain(resolved.loudness_db);
                let effective_vol = effective_audio_volume(user_vol, norm_gain);
                match prepare_and_play(
                    api.http().clone(),
                    engine,
                    resolved,
                    epoch,
                    effective_vol,
                    track_dur,
                )
                .await
                {
                    Ok((src, resolved_dur)) => (
                        epoch,
                        source_label,
                        norm_gain,
                        resolved_dur.max(track_dur),
                        Some(src),
                        Ok(()),
                    ),
                    Err(e) => (epoch, source_label, norm_gain, track_dur, None, Err(e)),
                }
            },
            |(epoch, source_label, norm_gain, duration_ms, active_stream, result)| {
                Message::StreamStarted {
                    epoch,
                    source_label,
                    norm_gain,
                    duration_ms,
                    active_stream,
                    result,
                }
            },
        );

        let cover_task = self.enqueue_covers(track_cover.into_iter());

        Task::batch([play_task, self.maybe_refill_wave(index), cover_task])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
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
                self.current_index = None;
                self.is_playing = false;
                self.is_buffering = false;
                self.active_stream = None;
                self.position_ms = 0;
                self.duration_ms = 0;
                self.is_seeking = false;
                self.is_wave_active = false;
                self.wave_refilling = false;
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
                if tab == Tab::Debug {
                    self.debug_logs = logger::snapshot();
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
                storage::save_settings(&storage::AppSettings {
                    volume: self.volume,
                    wave_vibe: self.wave_vibe.clone(),
                });
                Task::none()
            }
            Message::CoverLoaded(url, handle_opt) => {
                self.cover_loading.remove(&url);
                if let Some(handle) = handle_opt {
                    if !self.cover_cache.contains_key(&url) {
                        self.cover_order.push_back(url.clone());
                    }
                    self.cover_cache.insert(url, handle);
                    while self.cover_order.len() > MAX_COVER_CACHE {
                        if let Some(oldest) = self.cover_order.pop_front() {
                            self.cover_cache.remove(&oldest);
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
                self.queue = tracks;
                self.play_index(idx.min(self.queue.len() - 1))
            }
            Message::StreamStarted {
                epoch,
                source_label,
                norm_gain,
                duration_ms,
                active_stream,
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
                        if duration_ms > 0 {
                            self.duration_ms = duration_ms;
                        }
                        self.active_stream = active_stream;
                        self.player_error = None;
                        logger::log("player", format!("StreamStarted OK (norm={norm_gain:.2})"));
                    }
                    Err(err) => {
                        self.is_playing = false;
                        logger::log("player", format!("StreamStarted ERROR: {err}"));
                        self.player_error = Some(err);
                    }
                }
                if self.active_tab == Tab::Debug {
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
                self.position_ms = target_ms;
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
                if let Some(idx) = self.current_index {
                    if idx + 1 < self.queue.len() {
                        return self.play_index(idx + 1);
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
            Message::VolumeChanged(v) => {
                self.volume = v.clamp(0.0, 1.0);
                self.audio
                    .set_volume(effective_audio_volume(self.volume, self.current_norm_gain));
                Task::none()
            }
            Message::VolumeCommit => {
                storage::save_settings(&storage::AppSettings {
                    volume: self.volume,
                    wave_vibe: self.wave_vibe.clone(),
                });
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
        if self.session.is_none() {
            return self.view_login();
        }

        let sidebar = self.view_sidebar();
        let content = match self.active_tab {
            Tab::Home => self.view_home(),
            Tab::Search => self.view_search(),
            Tab::Library => self.view_library(),
            Tab::Debug => self.view_debug(),
        };
        let player_bar = self.view_player_bar();

        let main_row = row![sidebar, content]
            .height(Length::Fill)
            .width(Length::Fill);

        container(column![main_row, player_bar].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(BG_CANVAS)),
                ..Default::default()
            })
            .into()
    }

    fn view_login(&self) -> Element<'_, Message> {
        let mut card = column![
            text("vasyan").size(28).color(TEXT_PRIMARY),
            text("Нативный клиент на Rust — войдите в аккаунт")
                .size(13)
                .color(TEXT_SECONDARY),
            text_input("Email", &self.email)
                .on_input(Message::EmailChanged)
                .on_submit(Message::SubmitLogin)
                .padding(12),
            text_input("Пароль", &self.password)
                .secure(true)
                .on_input(Message::PasswordChanged)
                .on_submit(Message::SubmitLogin)
                .padding(12),
        ]
        .spacing(12)
        .width(340);

        if let Some(ref err) = self.login_error {
            card = card.push(text(err).size(12).color(DANGER));
        }

        let btn_label = if self.login_loading {
            "Вход..."
        } else {
            "Войти"
        };
        card = card.push(
            button(
                container(text(btn_label).size(14).color(BTN_PRIMARY_TEXT))
                    .width(Length::Fill)
                    .center_x(Length::Fill),
            )
            .on_press(Message::SubmitLogin)
            .padding(12)
            .style(primary_pill_btn),
        );

        let panel = container(card)
            .padding(28)
            .style(|_| panel_style(BG_PANEL, 18.0));

        container(panel)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(BG_CANVAS)),
                ..Default::default()
            })
            .into()
    }

    fn view_sidebar(&self) -> Element<'_, Message> {
        let nav_btn = |label: &'static str, tab: Tab| {
            let active = self.active_tab == tab;
            button(text(label).size(14).color(if active {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            }))
            .width(Length::Fill)
            .padding(Padding::from([10, 14]))
            .on_press(Message::SelectTab(tab))
            .style(move |_, status| {
                let bg = if active {
                    FILL_HOVER
                } else if matches!(status, button::Status::Hovered) {
                    FILL
                } else {
                    Color::TRANSPARENT
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
                    border: Border {
                        radius: 10.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
        };

        let col = column![
            container(text("vasyan").size(22).color(TEXT_PRIMARY)).padding(Padding::from([6, 12])),
            nav_btn("Главная", Tab::Home),
            nav_btn("Поиск", Tab::Search),
            nav_btn("Медиатека", Tab::Library),
            nav_btn("Дебаг", Tab::Debug),
            button(
                container(text("Моя волна").size(14).color(BTN_PRIMARY_TEXT))
                    .width(Length::Fill)
                    .center_x(Length::Fill),
            )
            .on_press(Message::StartMyWave)
            .padding(Padding::from([10, 14]))
            .style(primary_pill_btn),
            vertical_space(),
            button(text("Выйти").size(13).color(TEXT_TERTIARY))
                .on_press(Message::Logout)
                .padding(Padding::from([8, 12]))
                .style(ghost_btn),
        ]
        .spacing(8)
        .width(210)
        .height(Length::Fill);

        container(col)
            .padding(14)
            .style(|_| container::Style {
                background: Some(Background::Color(BG_ELEVATED)),
                ..Default::default()
            })
            .into()
    }

    fn view_cover_box(&self, url: Option<&str>, size: f32) -> Element<'static, Message> {
        if let Some(handle) = url.and_then(|u| self.cover_cache.get(u)) {
            container(
                image(handle.clone())
                    .width(size)
                    .height(size)
                    .content_fit(ContentFit::Cover),
            )
            .width(size)
            .height(size)
            .style(|_| panel_style(FILL, 6.0))
            .into()
        } else {
            container(text("♪").size((size * 0.36).max(12.0)).color(TEXT_TERTIARY))
                .width(size)
                .height(size)
                .center_x(size)
                .center_y(size)
                .style(|_| panel_style(FILL, 6.0))
                .into()
        }
    }

    fn view_home(&self) -> Element<'_, Message> {
        let mut vibes_row = row![].spacing(8);
        for &(id, label) in WAVE_VIBES {
            let selected = self.wave_vibe == id;
            let vibe_id = id.to_string();
            vibes_row = vibes_row.push(
                button(text(label).size(12).color(if selected {
                    BTN_PRIMARY_TEXT
                } else {
                    TEXT_SECONDARY
                }))
                .on_press(Message::SelectWaveVibe(vibe_id))
                .padding(Padding::from([6, 12]))
                .style(move |_, status| {
                    let bg = if selected {
                        BTN_PRIMARY_BG
                    } else if matches!(status, button::Status::Hovered) {
                        FILL_HOVER
                    } else {
                        FILL
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: if selected {
                            BTN_PRIMARY_TEXT
                        } else {
                            TEXT_SECONDARY
                        },
                        border: Border {
                            radius: 999.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }),
            );
        }

        let wave_banner = container(
            column![
                row![
                    column![
                        text("Моя волна").size(22).color(TEXT_PRIMARY),
                        text("Бесконечный поток музыки по твоим лайкам и истории")
                            .size(13)
                            .color(TEXT_SECONDARY),
                    ]
                    .spacing(4),
                    horizontal_space(),
                    button(text("Запустить").size(14).color(BTN_PRIMARY_TEXT))
                        .on_press(Message::StartMyWave)
                        .padding(Padding::from([10, 20]))
                        .style(primary_pill_btn),
                ]
                .align_y(Alignment::Center),
                vibes_row,
            ]
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(20)
        .style(|_| panel_style(BG_PANEL, 16.0));

        let mut content = column![wave_banner].spacing(18).padding(24);

        if !self.mixes.is_empty() {
            content = content.push(text("Миксы дня").size(18).color(TEXT_PRIMARY));
            let mut mixes_row = row![].spacing(12);
            for mix in self.mixes.iter().take(4) {
                let tracks = mix.tracks.clone();
                let cover_url = mix
                    .tracks
                    .first()
                    .and_then(|t| t.cover.as_ref())
                    .and_then(|c| c.url.as_deref());
                let card = button(
                    row![
                        self.view_cover_box(cover_url, 40.0),
                        column![
                            text(&mix.title).size(14).color(TEXT_PRIMARY),
                            text(format!("{} треков", mix.tracks.len()))
                                .size(12)
                                .color(TEXT_TERTIARY),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::FillPortion(1))
                .padding(12)
                .on_press(Message::PlayQueue(tracks, 0))
                .style(card_btn);
                mixes_row = mixes_row.push(card);
            }
            content = content.push(mixes_row);
        }

        content = content.push(text("Популярное").size(18).color(TEXT_PRIMARY));
        if self.home_loading && self.popular.is_empty() {
            content = content.push(text("Загрузка...").size(14).color(TEXT_SECONDARY));
        } else {
            let mut list = column![].spacing(6);
            for (idx, track) in self.popular.iter().enumerate() {
                list = list.push(self.view_track_row(track, &self.popular, idx));
            }
            content = content.push(list);
        }

        scrollable(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_search(&self) -> Element<'_, Message> {
        let bar = row![
            text_input("Поиск треков и артистов...", &self.search_query)
                .on_input(Message::SearchQueryChanged)
                .on_submit(Message::SubmitSearch)
                .padding(12)
                .width(Length::Fill),
            button(text("Найти").size(14).color(BTN_PRIMARY_TEXT))
                .on_press(Message::SubmitSearch)
                .padding(Padding::from([12, 20]))
                .style(primary_pill_btn),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let mut list = column![].spacing(6);
        if self.search_loading {
            list = list.push(text("Поиск...").size(14).color(TEXT_SECONDARY));
        } else {
            for (idx, track) in self.search_results.iter().enumerate() {
                list = list.push(self.view_track_row(track, &self.search_results, idx));
            }
        }

        column![
            container(bar).padding(Padding {
                top: 24.0,
                right: 24.0,
                bottom: 12.0,
                left: 24.0,
            }),
            scrollable(container(list).padding(Padding {
                top: 0.0,
                right: 24.0,
                bottom: 24.0,
                left: 24.0,
            }))
            .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_library(&self) -> Element<'_, Message> {
        if let Some((_, ref pl_title)) = self.selected_playlist {
            let mut content = column![].spacing(14).padding(24);
            let header = row![
                button(text("← Назад").size(13).color(TEXT_PRIMARY))
                    .on_press(Message::ClosePlaylist)
                    .padding(Padding::from([8, 14]))
                    .style(card_btn),
                column![
                    text(pl_title).size(22).color(TEXT_PRIMARY),
                    text(format!("{} треков", self.playlist_tracks.len()))
                        .size(12)
                        .color(TEXT_SECONDARY),
                ]
                .spacing(2),
                horizontal_space(),
                button(text("Слушать всё").size(13).color(BTN_PRIMARY_TEXT))
                    .on_press(Message::PlayQueue(self.playlist_tracks.clone(), 0))
                    .padding(Padding::from([10, 18]))
                    .style(primary_pill_btn),
            ]
            .spacing(14)
            .align_y(Alignment::Center);
            content = content.push(header);

            if self.playlist_loading {
                content = content.push(text("Загрузка треков...").size(14).color(TEXT_SECONDARY));
            } else if self.playlist_tracks.is_empty() {
                content = content.push(text("В плейлисте пока нет треков").size(14).color(TEXT_SECONDARY));
            } else {
                let mut list = column![].spacing(6);
                for (idx, track) in self.playlist_tracks.iter().enumerate() {
                    list = list.push(self.view_track_row(track, &self.playlist_tracks, idx));
                }
                content = content.push(list);
            }

            return scrollable(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let mut content = column![text("Медиатека").size(22).color(TEXT_PRIMARY)]
            .spacing(14)
            .padding(24);

        if !self.playlists.is_empty() {
            content = content.push(
                text(format!("Плейлисты ({})", self.playlists.len()))
                    .size(15)
                    .color(TEXT_SECONDARY),
            );
            for chunk in self.playlists.chunks(3) {
                let mut pl_row = row![].spacing(10);
                for pl in chunk {
                    let cover_url = pl.cover_urls.first().map(|s| s.as_str());
                    let card = button(
                        row![
                            self.view_cover_box(cover_url, 40.0),
                            column![
                                text(&pl.title).size(14).color(TEXT_PRIMARY),
                                text(format!("{} треков", pl.track_count))
                                    .size(12)
                                    .color(TEXT_TERTIARY),
                            ]
                            .spacing(4)
                            .width(Length::Fill),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::FillPortion(1))
                    .padding(12)
                    .on_press(Message::OpenPlaylist(pl.id.clone(), pl.title.clone()))
                    .style(card_btn);
                    pl_row = pl_row.push(card);
                }
                for _ in chunk.len()..3 {
                    pl_row = pl_row.push(container(horizontal_space()).width(Length::FillPortion(1)));
                }
                content = content.push(pl_row);
            }
        }

        content = content.push(
            text(format!("Мне нравится ({})", self.liked_tracks.len()))
                .size(18)
                .color(TEXT_PRIMARY),
        );

        if self.library_loading && self.liked_tracks.is_empty() {
            content = content.push(text("Загрузка...").size(14).color(TEXT_SECONDARY));
        } else {
            let mut list = column![].spacing(6);
            for (idx, track) in self.liked_tracks.iter().enumerate() {
                list = list.push(self.view_track_row(track, &self.liked_tracks, idx));
            }
            content = content.push(list);
        }

        scrollable(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_debug(&self) -> Element<'_, Message> {
        let header = row![
            text("Дебаг-лог").size(22).color(TEXT_PRIMARY),
            horizontal_space(),
            button(text("Обновить").size(13).color(TEXT_PRIMARY))
                .on_press(Message::RefreshLogs)
                .padding(Padding::from([8, 14]))
                .style(card_btn),
            button(text("Очистить").size(13).color(TEXT_SECONDARY))
                .on_press(Message::ClearLogs)
                .padding(Padding::from([8, 14]))
                .style(ghost_btn),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let mut lines = column![].spacing(4);
        if self.debug_logs.is_empty() {
            lines = lines.push(
                text("Лог пуст. Запусти трек и нажми «Обновить».")
                    .size(13)
                    .color(TEXT_SECONDARY),
            );
        } else {
            for line in self.debug_logs.iter().rev() {
                lines = lines.push(text(line).size(12).color(TEXT_PRIMARY));
            }
        }

        column![
            container(header).padding(Padding {
                top: 24.0,
                right: 24.0,
                bottom: 12.0,
                left: 24.0,
            }),
            scrollable(
                container(lines)
                    .width(Length::Fill)
                    .padding(16)
                    .style(|_| panel_style(BG_PANEL, 12.0)),
            )
            .height(Length::Fill)
            .width(Length::Fill),
        ]
        .padding(Padding {
            top: 0.0,
            right: 24.0,
            bottom: 24.0,
            left: 24.0,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_track_row<'a>(
        &self,
        track: &'a Track,
        source_list: &[Track],
        index: usize,
    ) -> Element<'a, Message> {
        let is_active = self
            .current_index
            .and_then(|i| self.queue.get(i))
            .map(|t| t.id == track.id)
            .unwrap_or(false);
        let is_liked = self.liked_ids.contains(&track.id);
        let cover_url = track.cover.as_ref().and_then(|c| c.url.as_deref());

        let main_area = button(
            row![
                self.view_cover_box(cover_url, 40.0),
                column![
                    text(&track.title).size(14).color(TEXT_PRIMARY),
                    text(track.artist_names()).size(12).color(TEXT_SECONDARY),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .align_y(Alignment::Center)
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(Padding::from([8, 10]))
        .on_press(Message::PlayQueue(source_list.to_vec(), index))
        .style(ghost_btn);

        let like_btn = button(
            text(if is_liked { "♥" } else { "♡" })
                .size(15)
                .color(if is_liked { TEXT_PRIMARY } else { TEXT_TERTIARY }),
        )
        .on_press(Message::ToggleLike(track.clone()))
        .padding(Padding::from([6, 10]))
        .style(ghost_btn);

        let row_content = row![
            main_area,
            like_btn,
            text(format_duration(track.duration_ms))
                .size(12)
                .color(TEXT_TERTIARY)
                .width(44),
        ]
        .align_y(Alignment::Center)
        .spacing(6);

        let bg = if is_active {
            FILL_HOVER
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.03)
        };
        container(row_content)
            .width(Length::Fill)
            .padding(Padding {
                top: 2.0,
                right: 14.0,
                bottom: 2.0,
                left: 6.0,
            })
            .style(move |_| panel_style(bg, 10.0))
            .into()
    }

    fn view_player_bar(&self) -> Element<'_, Message> {
        let current = self.current_index.and_then(|i| self.queue.get(i));
        let title = current
            .map(|t| t.title.as_str())
            .unwrap_or("Ничего не играет");
        let subtitle = match (current, &self.active_source) {
            (Some(t), Some(src)) => format!("{} · {}", t.artist_names(), src),
            (Some(t), None) => t.artist_names(),
            _ => "Выберите трек".to_string(),
        };

        let play_label = if self.is_buffering {
            "..."
        } else if self.is_playing {
            "Пауза"
        } else {
            "Играть"
        };

        let controls = row![
            button(text("<<").size(13).color(TEXT_PRIMARY))
                .on_press(Message::PrevTrack)
                .padding(Padding::from([8, 12]))
                .style(ghost_btn),
            button(text(play_label).size(13).color(BTN_PRIMARY_TEXT))
                .on_press(Message::TogglePlayPause)
                .padding(Padding::from([8, 18]))
                .style(primary_pill_btn),
            button(text(">>").size(13).color(TEXT_PRIMARY))
                .on_press(Message::NextTrack)
                .padding(Padding::from([8, 12]))
                .style(ghost_btn),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let vol_control = row![
            text(format!("{}%", (self.volume * 100.0).round() as i32))
                .size(12)
                .color(TEXT_SECONDARY)
                .width(36),
            slider(0.0..=1.0, self.volume, Message::VolumeChanged)
                .on_release(Message::VolumeCommit)
                .step(0.01_f32)
                .width(120),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let mut bar_col = column![];
        if let Some(ref err) = self.player_error {
            bar_col = bar_col.push(text(err).size(11).color(DANGER));
        }

        let display_pos = if self.is_seeking {
            self.seek_preview_ms
        } else {
            self.position_ms
        };
        let max_dur = (self.duration_ms.max(1)) as f32;
        let clamped_pos = (display_pos as f32).min(max_dur);

        let progress_row = row![
            text(format_duration(display_pos))
                .size(11)
                .color(TEXT_TERTIARY)
                .width(38),
            slider(0.0..=max_dur, clamped_pos, Message::SeekPreview)
                .on_release(Message::SeekCommit)
                .step(1000.0_f32)
                .width(Length::Fill),
            text(format_duration(self.duration_ms))
                .size(11)
                .color(TEXT_TERTIARY)
                .width(38),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let center_col = column![controls, progress_row]
            .spacing(6)
            .align_x(Alignment::Center)
            .width(Length::FillPortion(3));

        let current_cover = current
            .and_then(|t| t.cover.as_ref())
            .and_then(|c| c.url.as_deref());

        let mut track_info = row![
            self.view_cover_box(current_cover, 48.0),
            column![
                text(title).size(14).color(TEXT_PRIMARY),
                text(subtitle).size(12).color(TEXT_SECONDARY),
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .align_y(Alignment::Center)
        .spacing(12)
        .width(Length::FillPortion(2));

        if let Some(track) = current {
            let is_liked = self.liked_ids.contains(&track.id);
            track_info = track_info.push(
                button(
                    text(if is_liked { "♥" } else { "♡" })
                        .size(16)
                        .color(if is_liked { TEXT_PRIMARY } else { TEXT_TERTIARY }),
                )
                .on_press(Message::ToggleLike(track.clone()))
                .padding(Padding::from([6, 10]))
                .style(ghost_btn),
            );
        }

        bar_col = bar_col.push(
            row![
                track_info,
                center_col,
                container(vol_control)
                    .width(Length::FillPortion(1))
                    .align_right(Length::Fill),
            ]
            .align_y(Alignment::Center)
            .spacing(12),
        );

        container(bar_col)
            .width(Length::Fill)
            .padding(Padding::from([14, 20]))
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgb(0.063, 0.071, 0.094))),
                ..Default::default()
            })
            .into()
    }
}

fn panel_style(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn primary_pill_btn(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.88),
        _ => BTN_PRIMARY_BG,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: BTN_PRIMARY_TEXT,
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn card_btn(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => FILL_HOVER,
        _ => FILL,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            radius: 12.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn ghost_btn(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => FILL,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            radius: 8.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}
