use crate::icons;
use crate::input::SimpleInput;
use crate::motion::{self, HoverMap, Spring1D};
use crate::playback;
use crate::runtime;
use crate::smooth_scroll::SmoothScroll;
use crate::theme::{self, DEFAULT_ACCENT, DEFAULT_BACKDROP, FONT_FAMILY};
use crate::views::components::{self, TrackClickAction};
use crate::views::{
    album, artist, home, library, login, now_playing, player_bar, queue_drawer, search, settings,
    sidebar,
};
use crate::win32_window;
use gpui::{
    Animation, AnimationExt as _, AnyElement, Bounds, Context, Entity, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, RenderImage,
    Window, WindowControlArea, div, img, linear_color_stop, linear_gradient, prelude::*, px,
};
use std::cell::Cell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use vasyan_core::api::LinerApi;
use vasyan_core::audio::{effective_audio_volume, play_from_source, ActiveStreamSource, AudioEngine};
use vasyan_core::cover::{build_rounded_rgba, process_cover_bytes, COVER_SIZE, SAMPLE_SIZE};
use vasyan_core::lan_connect::{
    extract_user_id_from_session, now_millis, LanCommandAction, LanCommandPayload,
    LanConnectEvent, LanConnectHandle, LanPeerInfo, LanPlaybackStatePayload, LanRemoteCommand,
    LanRemoteState, LanTrackPayload, LOCAL_CLAIM_GRACE_MS,
};
use vasyan_core::logger;
use vasyan_core::models::{
    AlbumDetails, AlbumSearchHit, ArtistDetails, ArtistSearchHit, DailyMixItem, LyricLine, Track,
    UserPlaylist,
};
use vasyan_core::storage::{self, AppSettings};

const LOGO_PNG: &[u8] = include_bytes!("../../../assets/logo.png");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Search,
    Library,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LibraryTab {
    Liked,
    Playlists,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DetailKind {
    Artist,
    Album,
}

#[derive(Clone)]
pub struct DetailPageEntry {
    pub kind: DetailKind,
    pub id: String,
    pub title_hint: String,
    pub cover_hint: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
    pub artist: Option<ArtistDetails>,
    pub album: Option<AlbumDetails>,
    pub show_all_tracks: bool,
    pub bio_expanded: bool,
}

pub struct VasyanApp {
    pub api: LinerApi,
    pub audio: AudioEngine,
    pub focus_handle: FocusHandle,
    pub logged_in: bool,
    pub login_loading: bool,
    pub login_error: Option<String>,
    pub email_input: Entity<SimpleInput>,
    pub password_input: Entity<SimpleInput>,
    pub search_input: Entity<SimpleInput>,

    pub page: Page,
    pub library_tab: LibraryTab,
    pub now_playing_open: bool,
    pub queue_open: bool,

    pub wave_vibe: String,
    pub wave_loading: bool,
    pub is_wave_active: bool,
    pub wave_refilling: bool,

    pub home_loading: bool,
    pub home_error: Option<String>,
    pub popular: Vec<Track>,
    pub mixes: Vec<DailyMixItem>,

    pub search_loading: bool,
    pub search_error: Option<String>,
    pub search_results: Vec<Track>,
    pub search_artists: Vec<ArtistSearchHit>,
    pub search_albums: Vec<AlbumSearchHit>,

    pub detail_stack: Vec<DetailPageEntry>,
    pub detail_scroll: SmoothScroll,
    pub detail_return_to_now_playing: bool,
    pub artist_cache: HashMap<String, ArtistDetails>,
    pub album_cache: HashMap<String, AlbumDetails>,
    pub resolved_artist_ids: HashMap<String, String>,

    pub library_loading: bool,
    pub liked_tracks: Vec<Track>,
    pub liked_ids: HashSet<String>,
    pub playlists: Vec<UserPlaylist>,
    pub selected_playlist: Option<UserPlaylist>,
    pub playlist_tracks: Vec<Track>,
    pub playlist_loading: bool,

    pub queue: Vec<Track>,
    pub original_queue: Vec<Track>,
    pub current_index: Option<usize>,
    pub is_playing: bool,
    pub is_buffering: bool,
    pub is_shuffled: bool,
    pub repeat_mode: RepeatMode,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub current_norm_gain: f32,
    pub preferred_platform: String,
    pub cache_max_mb: u64,
    pub active_stream: Option<ActiveStreamSource>,
    pub stream_source_label: String,
    pub loudness_map: HashMap<String, f32>,

    pub lyrics_track_id: Option<String>,
    pub lyrics_lines: Vec<LyricLine>,
    pub lyrics_loading: bool,
    pub lyrics_error: Option<String>,
    pub lyrics_scroll: SmoothScroll,
    pub last_scrolled_lyric: Option<usize>,
    pub prev_active_lyric: Option<usize>,

    pub home_scroll: SmoothScroll,
    pub search_scroll: SmoothScroll,
    pub library_scroll: SmoothScroll,
    pub queue_scroll: SmoothScroll,
    pub settings_scroll: SmoothScroll,

    pub reduced_motion: bool,
    pub ticker_wake: Arc<tokio::sync::Notify>,
    pub queue_spring: Spring1D,
    pub now_playing_spring: Spring1D,
    pub hover: HoverMap,
    last_frame_at: Instant,
    was_animating: bool,
    pub page_anim_gen: u64,
    pub track_anim_gen: u64,
    pub lyric_anim_gen: u64,
    pub play_state_gen: u64,
    pub like_anim_gen: u64,
    pub last_liked_track_id: Option<String>,

    pub dragging_seek: bool,
    pub seek_preview_ms: Option<u64>,
    pub dragging_vol: bool,

    pub logo_image: Option<Arc<RenderImage>>,
    pub cover_cache: HashMap<String, Arc<RenderImage>>,
    pub cover_blurred: HashMap<String, Arc<RenderImage>>,
    pub cover_loaded_at: HashMap<String, Instant>,
    pub cover_loading: HashSet<String>,
    pub cover_failed: HashMap<String, u8>,
    pub cover_ambient: HashMap<String, ([f32; 3], [f32; 3])>,
    pub accent_rgb: [f32; 3],
    pub target_accent_rgb: [f32; 3],
    pub backdrop_rgb: [f32; 3],
    pub target_backdrop_rgb: [f32; 3],

    pub seek_bar_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub vol_bar_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,

    pub lan: LanConnectHandle,
    pub lan_peers: Vec<LanPeerInfo>,
    pub lan_remote_states: HashMap<String, LanRemoteState>,
    pub lan_is_local_slave: bool,
    pub lan_last_local_claim_at: Option<Instant>,
    lan_pending_seek: Option<(u64, u64)>,
    lan_last_sent_sig: Option<(Option<String>, bool, bool, u64, u32)>,
    lan_last_sent_pos_ms: u64,
    lan_last_sent_at: Instant,
}

impl VasyanApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _ = runtime::tokio_runtime();
        let settings = storage::load_settings();
        let session = storage::load_session();
        let logged_in = session.is_some();
        let initial_user_id = session.as_ref().and_then(extract_user_id_from_session);
        let (lan, lan_rx) =
            LanConnectHandle::start(runtime::tokio_runtime().handle(), initial_user_id);
        let api = LinerApi::new(session);
        let audio = AudioEngine::new();
        let loudness_map = storage::load_loudness_map();

        let logo_image = build_rounded_rgba(LOGO_PNG, 96, 0.24)
            .and_then(|rgba| theme::rgba_to_render_image(rgba, 96, 96));

        let weak_for_login = cx.entity().downgrade();
        let email_input = cx.new(|cx| SimpleInput::new(cx, "Email", false));
        let password_input = cx.new(|cx| {
            SimpleInput::new(cx, "Пароль", true).on_submit(move |pw, _, cx| {
                let password = pw.to_string();
                let _ = weak_for_login
                    .update(cx, |app, cx| app.submit_login_with_password(password, cx));
            })
        });

        let weak_for_search = cx.entity().downgrade();
        let search_input = cx.new(|cx| {
            SimpleInput::new(cx, "Поиск треков, альбомов и артистов...", false)
                .with_transparent_bg()
                .on_submit(move |q, _, cx| {
                    let query = q.to_string();
                    let _ = weak_for_search
                        .update(cx, |app, cx| app.submit_search_query(query, cx));
                })
        });

        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);

        let mut app = Self {
            api,
            audio,
            focus_handle,
            logged_in,
            login_loading: false,
            login_error: None,
            email_input,
            password_input,
            search_input,
            page: Page::Home,
            library_tab: LibraryTab::Liked,
            now_playing_open: false,
            queue_open: false,
            wave_vibe: settings.wave_vibe,
            wave_loading: false,
            is_wave_active: false,
            wave_refilling: false,
            home_loading: false,
            home_error: None,
            popular: Vec::new(),
            mixes: Vec::new(),
            search_loading: false,
            search_error: None,
            search_results: Vec::new(),
            search_artists: Vec::new(),
            search_albums: Vec::new(),
            detail_stack: Vec::new(),
            detail_scroll: SmoothScroll::new(),
            detail_return_to_now_playing: false,
            artist_cache: HashMap::new(),
            album_cache: HashMap::new(),
            resolved_artist_ids: HashMap::new(),
            library_loading: false,
            liked_tracks: Vec::new(),
            liked_ids: HashSet::new(),
            playlists: Vec::new(),
            selected_playlist: None,
            playlist_tracks: Vec::new(),
            playlist_loading: false,
            queue: Vec::new(),
            original_queue: Vec::new(),
            current_index: None,
            is_playing: false,
            is_buffering: false,
            is_shuffled: false,
            repeat_mode: RepeatMode::Off,
            position_ms: 0,
            duration_ms: 0,
            volume: settings.volume.clamp(0.0, 1.0),
            current_norm_gain: 0.90,
            preferred_platform: settings.preferred_platform,
            cache_max_mb: settings.cache_max_mb,
            active_stream: None,
            stream_source_label: String::new(),
            loudness_map,
            lyrics_track_id: None,
            lyrics_lines: Vec::new(),
            lyrics_loading: false,
            lyrics_error: None,
            lyrics_scroll: SmoothScroll::new(),
            last_scrolled_lyric: None,
            prev_active_lyric: None,
            home_scroll: SmoothScroll::new(),
            search_scroll: SmoothScroll::new(),
            library_scroll: SmoothScroll::new(),
            queue_scroll: SmoothScroll::new(),
            settings_scroll: SmoothScroll::new(),
            reduced_motion: motion::system_reduced_motion(),
            ticker_wake: Arc::new(tokio::sync::Notify::new()),
            queue_spring: Spring1D::critically_damped(0.0, 0.26),
            now_playing_spring: Spring1D::critically_damped(0.0, 0.28),
            hover: HoverMap::new(),
            last_frame_at: Instant::now(),
            was_animating: false,
            page_anim_gen: 0,
            track_anim_gen: 0,
            lyric_anim_gen: 0,
            play_state_gen: 0,
            like_anim_gen: 0,
            last_liked_track_id: None,
            dragging_seek: false,
            seek_preview_ms: None,
            dragging_vol: false,
            logo_image,
            cover_cache: HashMap::new(),
            cover_blurred: HashMap::new(),
            cover_loaded_at: HashMap::new(),
            cover_loading: HashSet::new(),
            cover_failed: HashMap::new(),
            cover_ambient: HashMap::new(),
            accent_rgb: DEFAULT_ACCENT,
            target_accent_rgb: DEFAULT_ACCENT,
            backdrop_rgb: DEFAULT_BACKDROP,
            target_backdrop_rgb: DEFAULT_BACKDROP,
            seek_bar_bounds: Rc::new(Cell::new(None)),
            vol_bar_bounds: Rc::new(Cell::new(None)),
            lan,
            lan_peers: Vec::new(),
            lan_remote_states: HashMap::new(),
            lan_is_local_slave: false,
            lan_last_local_claim_at: None,
            lan_pending_seek: None,
            lan_last_sent_sig: None,
            lan_last_sent_pos_ms: 0,
            lan_last_sent_at: Instant::now(),
        };

        app.start_ticker(cx);
        app.start_lan_listener(lan_rx, cx);
        if app.logged_in {
            app.load_initial_data(cx);
        }
        app
    }

    pub fn wake_ticker(&self) {
        self.ticker_wake.notify_one();
    }

    fn set_playback_state(&mut self, playing: bool, buffering: bool) {
        if self.is_playing != playing || self.is_buffering != buffering {
            self.is_playing = playing;
            self.is_buffering = buffering;
            self.play_state_gen = self.play_state_gen.wrapping_add(1);
            self.wake_ticker();
        }
    }

    pub fn set_hover(
        &mut self,
        key: u64,
        hovered: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.hover.set(key, hovered, self.reduced_motion) {
            cx.notify();
        }
    }

    pub fn hover_val(&self, key: u64) -> f32 {
        self.hover.get(key)
    }

    fn has_active_animations(&self) -> bool {
        let d_acc = (self.accent_rgb[0] - self.target_accent_rgb[0]).abs()
            + (self.accent_rgb[1] - self.target_accent_rgb[1]).abs()
            + (self.accent_rgb[2] - self.target_accent_rgb[2]).abs();
        d_acc > 0.002
            || self.queue_spring.is_active()
            || self.now_playing_spring.is_active()
            || self.hover.is_active()
            || self.home_scroll.is_animating()
            || self.search_scroll.is_animating()
            || self.library_scroll.is_animating()
            || self.queue_scroll.is_animating()
            || self.lyrics_scroll.is_animating()
            || self.settings_scroll.is_animating()
    }

    /// Runs strictly at the monitor's native VSync refresh rate (60Hz / 144Hz / 180Hz / 240Hz)
    /// via `window.on_next_frame()`, consuming 0 frames when idle.
    fn step_frame_animations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_active_animations() {
            self.was_animating = false;
            return;
        }
        let now = Instant::now();
        let dt = if self.was_animating {
            now.duration_since(self.last_frame_at)
                .as_secs_f32()
                .clamp(0.001, 0.033)
        } else {
            // Fresh animation kick-off: small initial step so 180Hz starts smoothly
            1.0 / 180.0
        };
        self.last_frame_at = now;

        // Ambient accent & backdrop interpolation
        let d_acc = (self.accent_rgb[0] - self.target_accent_rgb[0]).abs()
            + (self.accent_rgb[1] - self.target_accent_rgb[1]).abs()
            + (self.accent_rgb[2] - self.target_accent_rgb[2]).abs();
        if d_acc > 0.002 {
            let t = (1.0 - (-dt * 7.5).exp()).clamp(0.01, 0.35);
            self.accent_rgb = theme::blend_rgb(self.accent_rgb, self.target_accent_rgb, t);
            self.backdrop_rgb = theme::blend_rgb(self.backdrop_rgb, self.target_backdrop_rgb, t);
            let rem = (self.accent_rgb[0] - self.target_accent_rgb[0]).abs()
                + (self.accent_rgb[1] - self.target_accent_rgb[1]).abs()
                + (self.accent_rgb[2] - self.target_accent_rgb[2]).abs();
            if rem <= 0.002 {
                self.accent_rgb = self.target_accent_rgb;
                self.backdrop_rgb = self.target_backdrop_rgb;
            }
        }

        // Critically damped overlay springs
        if self.queue_spring.is_active() {
            self.queue_spring.step(dt, self.reduced_motion);
        }
        if self.now_playing_spring.is_active() {
            self.now_playing_spring.step(dt, self.reduced_motion);
        }

        // Smooth hover highlights across all interactive elements
        self.hover.step(dt, self.reduced_motion);

        // Native-refresh inertia scrolling
        self.home_scroll.tick(dt);
        self.search_scroll.tick(dt);
        self.library_scroll.tick(dt);
        self.queue_scroll.tick(dt);
        self.lyrics_scroll.tick(dt);
        self.settings_scroll.tick(dt);

        if self.has_active_animations() {
            self.was_animating = true;
            let entity = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = entity.update(cx, |_, cx| cx.notify());
            });
        } else {
            self.was_animating = false;
        }
    }

    fn start_ticker(&self, cx: &mut Context<Self>) {
        let wake = self.ticker_wake.clone();
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(playing) =
                    this.read_with(cx, |app, _| app.is_playing && !app.is_buffering)
                else {
                    break;
                };

                if playing {
                    let notify = wake.clone();
                    runtime::run_tokio(async move {
                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_millis(120)) => {}
                            _ = notify.notified() => {}
                        }
                    })
                    .await;
                } else {
                    let notify = wake.clone();
                    runtime::run_tokio(async move {
                        notify.notified().await;
                    })
                    .await;
                }

                let keep_going = this.update(cx, |app, cx| {
                    let mut changed = false;

                    if app.is_playing && !app.is_buffering {
                        let pos = app.audio.position_ms();
                        if pos != app.position_ms {
                            app.position_ms = pos;
                            changed = true;
                        }
                        if app.now_playing_open {
                            if let Some(ix) = now_playing::active_lyric_index(app) {
                                if app.last_scrolled_lyric != Some(ix) {
                                    app.prev_active_lyric = app.last_scrolled_lyric;
                                    app.last_scrolled_lyric = Some(ix);
                                    app.lyric_anim_gen = app.lyric_anim_gen.wrapping_add(1);
                                    if !app
                                        .lyrics_scroll
                                        .user_scrolled_recently(Duration::from_millis(3500))
                                    {
                                        app.lyrics_scroll
                                            .scroll_to_center_item(ix, app.reduced_motion);
                                    }
                                    changed = true;
                                }
                            }
                        }
                        if app.audio.take_finished() {
                            app.on_track_finished(cx);
                            changed = true;
                        }
                        app.push_lan_state(false);
                    }

                    if changed {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.current_index.and_then(|i| self.queue.get(i))
    }

    pub fn cover_for_track(&self, track: &Track) -> Option<Arc<RenderImage>> {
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

    fn sync_ambient(&mut self) {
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

    fn save_settings(&self) {
        storage::save_settings(&AppSettings {
            volume: self.volume,
            wave_vibe: self.wave_vibe.clone(),
            preferred_platform: self.preferred_platform.clone(),
            cache_max_mb: self.cache_max_mb,
        });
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

    fn push_candidate_url(
        &self,
        raw_url: Option<&str>,
        seen: &mut HashSet<String>,
        urls: &mut Vec<String>,
        allow_overflow: bool,
        cap: usize,
    ) -> bool {
        if !allow_overflow && urls.len() >= cap {
            return false;
        }
        if let Some(url) = raw_url {
            if !url.is_empty()
                && !self.cover_cache.contains_key(url)
                && !self.cover_loading.contains(url)
                && self.cover_failed.get(url).copied().unwrap_or(0) < 2
                && seen.insert(url.to_string())
            {
                urls.push(url.to_string());
            }
        }
        urls.len() < cap
    }

    fn enqueue_missing_covers(&mut self, cx: &mut Context<Self>) {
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

        // 4. Active page items first.
        if urls.len() < cap {
            match self.page {
                Page::Home => {
                    for t in self
                        .popular
                        .iter()
                        .chain(self.mixes.iter().flat_map(|m| m.tracks.iter()))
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
                    for t in &self.search_results {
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
                    let tracks = if self.selected_playlist.is_some() {
                        &self.playlist_tracks
                    } else {
                        &self.liked_tracks
                    };
                    for t in tracks {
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

        // 5. All remaining track lists until every missing cover is loaded.
        if urls.len() < cap {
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
                    let data = match api.fetch_image_bytes(&url).await {
                        Ok(bytes) => tokio::task::spawn_blocking(move || process_cover_bytes(&bytes))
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
                    if let Some(p) = processed {
                        app.cover_failed.remove(&u);
                        if let Some(img) =
                            theme::rgba_to_render_image(p.rounded_rgba, COVER_SIZE, COVER_SIZE)
                        {
                            app.cover_cache.insert(u.clone(), img);
                            app.cover_loaded_at.insert(u.clone(), Instant::now());
                        }
                        if let Some(blurred) =
                            theme::rgba_to_render_image(p.blurred_rgba, SAMPLE_SIZE, SAMPLE_SIZE)
                        {
                            app.cover_blurred.insert(u.clone(), blurred);
                        }
                        app.cover_ambient
                            .insert(u, (p.accent_rgb, p.backdrop_rgb));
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

    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page || !self.detail_stack.is_empty() {
            self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        }
        self.page = page;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        if self.now_playing_open {
            self.now_playing_open = false;
            self.now_playing_spring.set_target(0.0, self.reduced_motion);
            self.wake_ticker();
        }
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

    pub fn set_library_tab(&mut self, tab: LibraryTab, cx: &mut Context<Self>) {
        self.library_tab = tab;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.library_scroll.reset();
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

    pub fn open_liked_from_sidebar(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Library;
        self.library_tab = LibraryTab::Liked;
        self.selected_playlist = None;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.now_playing_open = false;
        self.now_playing_spring.set_target(0.0, self.reduced_motion);
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        self.library_scroll.reset();
        self.wake_ticker();
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

    pub fn open_playlist_from_sidebar(&mut self, playlist: UserPlaylist, cx: &mut Context<Self>) {
        self.page = Page::Library;
        self.library_tab = LibraryTab::Playlists;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.now_playing_open = false;
        self.now_playing_spring.set_target(0.0, self.reduced_motion);
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        self.library_scroll.reset();
        self.open_playlist(playlist, cx);
    }

    pub fn toggle_now_playing(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        self.now_playing_open = !self.now_playing_open;
        self.now_playing_spring.set_target(
            if self.now_playing_open { 1.0 } else { 0.0 },
            self.reduced_motion,
        );
        if self.now_playing_open {
            self.load_lyrics_for_current(cx);
        }
        self.wake_ticker();
        cx.notify();
    }

    pub fn close_now_playing(&mut self, cx: &mut Context<Self>) {
        if !self.now_playing_open {
            return;
        }
        self.now_playing_open = false;
        self.now_playing_spring.set_target(0.0, self.reduced_motion);
        self.wake_ticker();
        cx.notify();
    }

    pub fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_open = !self.queue_open;
        self.queue_spring.set_target(
            if self.queue_open { 1.0 } else { 0.0 },
            self.reduced_motion,
        );
        self.wake_ticker();
        cx.notify();
    }

    pub fn set_reduced_motion(&mut self, reduced: bool, cx: &mut Context<Self>) {
        self.reduced_motion = reduced;
        if reduced {
            self.queue_spring
                .set_target(if self.queue_open { 1.0 } else { 0.0 }, true);
            self.now_playing_spring
                .set_target(if self.now_playing_open { 1.0 } else { 0.0 }, true);
            self.accent_rgb = self.target_accent_rgb;
            self.backdrop_rgb = self.target_backdrop_rgb;
        }
        self.wake_ticker();
        cx.notify();
    }

    pub fn set_wave_vibe(&mut self, vibe: String, cx: &mut Context<Self>) {
        self.wave_vibe = vibe;
        self.save_settings();
        if self.is_wave_active {
            self.start_wave(cx);
        } else {
            cx.notify();
        }
    }

    pub fn set_preferred_platform(&mut self, platform: String, cx: &mut Context<Self>) {
        self.preferred_platform = platform;
        self.save_settings();
        cx.notify();
    }

    pub fn start_wave(&mut self, cx: &mut Context<Self>) {
        if self.wave_loading {
            return;
        }
        self.wave_loading = true;
        cx.notify();
        let api = self.api.clone();
        let vibe = self.wave_vibe.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.get_my_wave(&vibe, vec![]).await }).await;
            let _ = this.update(cx, |app, cx| {
                app.wave_loading = false;
                if let Ok(tracks) = res {
                    if !tracks.is_empty() {
                        app.is_wave_active = true;
                        app.is_shuffled = false;
                        app.original_queue = tracks.clone();
                        app.queue = tracks;
                        app.enqueue_missing_covers(cx);
                        app.play_index(0, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn maybe_refill_wave(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.is_wave_active
            || self.wave_refilling
            || self.queue.len().saturating_sub(index + 1) > 3
        {
            return;
        }
        self.wave_refilling = true;
        let start = self.queue.len().saturating_sub(150);
        let exclude_ids: Vec<String> = self.queue[start..].iter().map(|t| t.id.clone()).collect();
        let api = self.api.clone();
        let vibe = self.wave_vibe.clone();
        cx.spawn(async move |this, cx| {
            let res =
                runtime::run_tokio(async move { api.get_my_wave(&vibe, exclude_ids).await }).await;
            let _ = this.update(cx, |app, cx| {
                app.wave_refilling = false;
                if let Ok(more) = res {
                    let existing: HashSet<String> =
                        app.queue.iter().map(|t| t.id.clone()).collect();
                    for t in more {
                        if !existing.contains(&t.id) {
                            app.queue.push(t);
                        }
                    }
                    app.enqueue_missing_covers(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn submit_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value.clone();
        self.submit_search_query(query, cx);
    }

    pub fn submit_search_query(&mut self, raw_query: String, cx: &mut Context<Self>) {
        let query = raw_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        self.search_loading = true;
        self.search_error = None;
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.search_catalog(&query).await }).await;
            let _ = this.update(cx, |app, cx| {
                app.search_loading = false;
                match res {
                    Ok(bundle) => {
                        app.search_results = bundle.tracks;
                        app.search_artists = bundle.artists;
                        app.search_albums = bundle.albums;
                        app.enqueue_missing_covers(cx);
                    }
                    Err(e) => app.search_error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn collapse_now_playing_for_detail(&mut self) {
        if self.now_playing_open {
            if self.detail_stack.is_empty() {
                self.detail_return_to_now_playing = true;
            }
            self.now_playing_open = false;
            self.now_playing_spring.set_target(0.0, self.reduced_motion);
            self.wake_ticker();
        }
    }

    pub fn navigate_detail_back(&mut self, cx: &mut Context<Self>) {
        self.detail_stack.pop();
        self.detail_scroll.reset();
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        if self.detail_stack.is_empty() && self.detail_return_to_now_playing {
            self.detail_return_to_now_playing = false;
            self.now_playing_open = true;
            self.now_playing_spring.set_target(1.0, self.reduced_motion);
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
        self.detail_scroll.reset();
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);

        if let Some(cached) = self.artist_cache.get(&artist_id).cloned() {
            self.detail_stack.push(DetailPageEntry {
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
        self.detail_stack.push(DetailPageEntry {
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
            let res = runtime::run_tokio(async move { api.get_artist(&fetch_id).await }).await;
            let _ = this.update(cx, |app, cx| {
                if let Ok(ref details) = res {
                    app.artist_cache.insert(target_id.clone(), details.clone());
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
        self.detail_scroll.reset();
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);

        if let Some(cached) = self.album_cache.get(&album_id).cloned() {
            self.detail_stack.push(DetailPageEntry {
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
            let res = runtime::run_tokio(async move { api.get_album(&fetch_id).await }).await;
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

    pub fn open_artist_for_track(&mut self, track: Track, cx: &mut Context<Self>) {
        if let Some(first) = track.artists.into_iter().next() {
            self.open_artist_for_ref(first.id, first.name, cx);
        }
    }

    pub fn open_album_for_track(&mut self, track: Track, cx: &mut Context<Self>) {
        let cover_hint = track.cover.as_ref().and_then(|c| c.url.clone());
        if let Some(alb) = &track.album {
            if !alb.id.trim().is_empty() && alb.id != "unknown" {
                self.open_album_by_id(alb.id.clone(), alb.title.clone(), cover_hint, cx);
                return;
            }
        }
        let title = track.title.clone();
        let artist = track.artist_names();
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res =
                runtime::run_tokio(async move { api.resolve_album_id(&title, &artist).await })
                    .await;
            if let Ok(album_id) = res {
                let _ = this.update(cx, |app, cx| {
                    app.open_album_by_id(album_id, track.title, cover_hint, cx);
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
            DetailKind::Album => entry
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

    pub fn open_playlist(&mut self, playlist: UserPlaylist, cx: &mut Context<Self>) {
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

    fn find_track_by_id(&self, track_id: &str) -> Option<Track> {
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

    pub fn handle_track_click(&mut self, action: TrackClickAction, cx: &mut Context<Self>) {
        match action {
            TrackClickAction::PlayPopular(idx) => {
                self.play_list(self.popular.clone(), idx, cx);
            }
            TrackClickAction::PlayLiked(idx) => {
                self.play_list(self.liked_tracks.clone(), idx, cx);
            }
            TrackClickAction::PlayPlaylist(idx) => {
                self.play_list(self.playlist_tracks.clone(), idx, cx);
            }
            TrackClickAction::PlaySearch(idx) => {
                self.play_list(self.search_results.clone(), idx, cx);
            }
            TrackClickAction::PlayMix(mix_idx, idx) => {
                if let Some(mix) = self.mixes.get(mix_idx) {
                    self.play_list(mix.tracks.clone(), idx, cx);
                }
            }
            TrackClickAction::PlayDetail(idx) => {
                let tracks = self
                    .detail_stack
                    .last()
                    .and_then(|entry| match entry.kind {
                        DetailKind::Artist => entry.artist.as_ref().map(|a| a.tracks.clone()),
                        DetailKind::Album => entry.album.as_ref().map(|a| a.tracks.clone()),
                    })
                    .unwrap_or_default();
                if !tracks.is_empty() {
                    self.play_list(tracks, idx, cx);
                }
            }
        }
    }

    fn play_list(&mut self, tracks: Vec<Track>, idx: usize, cx: &mut Context<Self>) {
        if tracks.is_empty() {
            return;
        }
        self.is_wave_active = false;
        self.wave_refilling = false;
        self.is_shuffled = false;
        self.original_queue = tracks.clone();
        let target = idx.min(tracks.len() - 1);
        self.queue = tracks;
        self.play_index(target, cx);
    }

    pub fn play_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(track) = self.queue.get(index).cloned() else {
            return;
        };
        self.current_index = Some(index);
        self.claim_local_slave();
        self.lan_pending_seek = None;
        self.set_playback_state(false, true);
        self.position_ms = 0;
        self.seek_preview_ms = None;
        self.dragging_seek = false;
        self.duration_ms = track.duration_ms;
        self.active_stream = None;
        self.lyrics_track_id = None;
        self.lyrics_lines.clear();
        self.lyrics_loading = false;
        self.lyrics_error = None;
        self.last_scrolled_lyric = None;
        self.prev_active_lyric = None;
        self.lyrics_scroll.reset();
        self.track_anim_gen = self.track_anim_gen.wrapping_add(1);
        self.sync_ambient();
        self.enqueue_missing_covers(cx);
        if self.now_playing_open {
            self.load_lyrics_for_current(cx);
        }
        self.maybe_refill_wave(index, cx);
        self.push_lan_state(true);
        cx.notify();

        let epoch = self.audio.next_epoch();
        let api = self.api.clone();
        let engine = self.audio.clone();
        let user_vol = self.volume;
        let preferred_platform = self.preferred_platform.clone();
        let cache_max_mb = self.cache_max_mb;
        let known_loudness = self.loudness_map.get(&track.id).copied();

        cx.spawn(async move |this, cx| {
            let outcome = runtime::run_tokio(playback::resolve_and_play_track(
                api,
                engine,
                track,
                epoch,
                user_vol,
                preferred_platform,
                cache_max_mb,
                known_loudness,
            ))
            .await;

            let _ = this.update(cx, |app, cx| {
                if app.audio.current_epoch() != outcome.epoch {
                    return;
                }
                if let Some(db) = outcome.measured_loudness {
                    app.loudness_map.insert(outcome.track_id.clone(), db);
                    let snapshot = app.loudness_map.clone();
                    runtime::tokio_runtime().spawn_blocking(move || {
                        storage::save_loudness_map(&snapshot);
                    });
                }
                match outcome.result {
                    Ok(()) => {
                        app.set_playback_state(true, false);
                        app.current_norm_gain = outcome.norm_gain;
                        app.duration_ms = outcome.duration_ms;
                        app.stream_source_label = outcome.source_label;
                        app.active_stream = outcome.active_stream;
                        if let Some((pending_epoch, target_ms)) = app.lan_pending_seek.take() {
                            if pending_epoch == outcome.epoch && target_ms > 0 {
                                app.seek_to(target_ms, cx);
                            }
                        }
                        app.push_lan_state(true);
                    }
                    Err(e) => {
                        logger::log("gpui-player", format!("Playback error: {e}"));
                        app.set_playback_state(false, false);
                        app.push_lan_state(true);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_lyrics_for_current(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.current_track().cloned() else {
            return;
        };
        if self.lyrics_track_id.as_deref() == Some(track.id.as_str())
            && (!self.lyrics_lines.is_empty()
                || self.lyrics_loading
                || self.lyrics_error.is_some())
        {
            return;
        }
        let track_id = track.id.clone();
        self.lyrics_track_id = Some(track_id.clone());
        self.lyrics_lines.clear();
        self.lyrics_loading = true;
        self.lyrics_error = None;
        self.last_scrolled_lyric = None;
        self.prev_active_lyric = None;
        let api = self.api.clone();

        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.search_lyrics(&track).await }).await;
            let _ = this.update(cx, |app, cx| {
                if app.lyrics_track_id.as_deref() != Some(track_id.as_str()) {
                    return;
                }
                app.lyrics_loading = false;
                match res {
                    Ok(lines) => app.lyrics_lines = lines,
                    Err(e) => app.lyrics_error = Some(e),
                }
                app.wake_ticker();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        if self.is_playing {
            self.audio.pause();
            self.set_playback_state(false, self.is_buffering);
        } else {
            self.claim_local_slave();
            self.audio.resume();
            self.set_playback_state(true, self.is_buffering);
        }
        self.push_lan_state(true);
        cx.notify();
    }

    pub fn next_track(&mut self, cx: &mut Context<Self>) {
        if self.queue.is_empty() {
            return;
        }
        let next = match self.current_index {
            Some(i) if i + 1 < self.queue.len() => Some(i + 1),
            Some(_) if self.repeat_mode == RepeatMode::All => Some(0),
            None => Some(0),
            _ => None,
        };
        if let Some(idx) = next {
            self.play_index(idx, cx);
        }
    }

    pub fn prev_track(&mut self, cx: &mut Context<Self>) {
        if self.position_ms > 3000 {
            self.seek_to(0, cx);
            return;
        }
        if let Some(i) = self.current_index {
            if i > 0 {
                self.play_index(i - 1, cx);
            } else {
                self.seek_to(0, cx);
            }
        }
    }

    fn on_track_finished(&mut self, cx: &mut Context<Self>) {
        if self.repeat_mode == RepeatMode::One {
            if let Some(idx) = self.current_index {
                self.play_index(idx, cx);
                return;
            }
        }
        if let Some(i) = self.current_index {
            if i + 1 < self.queue.len() {
                self.play_index(i + 1, cx);
                return;
            }
            if self.repeat_mode == RepeatMode::All && !self.queue.is_empty() {
                self.play_index(0, cx);
                return;
            }
        }
        self.set_playback_state(false, false);
        self.position_ms = 0;
        self.push_lan_state(true);
    }

    pub fn seek_to(&mut self, target_ms: u64, cx: &mut Context<Self>) {
        self.position_ms = target_ms;
        if let Some(src) = self.active_stream.clone() {
            let epoch = self.audio.next_epoch();
            self.set_playback_state(self.is_playing, true);
            let api = self.api.clone();
            let engine = self.audio.clone();
            let effective_vol = effective_audio_volume(self.volume, self.current_norm_gain);
            cx.spawn(async move |this, cx| {
                let res = runtime::run_tokio(async move {
                    play_from_source(
                        api.http().clone(),
                        engine,
                        &src,
                        epoch,
                        target_ms,
                        effective_vol,
                    )
                    .await
                })
                .await;
                let _ = this.update(cx, |app, cx| {
                    if app.audio.current_epoch() == epoch {
                        app.set_playback_state(res.is_ok(), false);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.push_lan_state(true);
        cx.notify();
    }

    pub fn set_volume_live(&mut self, vol: f32, cx: &mut Context<Self>) {
        self.volume = vol.clamp(0.0, 1.0);
        let eff = effective_audio_volume(self.volume, self.current_norm_gain);
        self.audio.set_volume(eff);
        self.push_lan_state(false);
        cx.notify();
    }

    fn claim_local_slave(&mut self) {
        self.lan_is_local_slave = true;
        self.lan_last_local_claim_at = Some(Instant::now());
    }

    pub fn push_lan_state(&mut self, force: bool) {
        let track_payload = self.current_track().map(LanTrackPayload::from);
        let track_id = track_payload.as_ref().map(|t| t.id.clone());
        let is_playing = self.is_playing || self.is_buffering;
        let duration_ms = if self.duration_ms > 0 {
            self.duration_ms
        } else {
            track_payload.as_ref().map(|t| t.duration_ms).unwrap_or(0)
        };
        let vol_pct = (self.volume.clamp(0.0, 1.0) * 100.0).round() as u32;
        let pos_ms = self.position_ms;
        let sig = (
            track_id,
            is_playing,
            self.lan_is_local_slave,
            duration_ms,
            vol_pct,
        );

        let sig_changed = self.lan_last_sent_sig.as_ref() != Some(&sig);
        let pos_jumped = pos_ms.abs_diff(self.lan_last_sent_pos_ms) >= 1500;
        let periodic_due =
            is_playing && self.lan_last_sent_at.elapsed() >= Duration::from_millis(1000);

        if !(force || sig_changed || pos_jumped || periodic_due) {
            return;
        }

        self.lan_last_sent_sig = Some(sig);
        self.lan_last_sent_pos_ms = pos_ms;
        self.lan_last_sent_at = Instant::now();

        let payload = LanPlaybackStatePayload {
            is_playing,
            position_ms: pos_ms,
            duration_ms,
            volume: Some(self.volume.clamp(0.0, 1.0)),
            is_slave: Some(self.lan_is_local_slave),
            updated_at: now_millis(),
            track: track_payload,
        };
        self.lan.send_desktop_state(payload);
    }

    fn start_lan_listener(
        &self,
        mut rx: tokio::sync::mpsc::UnboundedReceiver<LanConnectEvent>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            loop {
                let (ev_opt, next_rx) = runtime::run_tokio(async move {
                    let ev = rx.recv().await;
                    (ev, rx)
                })
                .await;
                rx = next_rx;
                let Some(ev) = ev_opt else {
                    break;
                };

                let keep_going = this.update(cx, |app, cx| match ev {
                    LanConnectEvent::PeersChanged(peers) => {
                        app.lan_peers = peers;
                        app.push_lan_state(true);
                        cx.notify();
                    }
                    LanConnectEvent::RemoteState(remote) => {
                        let local_active = app.is_playing || app.is_buffering;
                        let grace_elapsed = app
                            .lan_last_local_claim_at
                            .map(|t| t.elapsed() > Duration::from_millis(LOCAL_CLAIM_GRACE_MS))
                            .unwrap_or(true);
                        if remote.is_playing && !local_active && grace_elapsed {
                            app.lan_is_local_slave = false;
                        }
                        app.lan_remote_states
                            .insert(remote.device_id.clone(), remote);
                        app.push_lan_state(false);
                        cx.notify();
                    }
                    LanConnectEvent::RemoteStateCleared { device_id } => {
                        app.lan_remote_states.remove(&device_id);
                        cx.notify();
                    }
                    LanConnectEvent::Command(cmd) => {
                        app.handle_lan_command(cmd, cx);
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn play_lan_track(
        &mut self,
        track_payload: LanTrackPayload,
        position_ms: Option<u64>,
        queue: Option<Vec<LanTrackPayload>>,
        start_index: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.claim_local_slave();
        let target_id = track_payload.id.clone();
        let mut tracks: Vec<Track> = queue
            .filter(|q| !q.is_empty())
            .map(|q| q.into_iter().map(LanTrackPayload::into_track).collect())
            .unwrap_or_else(|| vec![track_payload.into_track()]);

        if tracks.is_empty() {
            return;
        }
        let target_idx = start_index
            .filter(|&i| i < tracks.len())
            .or_else(|| tracks.iter().position(|t| t.id == target_id))
            .unwrap_or(0);

        self.is_wave_active = false;
        self.wave_refilling = false;
        self.is_shuffled = false;
        self.original_queue = tracks.clone();
        self.queue = std::mem::take(&mut tracks);
        self.play_index(target_idx, cx);
        if let Some(pos) = position_ms.filter(|&ms| ms > 0) {
            self.lan_pending_seek = Some((self.audio.current_epoch(), pos));
        }
    }

    fn handle_lan_command(&mut self, cmd: LanRemoteCommand, cx: &mut Context<Self>) {
        match cmd.action {
            LanCommandAction::Play => {
                if let Some(track) = cmd.track {
                    self.play_lan_track(track, cmd.position_ms, cmd.queue, cmd.start_index, cx);
                } else {
                    self.claim_local_slave();
                    if !self.is_playing && self.current_track().is_some() {
                        self.audio.resume();
                        self.set_playback_state(true, self.is_buffering);
                    }
                }
            }
            LanCommandAction::Pause => {
                if self.is_playing {
                    self.audio.pause();
                    self.set_playback_state(false, self.is_buffering);
                }
            }
            LanCommandAction::Toggle => {
                self.toggle_play_pause(cx);
                return;
            }
            LanCommandAction::Next => {
                self.claim_local_slave();
                self.next_track(cx);
            }
            LanCommandAction::Prev => {
                self.claim_local_slave();
                self.prev_track(cx);
            }
            LanCommandAction::Seek => {
                if let Some(pos) = cmd.position_ms {
                    self.seek_to(pos, cx);
                    return;
                }
            }
            LanCommandAction::Handoff => {
                if let Some(track) = cmd.track {
                    self.play_lan_track(track, cmd.position_ms, cmd.queue, cmd.start_index, cx);
                } else {
                    self.lan_is_local_slave = false;
                    self.lan_pending_seek = None;
                    if self.is_playing || self.is_buffering {
                        self.audio.pause();
                        self.set_playback_state(false, false);
                    }
                }
            }
            LanCommandAction::SetVolume => {
                if let Some(v) = cmd.volume {
                    self.set_volume_live(v, cx);
                    return;
                }
            }
        }
        self.push_lan_state(true);
        cx.notify();
    }

    pub fn active_lan_remote(&self) -> Option<LanRemoteState> {
        if self.lan_is_local_slave {
            return None;
        }
        let mut list: Vec<LanRemoteState> = self
            .lan_remote_states
            .values()
            .filter(|s| s.track.is_some())
            .cloned()
            .collect();
        if list.is_empty() {
            return None;
        }
        list.sort_by(|a, b| {
            b.is_slave
                .unwrap_or(false)
                .cmp(&a.is_slave.unwrap_or(false))
                .then_with(|| b.is_playing.cmp(&a.is_playing))
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        let best = list.into_iter().next()?;
        let desktop_playing = self.is_playing || self.is_buffering;
        if !best.is_slave.unwrap_or(false) && !best.is_playing && desktop_playing {
            return None;
        }
        Some(best)
    }

    pub fn send_lan_command(&self, action: LanCommandAction, target_device_id: String) {
        self.lan.send_command(LanCommandPayload {
            action,
            position_ms: None,
            volume: None,
            track: None,
            queue: None,
            start_index: None,
            shuffle: None,
            target_device_id: Some(target_device_id),
        });
    }

    pub fn handoff_lan_to_desktop(&mut self, remote: LanRemoteState, cx: &mut Context<Self>) {
        self.claim_local_slave();
        let target_id = remote.device_id.clone();
        if let Some(entry) = self.lan_remote_states.get_mut(&target_id) {
            entry.is_playing = false;
            entry.is_slave = Some(false);
        }
        self.lan.send_command(LanCommandPayload {
            action: LanCommandAction::Handoff,
            position_ms: None,
            volume: None,
            track: None,
            queue: None,
            start_index: None,
            shuffle: None,
            target_device_id: Some(target_id),
        });
        if let Some(track) = remote.track {
            let pos = (remote.position_ms > 0).then_some(remote.position_ms);
            self.play_lan_track(track, pos, None, None, cx);
        }
        self.push_lan_state(true);
        cx.notify();
    }

    pub fn update_seek_preview_from_x(&mut self, x_px: Pixels, cx: &mut Context<Self>) {
        if let Some(bounds) = self.seek_bar_bounds.get() {
            let w = f32::from(bounds.size.width).max(1.0);
            let x = f32::from(x_px - bounds.left());
            let ratio = (x / w).clamp(0.0, 1.0);
            let target = ((self.duration_ms as f64) * (ratio as f64)) as u64;
            self.seek_preview_ms = Some(target);
            cx.notify();
        }
    }

    pub fn update_vol_from_x(&mut self, x_px: Pixels, cx: &mut Context<Self>) {
        if let Some(bounds) = self.vol_bar_bounds.get() {
            let w = f32::from(bounds.size.width).max(1.0);
            let x = f32::from(x_px - bounds.left());
            let ratio = (x / w).clamp(0.0, 1.0);
            self.set_volume_live(ratio, cx);
        }
    }

    fn handle_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dragging_seek {
            self.update_seek_preview_from_x(ev.position.x, cx);
        }
        if self.dragging_vol {
            self.update_vol_from_x(ev.position.x, cx);
        }
    }

    fn handle_mouse_up(
        &mut self,
        _: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dragging_seek {
            self.dragging_seek = false;
            if let Some(target_ms) = self.seek_preview_ms.take() {
                self.seek_to(target_ms, cx);
            } else {
                cx.notify();
            }
        }
        if self.dragging_vol {
            self.dragging_vol = false;
            self.save_settings();
            cx.notify();
        }
    }

    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        if self.queue.len() <= 1 {
            return;
        }
        let current_id = self.current_track().map(|t| t.id.clone());
        self.is_shuffled = !self.is_shuffled;
        if self.is_shuffled {
            let mut rest: Vec<Track> = self
                .queue
                .iter()
                .filter(|t| Some(&t.id) != current_id.as_ref())
                .cloned()
                .collect();
            let mut seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as u64)
                .unwrap_or(42);
            for i in (1..rest.len()).rev() {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let j = (seed as usize) % (i + 1);
                rest.swap(i, j);
            }
            if let Some(cur) = self.current_track().cloned() {
                rest.insert(0, cur);
                self.current_index = Some(0);
            }
            self.queue = rest;
        } else {
            self.queue = self.original_queue.clone();
            if let Some(id) = current_id {
                self.current_index = self.queue.iter().position(|t| t.id == id);
            }
        }
        cx.notify();
    }

    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.repeat_mode = match self.repeat_mode {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
        cx.notify();
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key == "space" && self.logged_in {
            self.toggle_play_pause(cx);
        }
    }
}

impl Focusable for VasyanApp {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for VasyanApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.step_frame_animations(window, cx);

        if !self.logged_in {
            return login::render(self, window, cx);
        }

        let viewport_w = f32::from(window.viewport_size().width);
        let blurred_bg = self.current_blurred_cover();
        let backdrop = theme::rgb_f32(
            theme::blend_rgb(theme::BASE_BG_RGB, self.backdrop_rgb, 0.50),
            1.0,
        );
        let np_bg_top = theme::rgb_f32(
            theme::blend_rgb(theme::BASE_BG_RGB, self.backdrop_rgb, 0.62),
            1.0,
        );

        let page_gen = self.page_anim_gen;
        let page_el = if let Some(entry) = self.detail_stack.last() {
            match entry.kind {
                DetailKind::Artist => artist::render(self, entry, cx),
                DetailKind::Album => album::render(self, entry, cx),
            }
        } else {
            match self.page {
                Page::Home => home::render(self, viewport_w, cx),
                Page::Search => search::render(self, cx),
                Page::Library => library::render(self, cx),
                Page::Settings => settings::render(self, cx),
            }
        };
        let base_page: AnyElement = if self.reduced_motion {
            div()
                .size_full()
                .pl(px(84.0))
                .pr_5()
                .py_3()
                .child(page_el)
                .into_any_element()
        } else {
            div()
                .size_full()
                .pl(px(84.0))
                .pr_5()
                .py_3()
                .child(page_el)
                .with_animation(
                    ("page-enter", page_gen),
                    Animation::new(motion::DURATION_TAB).with_easing(motion::ease_out_strong),
                    |el, delta| el.opacity(0.72 + 0.28 * delta),
                )
                .into_any_element()
        };

        let np_p = self.now_playing_spring.value.clamp(0.0, 1.0);
        let show_now_playing = np_p > 0.005;
        let np_top = if self.reduced_motion {
            0.0
        } else {
            (1.0 - np_p) * 28.0
        };

        let q = self.queue_spring.value.clamp(0.0, 1.0);
        let show_queue = q > 0.005;
        let q_right = if self.reduced_motion {
            8.0
        } else {
            8.0 - 340.0 * (1.0 - q)
        };

        let active_remote_for_render = self.active_lan_remote();
        let lan_prev_hk = motion::hover_key("lan-prev");
        let lan_prev_h = self.hover_val(lan_prev_hk);
        let lan_toggle_hk = motion::hover_key("lan-toggle");
        let lan_toggle_h = self.hover_val(lan_toggle_hk);
        let lan_next_hk = motion::hover_key("lan-next");
        let lan_next_h = self.hover_val(lan_next_hk);
        let lan_handoff_hk = motion::hover_key("lan-handoff");
        let lan_handoff_h = self.hover_val(lan_handoff_hk);
        let lan_accent = theme::rgb_f32(self.accent_rgb, 1.0);
        let lan_banner_tint = theme::blend_rgb(theme::BASE_BG_RGB, self.backdrop_rgb, 0.56);

        div()
            .id("vasyan-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_move(cx.listener(Self::handle_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::handle_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::handle_mouse_up))
            .size_full()
            .relative()
            .bg(linear_gradient(
                145.0,
                linear_color_stop(backdrop, 0.0),
                linear_color_stop(theme::base_bg(), 0.72),
            ))
            .font_family(FONT_FAMILY)
            // Soft blurred ambient cover layer behind entire workspace
            .when_some(blurred_bg.clone(), |el, blur_img| {
                el.child(
                    img(blur_img)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(0.18),
                )
            })
            // Foreground app chrome
            .child(
                div()
                    .relative()
                    .size_full()
                    .px_3()
                    .pb_3()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    // Top window drag & controls bar flush with y=0 for reliable drag & double-click maximize
                    .child(
                        div()
                            .w_full()
                            .h(px(36.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .id("titlebar-drag")
                                    .flex_1()
                                    .h_full()
                                    .window_control_area(WindowControlArea::Drag)
                                    .on_mouse_down(MouseButton::Left, |ev, _, cx| {
                                        cx.stop_propagation();
                                        if ev.click_count >= 2 {
                                            win32_window::toggle_maximize();
                                        } else {
                                            win32_window::start_drag();
                                        }
                                    }),
                            )
                            .child(components::titlebar_controls(self, window, cx)),
                    )
                    // Full-bleed center workspace: content sits directly on the ambient canvas,
                    // while the Liquid Glass navigation pill floats cleanly on top at left
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .relative()
                            .overflow_hidden()
                            .child(base_page)
                            .when(show_now_playing, |el| {
                                el.child(
                                    div()
                                        .id("now-playing-overlay")
                                        .occlude()
                                        .absolute()
                                        .left_0()
                                        .right_0()
                                        .top(px(np_top))
                                        .h_full()
                                        .rounded_2xl()
                                        .overflow_hidden()
                                        .bg(linear_gradient(
                                            145.0,
                                            linear_color_stop(np_bg_top, 0.0),
                                            linear_color_stop(theme::base_bg(), 0.78),
                                        ))
                                        .when_some(blurred_bg.clone(), |ov, blur_img| {
                                            ov.child(
                                                img(blur_img)
                                                    .absolute()
                                                    .inset_0()
                                                    .size_full()
                                                    .object_fit(ObjectFit::Cover)
                                                    .opacity(0.22),
                                            )
                                        })
                                        .pl(px(88.0))
                                        .pr_6()
                                        .pt_6()
                                        .pb(px(108.0))
                                        .opacity(np_p)
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                                        .child(
                                            div()
                                                .relative()
                                                .size_full()
                                                .child(now_playing::render(self, viewport_w, cx)),
                                        ),
                                )
                            })
                            // Floating Liquid Glass navigation pill on top of canvas & overlays
                            .child(
                                div()
                                    .absolute()
                                    .top(px(8.0))
                                    .left(px(8.0))
                                    .child(sidebar::render(self, cx)),
                            )
                            .when(show_queue, |el| {
                                el.child(
                                    div()
                                        .id("queue-overlay")
                                        .occlude()
                                        .absolute()
                                        .top(px(8.0))
                                        .bottom(px(102.0))
                                        .right(px(q_right))
                                        .w(px(320.0))
                                        .opacity(q)
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                                        .child(queue_drawer::render(self, cx)),
                                )
                            })
                            // Floating LAN Connect banner when music plays/pauses on a paired phone
                            .when_some(active_remote_for_render, |el, remote| {
                                let dev_id_prev = remote.device_id.clone();
                                let dev_id_toggle = remote.device_id.clone();
                                let dev_id_next = remote.device_id.clone();
                                let remote_handoff = remote.clone();
                                let is_playing = remote.is_playing;
                                let track_title = remote
                                    .track
                                    .as_ref()
                                    .map(|t| t.title.clone())
                                    .unwrap_or_default();
                                let track_artist = remote
                                    .track
                                    .as_ref()
                                    .map(|t| t.artist.clone())
                                    .filter(|a| !a.is_empty());

                                el.child(
                                    div()
                                        .id("lan-connect-banner")
                                        .occlude()
                                        .absolute()
                                        .bottom(px(100.0))
                                        .left(px(76.0))
                                        .right(px(16.0))
                                        .h(px(42.0))
                                        .rounded(px(18.0))
                                        .overflow_hidden()
                                        .border_1()
                                        .border_color(theme::hex_alpha(0xFFFFFF, 0.14))
                                        .bg(gpui::backdrop_blur(
                                            theme::rgb_f32(lan_banner_tint, 0.42),
                                            24.0,
                                        ))
                                        .px_3p5()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .min_w_0()
                                                .flex_1()
                                                .child(
                                                    div()
                                                        .w(px(7.0))
                                                        .h(px(7.0))
                                                        .flex_none()
                                                        .rounded_full()
                                                        .bg(if is_playing {
                                                            theme::hex_alpha(0x4ADE80, 1.0)
                                                        } else {
                                                            theme::text_muted()
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .flex_none()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(theme::text_secondary())
                                                        .child(format!(
                                                            "{} {}",
                                                            if is_playing {
                                                                "Играет на"
                                                            } else {
                                                                "На паузе на"
                                                            },
                                                            remote.device_name
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .flex_none()
                                                        .text_xs()
                                                        .text_color(theme::text_muted())
                                                        .child("•"),
                                                )
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1()
                                                        .overflow_hidden()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(
                                                                    gpui::FontWeight::MEDIUM,
                                                                )
                                                                .text_color(theme::text_primary())
                                                                .child(track_title),
                                                        )
                                                        .when_some(track_artist, |row, artist| {
                                                            row.child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        theme::text_muted(),
                                                                    )
                                                                    .child(format!("— {artist}")),
                                                            )
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_none()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .id("lan-prev-btn")
                                                        .w(px(26.0))
                                                        .h(px(26.0))
                                                        .rounded_full()
                                                        .bg(theme::hex_alpha(
                                                            0xFFFFFF,
                                                            0.10 * lan_prev_h,
                                                        ))
                                                        .active(|s| s.opacity(0.75))
                                                        .cursor_pointer()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .on_hover(cx.listener(
                                                            move |this, hovered, window, cx| {
                                                                this.set_hover(
                                                                    lan_prev_hk, *hovered, window,
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, _| {
                                                                this.send_lan_command(
                                                                    LanCommandAction::Prev,
                                                                    dev_id_prev.clone(),
                                                                );
                                                            },
                                                        ))
                                                        .child(icons::icon(
                                                            icons::PREV,
                                                            13.0,
                                                            theme::text_primary(),
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .id("lan-toggle-btn")
                                                        .w(px(26.0))
                                                        .h(px(26.0))
                                                        .rounded_full()
                                                        .bg(lan_accent
                                                            .opacity(0.88 + 0.12 * lan_toggle_h))
                                                        .active(|s| s.opacity(0.8))
                                                        .cursor_pointer()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .on_hover(cx.listener(
                                                            move |this, hovered, window, cx| {
                                                                this.set_hover(
                                                                    lan_toggle_hk, *hovered,
                                                                    window, cx,
                                                                );
                                                            },
                                                        ))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, _| {
                                                                this.send_lan_command(
                                                                    LanCommandAction::Toggle,
                                                                    dev_id_toggle.clone(),
                                                                );
                                                            },
                                                        ))
                                                        .child(icons::icon(
                                                            if is_playing {
                                                                icons::PAUSE
                                                            } else {
                                                                icons::PLAY
                                                            },
                                                            12.0,
                                                            theme::base_bg(),
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .id("lan-next-btn")
                                                        .w(px(26.0))
                                                        .h(px(26.0))
                                                        .rounded_full()
                                                        .bg(theme::hex_alpha(
                                                            0xFFFFFF,
                                                            0.10 * lan_next_h,
                                                        ))
                                                        .active(|s| s.opacity(0.75))
                                                        .cursor_pointer()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .on_hover(cx.listener(
                                                            move |this, hovered, window, cx| {
                                                                this.set_hover(
                                                                    lan_next_hk, *hovered, window,
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, _| {
                                                                this.send_lan_command(
                                                                    LanCommandAction::Next,
                                                                    dev_id_next.clone(),
                                                                );
                                                            },
                                                        ))
                                                        .child(icons::icon(
                                                            icons::NEXT,
                                                            13.0,
                                                            theme::text_primary(),
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .id("lan-handoff-btn")
                                                        .ml_1()
                                                        .px_3()
                                                        .h(px(26.0))
                                                        .rounded_full()
                                                        .bg(theme::hex_alpha(
                                                            0xFFFFFF,
                                                            0.10 + 0.10 * lan_handoff_h,
                                                        ))
                                                        .active(|s| s.opacity(0.78))
                                                        .cursor_pointer()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(theme::text_primary())
                                                        .on_hover(cx.listener(
                                                            move |this, hovered, window, cx| {
                                                                this.set_hover(
                                                                    lan_handoff_hk, *hovered,
                                                                    window, cx,
                                                                );
                                                            },
                                                        ))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.handoff_lan_to_desktop(
                                                                    remote_handoff.clone(),
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .child("Слушать на ПК"),
                                                ),
                                        ),
                                )
                            })
                            // Bottom floating Liquid Glass player bar (floats above content so GPU backdrop_blur blurs scrolling items)
                            .child(
                                div()
                                    .absolute()
                                    .bottom(px(8.0))
                                    .left(px(8.0))
                                    .right(px(8.0))
                                    .child(player_bar::render(self, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }
}
