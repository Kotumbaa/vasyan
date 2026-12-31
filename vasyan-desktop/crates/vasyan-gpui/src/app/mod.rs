mod auth;
mod cover_loader;
mod detail;
mod lan_connect;
mod library;
pub mod navigation;
mod playback;
mod queue;
mod search;
#[cfg(target_os = "macos")]
mod sleep_timer;
#[cfg(target_os = "macos")]
mod wave_order;
#[cfg(any(windows, target_os = "macos"))]
pub(crate) mod updates;

use crate::input::SimpleInput;
use crate::motion::{self, HoverMap, Spring1D};
use crate::runtime;
use crate::smooth_scroll::SmoothScroll;
use crate::theme::{self, DEFAULT_ACCENT, DEFAULT_BACKDROP, FONT_FAMILY};
use crate::views::titlebar::Titlebar;
use crate::views::{
    album, artist, context_menu, home, lan_banner, library as library_view, login, mini_player,
    now_playing, player_bar, queue_drawer, search as search_view, settings, sidebar,
};
use gpui::{
    AnyElement, Bounds, Context, DispatchPhase, Entity, FocusHandle, Focusable, MouseButton,
    MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, RenderImage, Size, Subscription, Window,
    canvas, div, img, linear_color_stop, linear_gradient, prelude::*, px,
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use vasyan_core::api::VasyanApi;
use vasyan_core::audio::{ActiveStreamSource, AudioEngine};
use vasyan_core::cover::build_rounded_rgba;
use vasyan_core::lan_connect::{
    extract_user_id_from_session, LanConnectHandle, LanPeerInfo, LanRemoteState,
};
use vasyan_core::models::{
    AlbumDetails, AlbumSearchHit, ArtistDetails, ArtistSearchHit, DailyMixItem, LyricLine, Track,
    UserPlaylist,
};
use vasyan_core::storage;

const LOGO_PNG: &[u8] = include_bytes!("../../../../assets/logo.png");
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
    History,
    Playlists,
}

pub use vasyan_core::playback_core::{PlaybackCore, RepeatMode};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DetailKind {
    Artist,
    Album,
    Mix,
}

#[derive(Clone, PartialEq, Eq)]
pub enum ViewKey {
    Home,
    Search,
    Library,
    Settings,
    NowPlaying,
    Detail(DetailKind, String),
}

#[derive(Clone)]
pub enum ContextMenu {
    Track(TrackContextMenu),
    Lyrics { position: gpui::Point<Pixels> },
}

#[derive(Clone)]
pub struct TrackContextMenu {
    pub track: Track,
    pub position: gpui::Point<Pixels>,
    pub playlist_id: Option<String>,
    pub playlist_item_id: Option<String>,
    pub playlists_expanded: bool,
}

#[derive(Clone)]
pub struct DetailPageEntry {
    pub scroll: SmoothScroll,
    pub kind: DetailKind,
    pub id: String,
    pub title_hint: String,
    pub cover_hint: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
    pub artist: Option<Arc<ArtistDetails>>,
    pub album: Option<Arc<AlbumDetails>>,
    pub show_all_tracks: bool,
    pub bio_expanded: bool,
}

pub struct VasyanApp {
    #[cfg(any(windows, target_os = "macos"))]
    pub(crate) updates: updates::Updates,
    pub api: VasyanApi,
    settings_writer: tokio::sync::watch::Sender<Option<storage::AppSettings>>,
    account_generation: u64,
    search_generation: u64,
    search_task: Option<gpui::Task<()>>,
    pub audio: AudioEngine,
    pub focus_handle: FocusHandle,
    pub logged_in: bool,
    pub registering: bool,
    pub register_ambiguous: bool,
    pub username_input: Entity<SimpleInput>,
    pub login_loading: bool,
    pub login_error: Option<String>,
    pub diag_running: bool,
    pub diag_results: Vec<vasyan_core::api::NetworkCheckResult>,
    pub email_input: Entity<SimpleInput>,
    pub password_input: Entity<SimpleInput>,
    pub search_input: Entity<SimpleInput>,

    pub page: Page,
    pub library_tab: LibraryTab,
    pub now_playing_open: bool,
    pub queue_open: bool,
    pub mini_player_mode: bool,
    pub saved_window_size: Option<Size<Pixels>>,

    #[cfg(target_os = "macos")]
    pub wave_art: crate::views::mac_wave::WaveArt,
    #[cfg(target_os = "macos")]
    wave_history: wave_order::WaveHistory,
    pub wave_vibe: String,
    pub wave_exploration: f32,
    pub wave_error: Option<&'static str>,
    wave_generation: u64,
    listening: vasyan_core::listening::Listening,
    pub wave_loading: bool,
    pub is_wave_active: bool,
    pub wave_refilling: bool,
    pub(super) wave_ended_at: Option<usize>,

    pub home_loading: bool,
    pub popular_loading: bool,
    popular_timer: Option<gpui::Task<()>>,
    pub home_error: Option<String>,
    pub popular: Vec<Track>,
    pub mixes: Vec<DailyMixItem>,

    pub search_loading: bool,
    pub search_direct: bool,
    pub search_error: Option<String>,
    pub search_owner: Option<String>,
    pub recent_queries: Vec<String>,
    pub show_queries: bool,
    pub search_results: Vec<Track>,
    pub search_artists: Vec<ArtistSearchHit>,
    pub search_albums: Vec<AlbumSearchHit>,

    pub detail_stack: Vec<DetailPageEntry>,
    pub detail_scroll: SmoothScroll,
    pub detail_return_to_now_playing: bool,
    pub artist_cache: HashMap<String, Arc<ArtistDetails>>,
    pub album_cache: HashMap<String, Arc<AlbumDetails>>,
    pub resolved_artist_ids: HashMap<String, String>,

    pub library_loading: bool,
    last_library_sync: Option<Instant>,
    pub library_issue: Option<String>,
    pending_likes: HashSet<String>,
    likes_revision: u64,
    lists_revision: u64,
    pub history_tracks: Vec<Track>,
    pub history_cursor: Option<String>,
    pub history_loading: bool,
    pub history_error: bool,
    pub liked_tracks: Vec<Track>,
    pub liked_ids: HashSet<String>,
    pub playlists: Vec<UserPlaylist>,
    pub selected_playlist: Option<UserPlaylist>,
    pub playlist_tracks: Vec<Track>,
    pub playlist_item_ids: Vec<String>,
    pub playlist_loading: bool,
    pub playlist_title_input: Entity<SimpleInput>,
    pub playlist_rename_input: Entity<SimpleInput>,
    pub renaming_playlist: bool,
    pub playlist_mutating: bool,
    pub library_notice: Option<String>,
    pub context_menu: Option<ContextMenu>,
    pub context_menu_closing: bool,

    pub playback_core: PlaybackCore,
    pub queue: Vec<Track>,
    pub original_queue: Vec<Track>,
    pub current_index: Option<usize>,
    pub is_playing: bool,
    pub is_buffering: bool,
    #[cfg(target_os = "macos")]
    sleep_timer: Option<sleep_timer::SleepTimer>,
    pub is_shuffled: bool,
    pub repeat_mode: RepeatMode,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub last_nonzero_volume: f32,
    pub current_norm_gain: f32,
    pub preferred_platform: String,
    pub smooth_transition: bool,
    pub use_railway_server: bool,
    pub last_startup_ms: Option<u64>,
    pub cache_max_mb: u64,
    pub cache_stats: (usize, u64),
    pub yt_oauth_signed_in: bool,
    pub yt_oauth_loading: bool,
    pub yt_oauth_device: Option<vasyan_core::youtube_auth::DeviceCodeInfo>,
    pub yt_oauth_error: Option<String>,
    pub yt_oauth_gen: u64,
    pub yandex_token_input: Entity<SimpleInput>,
    pub yandex_connected: bool,
    pub yandex_account_label: Option<String>,
    pub yandex_loading: bool,
    pub yandex_status_message: Option<String>,
    pub active_stream: Option<ActiveStreamSource>,
    pub stream_source_label: String,
    pub loudness_map: HashMap<String, f32>,

    pub lyrics_offsets: HashMap<String, i32>,
    pub lyrics_request_gen: u64,
    pub lyrics_duration_ms: u64,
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
    cover_start: usize,
    pub playlists_scroll: SmoothScroll,
    pub playlist_tracks_scroll: SmoothScroll,
    pub queue_scroll: SmoothScroll,
    pub settings_scroll: SmoothScroll,

    pub reduced_motion: bool,
    pub opaque_background: bool,
    pub system_opaque: bool,
    pub window_alpha: Spring1D,
    pub ticker_wake: Arc<tokio::sync::Notify>,
    pub queue_spring: Spring1D,
    pub context_menu_spring: Spring1D,
    pub view_fade_spring: Spring1D,
    pub play_ambient_spring: Spring1D,
    pub current_view_key: ViewKey,
    pub prev_view_key: Option<ViewKey>,
    pub prev_detail_entry: Option<DetailPageEntry>,
    pub active_detail_snapshot: Option<DetailPageEntry>,
    pub hover: HoverMap,
    pub press: HoverMap,
    pub pressed_key: Option<u64>,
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
    pub seek_hover_ratio: Option<f32>,
    pub dragging_vol: bool,
    pub dragging_glass_slider: Option<usize>,
    pub glass_params: gpui::LiquidGlassParams,
    pub glass_slider_bounds: [Rc<Cell<Option<Bounds<Pixels>>>>; 10],
    pub marquee_elapsed: f32,
    pub marquee_active: Rc<Cell<bool>>,
    pub marquee_metrics: Rc<RefCell<HashMap<u64, (f32, f32)>>>,
    marquee_last_track_gen: u64,

    pub logo_base_rgba: Option<Vec<u8>>,
    pub logo_tint_rgb: [f32; 3],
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
    lan_incoming: Option<String>,
    lan_outgoing: Option<lan_connect::PendingHandoff>,
    lan_pending_seek: Option<(u64, u64)>,
    lan_last_sent_sig: Option<(Option<String>, bool, bool, u64, u32)>,
    lan_last_sent_pos_ms: u64,
    lan_last_sent_at: Instant,
    _subscriptions: Vec<Subscription>,
}

impl VasyanApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _ = runtime::tokio_runtime();
        let settings = storage::load_settings();
        #[cfg(target_os = "macos")]
        let opaque_background = settings.opaque_background;
        #[cfg(not(target_os = "macos"))]
        let opaque_background = true;
        let system_opaque = window.prefers_reduced_transparency();
        let alpha = if opaque_background || system_opaque { 1.0 } else { theme::WINDOW_ALPHA };
        let session = storage::load_session();
        let logged_in = session.is_some();
        let initial_user_id = session.as_ref().and_then(extract_user_id_from_session);
        let (lan, lan_rx) =
            LanConnectHandle::start(runtime::tokio_runtime().handle(), initial_user_id.clone());
        let api = VasyanApi::from_settings(settings.use_railway_server, session);
        {
            let _guard = runtime::tokio_runtime().enter();
            vasyan_core::innertube::prefetch_visitor_data(api.http());
        }
        let audio = AudioEngine::new();
        let loudness_map = storage::load_loudness_map();

        let logo_base_rgba = build_rounded_rgba(LOGO_PNG, 96, 0.0);
        let logo_tint_rgb = theme::DEFAULT_ACCENT;
        let logo_image = logo_base_rgba
            .as_deref()
            .and_then(|rgba| theme::tint_grayscale_render_image(rgba, 96, 96, logo_tint_rgb));

        let weak_for_login = cx.entity().downgrade();
        let email_input = cx.new(|cx| SimpleInput::new(cx, "Почта или имя пользователя", false));
        let username_input = cx.new(|cx| SimpleInput::new(cx, "Имя пользователя", false));
        let password_input = cx.new(|cx| {
            SimpleInput::new(cx, "Пароль", true).on_submit(move |pw, _, cx| {
                let password = pw.to_string();
                let _ = weak_for_login
                    .update(cx, |app, cx| app.submit_login_with_password(password, cx));
            })
        });

        let weak_for_search = cx.entity().downgrade();
        let weak_for_search_change = weak_for_search.clone();
        let search_input = cx.new(|cx| {
            SimpleInput::new(cx, "Поиск треков, артистов или ссылка (SC / YT / Spotify)...", false)
                .with_transparent_bg()
                .on_change(move |q, _, cx| {
                    let query = q.to_owned();
                    let _ = weak_for_search_change
                        .update(cx, |app, cx| app.update_search_query(query, cx));
                })
                .on_submit(move |q, _, cx| {
                    let query = q.to_string();
                    let _ = weak_for_search
                        .update(cx, |app, cx| app.submit_search_query(query, cx));
                })
        });

        let weak_for_pl_create = cx.entity().downgrade();
        let playlist_title_input = cx.new(|cx| {
            SimpleInput::new(cx, "Название нового плейлиста...", false)
                .with_transparent_bg()
                .on_submit(move |_, _, cx| {
                    let _ = weak_for_pl_create
                        .update(cx, |app, cx| app.create_playlist_from_input(cx));
                })
        });

        let weak_for_pl_rename = cx.entity().downgrade();
        let playlist_rename_input = cx.new(|cx| {
            SimpleInput::new(cx, "Новое название...", false)
                .with_transparent_bg()
                .on_submit(move |_, _, cx| {
                    let _ = weak_for_pl_rename
                        .update(cx, |app, cx| app.commit_rename_playlist(cx));
                })
        });

        let weak_for_ym_token = cx.entity().downgrade();
        let yandex_token_input = cx.new(|cx| {
            SimpleInput::new(cx, "Вставьте OAuth-токен или ссылку редиректа...", true)
                .on_submit(move |_, _, cx| {
                    let _ = weak_for_ym_token
                        .update(cx, |app, cx| app.submit_yandex_token(cx));
                })
        });
        let yandex_saved = vasyan_core::yandex_music::saved_account_status();
        let yandex_connected = yandex_saved.is_some();
        let yandex_account_label = yandex_saved.map(|s| {
            if s.has_plus {
                format!("{} · Плюс", s.login)
            } else {
                s.login
            }
        });

        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);

        let window_active_sub = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.popular_timer = None;
                this.finish_active_drags(cx);
            } else if this.logged_in {
                this.refresh_popular(cx);
                this.refresh_library(false, cx);
                if this.page == Page::Library && this.library_tab == LibraryTab::History {
                    this.load_history(false, cx);
                }
            }
            cx.notify();
        });
        let initial_vol = settings.volume.clamp(0.0, 1.0);
        let initial_nonzero_vol = if initial_vol > 0.02 { initial_vol } else { 0.5 };

        let mut app = Self {
            #[cfg(any(windows, target_os = "macos"))]
            updates: updates::Updates::new(&settings),
            api,
            audio,
            focus_handle,
            logged_in,
            registering: false,
            register_ambiguous: false,
            username_input,
            login_loading: false,
            login_error: None,
            diag_running: false,
            diag_results: Vec::new(),
            email_input,
            password_input,
            search_input,
            page: Page::Home,
            library_tab: LibraryTab::Liked,
            now_playing_open: false,
            queue_open: false,
            mini_player_mode: false,
            saved_window_size: None,
            #[cfg(target_os = "macos")]
            wave_art: Default::default(),
            #[cfg(target_os = "macos")]
            wave_history: Default::default(),
            wave_vibe: settings.wave_vibe,
            settings_writer: auth::settings_writer(),
            account_generation: 0,
            search_generation: 0,
            search_task: None,
            wave_exploration: settings.wave_exploration.clamp(0.0, 1.0),
            wave_error: None,
            wave_generation: 0,
            listening: Default::default(),
            wave_loading: false,
            is_wave_active: false,
            wave_refilling: false,
            wave_ended_at: None,
            home_loading: false,
            popular_loading: false,
            popular_timer: None,
            home_error: None,
            popular: Vec::new(),
            mixes: Vec::new(),
            search_loading: false,
            search_direct: false,
            search_error: None,
            recent_queries: initial_user_id.as_deref().map(storage::load_searches).unwrap_or_default(),
            search_owner: initial_user_id,
            show_queries: true,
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
            last_library_sync: None,
            library_issue: None,
            pending_likes: HashSet::new(),
            likes_revision: 0,
            lists_revision: 0,
            history_tracks: Vec::new(),
            history_cursor: None,
            history_loading: false,
            history_error: false,
            liked_tracks: Vec::new(),
            liked_ids: HashSet::new(),
            playlists: Vec::new(),
            selected_playlist: None,
            playlist_tracks: Vec::new(),
            playlist_item_ids: Vec::new(),
            playlist_loading: false,
            playlist_title_input,
            playlist_rename_input,
            renaming_playlist: false,
            playlist_mutating: false,
            library_notice: None,
            context_menu: None,
            context_menu_closing: false,
            playback_core: PlaybackCore::new(),
            queue: Vec::new(),
            original_queue: Vec::new(),
            current_index: None,
            is_playing: false,
            is_buffering: false,
            #[cfg(target_os = "macos")]
            sleep_timer: None,
            is_shuffled: false,
            repeat_mode: RepeatMode::Off,
            position_ms: 0,
            duration_ms: 0,
            volume: initial_vol,
            last_nonzero_volume: initial_nonzero_vol,
            current_norm_gain: 0.90,
            preferred_platform: settings.preferred_platform,
            smooth_transition: settings.smooth_transition,
            use_railway_server: settings.use_railway_server,
            last_startup_ms: None,
            cache_max_mb: settings.cache_max_mb,
            active_stream: None,
            stream_source_label: String::new(),
            loudness_map,
            cache_stats: (0, 0),
            yt_oauth_signed_in: vasyan_core::youtube_auth::is_signed_in_on_disk(),
            yt_oauth_loading: false,
            yt_oauth_device: None,
            yt_oauth_error: None,
            yt_oauth_gen: 0,
            yandex_token_input,
            yandex_connected,
            yandex_account_label,
            yandex_loading: false,
            yandex_status_message: None,
            lyrics_offsets: storage::load_lyrics_offsets(),
            lyrics_request_gen: 0,
            lyrics_duration_ms: 0,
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
            cover_start: 0,
            playlists_scroll: SmoothScroll::new(),
            playlist_tracks_scroll: SmoothScroll::new(),
            queue_scroll: SmoothScroll::new(),
            settings_scroll: SmoothScroll::new(),
            opaque_background,
            system_opaque,
            window_alpha: Spring1D::critically_damped(alpha, 0.22),
            reduced_motion: window.prefers_reduced_motion() || motion::system_reduced_motion(),
            ticker_wake: Arc::new(tokio::sync::Notify::new()),
            queue_spring: Spring1D::critically_damped(0.0, 0.26),
            context_menu_spring: Spring1D::critically_damped(0.0, 0.16),
            view_fade_spring: Spring1D::critically_damped(1.0, 0.22),
            play_ambient_spring: Spring1D::critically_damped(1.0, 0.34),
            current_view_key: ViewKey::Home,
            prev_view_key: None,
            prev_detail_entry: None,
            active_detail_snapshot: None,
            hover: HoverMap::new(),
            press: HoverMap::new(),
            pressed_key: None,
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
            seek_hover_ratio: None,
            dragging_vol: false,
            dragging_glass_slider: None,
            glass_params: gpui::liquid_glass_params(),
            glass_slider_bounds: std::array::from_fn(|_| Rc::new(Cell::new(None))),
            marquee_elapsed: 0.0,
            marquee_active: Rc::new(Cell::new(false)),
            marquee_metrics: Rc::new(RefCell::new(HashMap::new())),
            marquee_last_track_gen: 0,
            logo_base_rgba,
            logo_tint_rgb,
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
            lan_incoming: None,
            lan_outgoing: None,
            lan_pending_seek: None,
            lan_last_sent_sig: None,
            lan_last_sent_pos_ms: 0,
            lan_last_sent_at: Instant::now(),
            _subscriptions: vec![window_active_sub],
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

    pub(super) fn set_playback_state(&mut self, playing: bool, buffering: bool) {
        self.wave_ended_at = None;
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

    pub fn press_val(&self, key: u64) -> f32 {
        self.press.get(key)
    }

    pub fn set_pressed(&mut self, key: u64, cx: &mut Context<Self>) {
        self.pressed_key = Some(key);
        self.press.set(key, true, self.reduced_motion);
        self.wake_ticker();
        cx.notify();
    }

    fn has_active_animations(&self) -> bool {
        #[cfg(any(windows, target_os = "macos"))]
        if self.updates.spring.is_active() {
            return true;
        }
        let d_acc = (self.accent_rgb[0] - self.target_accent_rgb[0]).abs()
            + (self.accent_rgb[1] - self.target_accent_rgb[1]).abs()
            + (self.accent_rgb[2] - self.target_accent_rgb[2]).abs();
        d_acc > 0.002
            || self.marquee_active.get()
            || self.window_alpha.is_active()
            || self.queue_spring.is_active()
            || self.context_menu_spring.is_active()
            || self.view_fade_spring.is_active()
            || self.play_ambient_spring.is_active()
            || self.hover.is_active()
            || self.press.is_active()
            || self.home_scroll.is_animating()
            || self.search_scroll.is_animating()
            || self.library_scroll.is_animating()
            || self.playlists_scroll.is_animating()
            || self.playlist_tracks_scroll.is_animating()
            || self.queue_scroll.is_animating()
            || self.lyrics_scroll.is_animating()
            || self.settings_scroll.is_animating()
            || self.detail_scroll.is_animating()
    }

    /// Runs strictly at the monitor's native VSync refresh rate (60Hz / 144Hz / 180Hz / 240Hz)
    /// via `window.on_next_frame()`, consuming 0 frames when idle.
    fn step_frame_animations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.marquee_last_track_gen != self.track_anim_gen {
            self.marquee_last_track_gen = self.track_anim_gen;
            self.marquee_elapsed = 0.0;
            self.marquee_metrics.borrow_mut().clear();
        }
        let marquee_was_active = self.marquee_active.replace(false) && window.is_window_active();
        if !marquee_was_active && !self.has_active_animations() {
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
        if marquee_was_active && !self.reduced_motion {
            self.marquee_elapsed += dt;
        }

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

        let d_logo = (self.accent_rgb[0] - self.logo_tint_rgb[0]).abs()
            + (self.accent_rgb[1] - self.logo_tint_rgb[1]).abs()
            + (self.accent_rgb[2] - self.logo_tint_rgb[2]).abs();
        if d_logo > 0.015 || (d_acc <= 0.002 && d_logo > 0.0005) {
            if let Some(base) = self.logo_base_rgba.as_deref() {
                if let Some(next_logo) =
                    theme::tint_grayscale_render_image(base, 96, 96, self.accent_rgb)
                {
                    if let Some(old_logo) = self.logo_image.replace(next_logo) {
                        let _ = window.drop_image(old_logo);
                    }
                    self.logo_tint_rgb = self.accent_rgb;
                }
            }
        }

        self.window_alpha.step(dt, self.reduced_motion);
        // Critically damped overlay springs
        #[cfg(any(windows, target_os = "macos"))]
        if self.updates.spring.is_active() {
            self.updates.spring.step(dt, self.reduced_motion);
        }
        if self.queue_spring.is_active() {
            self.queue_spring.step(dt, self.reduced_motion);
        }
        if self.context_menu_spring.is_active() {
            self.context_menu_spring.step(dt, self.reduced_motion);
        }
        if self.context_menu_closing && !self.context_menu_spring.is_active() {
            self.context_menu = None;
            self.context_menu_closing = false;
        }
        if self.view_fade_spring.is_active() {
            self.view_fade_spring.step(dt, self.reduced_motion);
        }
        if !self.view_fade_spring.is_active() && self.prev_view_key.is_some() {
            self.prev_view_key = None;
            self.prev_detail_entry = None;
        }
        if self.play_ambient_spring.is_active() {
            self.play_ambient_spring.step(dt, self.reduced_motion);
        }

        // Smooth hover & press highlights across all interactive elements
        self.hover.step(dt, self.reduced_motion);
        self.press.step(dt, self.reduced_motion);

        // Native-refresh inertia scrolling
        self.home_scroll.tick(dt);
        self.search_scroll.tick(dt);
        self.library_scroll.tick(dt);
        self.playlists_scroll.tick(dt);
        self.playlist_tracks_scroll.tick(dt);
        self.queue_scroll.tick(dt);
        self.lyrics_scroll.tick(dt);
        self.settings_scroll.tick(dt);
        self.detail_scroll.tick(dt);

        if marquee_was_active || self.has_active_animations() {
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
                let Ok((playing, timed_words)) = this.read_with(cx, |app, _| {
                    let timed_words = app.now_playing_open && !app.mini_player_mode
                        && app.last_scrolled_lyric.and_then(|i| app.lyrics_lines.get(i))
                            .is_some_and(|line| !line.words.is_empty());
                    (app.is_playing && !app.is_buffering, timed_words)
                })
                else {
                    break;
                };

                if playing {
                    let notify = wake.clone();
                    runtime::run_tokio(async move {
                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_millis(if timed_words { 40 } else { 120 })) => {}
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
                            if let Some(event) = app.listening.progress(pos, false) {
                                app.send_listening_event(event);
                            }
                            changed = true;
                        }
                        if app.audio.take_finished() {
                            app.on_track_finished(cx);
                            changed = true;
                        } else if changed {
                            app.try_transition(cx);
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

    pub fn open_track_context_menu(
        &mut self,
        track: Track,
        position: gpui::Point<Pixels>,
        playlist_id: Option<String>,
        playlist_item_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.open_context_menu(ContextMenu::Track(TrackContextMenu {
            track,
            position,
            playlist_id,
            playlist_item_id,
            playlists_expanded: false,
        }), cx);
    }

    pub fn open_context_menu(&mut self, menu: ContextMenu, cx: &mut Context<Self>) {
        self.context_menu = Some(menu);
        self.context_menu_closing = false;
        if self.reduced_motion {
            self.context_menu_spring.snap(1.0);
        } else {
            self.context_menu_spring.snap(0.0);
            self.context_menu_spring.set_target(1.0, false);
        }
        self.wake_ticker();
        cx.notify();
    }

    pub fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.is_none() || self.context_menu_closing {
            return;
        }
        if self.reduced_motion {
            self.context_menu = None;
            self.context_menu_closing = false;
            self.context_menu_spring.snap(0.0);
        } else {
            self.context_menu_closing = true;
            self.context_menu_spring.set_target(0.0, false);
            self.wake_ticker();
        }
        cx.notify();
    }

    pub fn toggle_context_menu_playlists(&mut self, cx: &mut Context<Self>) {
        if let Some(ContextMenu::Track(menu)) = self.context_menu.as_mut() {
            menu.playlists_expanded = !menu.playlists_expanded;
            cx.notify();
        }
    }

    fn render_view_for_key(
        &self,
        key: &ViewKey,
        viewport_w: f32,
        is_prev: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        match key {
            ViewKey::Home => home::render(self, viewport_w, cx),
            ViewKey::Search => search_view::render(self, cx),
            ViewKey::Library => library_view::render(self, cx),
            ViewKey::Settings => settings::render(self, cx),
            ViewKey::NowPlaying => now_playing::render(self, viewport_w, window, cx),
            ViewKey::Detail(kind, _) => {
                let entry_opt = if is_prev {
                    self.prev_detail_entry.as_ref()
                } else {
                    self.detail_stack.last()
                };
                if let Some(entry) = entry_opt {
                    match kind {
                        DetailKind::Artist => artist::render(self, entry, cx),
                        DetailKind::Album | DetailKind::Mix => album::render(self, entry, cx),
                    }
                } else {
                    div().into_any_element()
                }
            }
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
        let target_ambient = if self.is_playing || self.current_track().is_none() {
            1.0
        } else {
            0.30
        };
        if (self.play_ambient_spring.target - target_ambient).abs() > 0.001 {
            self.play_ambient_spring
                .set_target(target_ambient, self.reduced_motion);
        }

        let desired_key = if self.now_playing_open && self.current_track().is_some() {
            ViewKey::NowPlaying
        } else if let Some(entry) = self.detail_stack.last() {
            ViewKey::Detail(entry.kind, entry.id.clone())
        } else {
            match self.page {
                Page::Home => ViewKey::Home,
                Page::Search => ViewKey::Search,
                Page::Library => ViewKey::Library,
                Page::Settings => ViewKey::Settings,
            }
        };
        if desired_key != self.current_view_key {
            self.prev_view_key = Some(self.current_view_key.clone());
            self.prev_detail_entry = self.active_detail_snapshot.take();
            self.current_view_key = desired_key.clone();
            if self.reduced_motion {
                self.view_fade_spring.snap(1.0);
                self.prev_view_key = None;
                self.prev_detail_entry = None;
            } else {
                self.view_fade_spring.snap(0.0);
                self.view_fade_spring.set_target(1.0, false);
            }
        }
        self.active_detail_snapshot = self.detail_stack.last().cloned();

        #[cfg(target_os = "macos")]
        if self.logged_in && !self.mini_player_mode && desired_key == ViewKey::Home {
            self.update_wave_art(window, cx);
        }
        self.step_frame_animations(window, cx);

        if self.logged_in && self.detail_stack.is_empty() && !self.now_playing_open {
            let (scroll, columns) = match self.page {
                Page::Home => (&self.home_scroll, if f32::from(window.viewport_size().width) >= 1040.0 { 2 } else { 1 }),
                Page::Search => (&self.search_scroll, 1),
                Page::Library if self.library_tab == LibraryTab::Playlists && self.selected_playlist.is_some() => (&self.playlist_tracks_scroll, 1),
                _ => (&self.library_scroll, 1),
            };
            let start = (scroll.first_track_row() * columns / 24 * 24).saturating_sub(24);
            if self.cover_start != start {
                self.cover_start = start;
                self.enqueue_missing_covers(cx);
            }
        }

        #[cfg(any(windows, target_os = "macos"))]
        let update_panel = crate::views::updates::panel(self, window, cx);
        #[cfg(not(any(windows, target_os = "macos")))]
        let update_panel: Option<AnyElement> = None;
        if !self.logged_in {
            let login = login::render(self, window, cx);
            return match update_panel {
                Some(panel) => div().size_full().relative().child(login).child(panel).into_any_element(),
                None => login,
            };
        }

        let viewport_size = window.viewport_size();
        let viewport_w = f32::from(viewport_size.width);
        let viewport_h = f32::from(viewport_size.height);
        let show_mini_player = self.mini_player_mode || viewport_w < 620.0 || viewport_h < 300.0;

        #[cfg(target_os = "macos")]
        if let Some(timer) = &mut self.sleep_timer {
            let visible = desired_key == ViewKey::Settings && !show_mini_player && window.is_window_active();
            timer.refresh_label(visible, cx);
        }

        let weak_for_drag = cx.entity().downgrade();
        let drag_capture_layer = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let weak_move = weak_for_drag.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, app_cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = weak_move.update(app_cx, |this, cx| {
                            this.handle_mouse_move(ev, window, cx);
                        });
                    }
                });
                let weak_up = weak_for_drag.clone();
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, app_cx| {
                    if phase == DispatchPhase::Capture && ev.button == MouseButton::Left {
                        let _ = weak_up.update(app_cx, |this, cx| {
                            this.handle_mouse_up(ev, window, cx);
                        });
                    }
                });
            },
        )
        .absolute()
        .w(px(0.0))
        .h(px(0.0));

        if show_mini_player {
            return div()
                .id("vasyan-mini-shell")
                .track_focus(&self.focus_handle)
                .on_key_down(cx.listener(Self::handle_key_down))
                .size_full()
                .relative()
                .child(drag_capture_layer)
                .child(mini_player::render(self, cx))
                .into_any_element();
        }

        // A paused seek, offset edit or late lyrics response also needs a fresh layout.
        if self.now_playing_open && !self.lyrics_lines.is_empty() {
            let active = now_playing::active_lyric_index(self);
            if active != self.last_scrolled_lyric
                && !self.lyrics_scroll.user_scrolled_recently(Duration::from_millis(3500))
            {
                self.prev_active_lyric = self.last_scrolled_lyric;
                self.last_scrolled_lyric = active;
                self.lyric_anim_gen = self.lyric_anim_gen.wrapping_add(1);
                let generation = self.lyric_anim_gen;
                let entity = cx.entity().downgrade();
                // Wait for the new font size and wrapped line heights to be laid out.
                window.on_next_frame(move |_, cx| {
                    let _ = entity.update(cx, |app, cx| {
                        if !app.now_playing_open || app.lyric_anim_gen != generation
                            || app.lyrics_scroll.user_scrolled_recently(Duration::from_millis(3500))
                        {
                            return;
                        }
                        if let Some(ix) = active {
                            app.lyrics_scroll.scroll_to_center_item(ix, app.reduced_motion);
                        } else {
                            app.lyrics_scroll.reset();
                        }
                        cx.notify();
                    });
                });
            }
        }

        let blurred_bg = self.current_blurred_cover();
        let ambient_p = self.play_ambient_spring.value.clamp(0.0, 1.0);
        let backdrop = theme::rgb_f32(
            theme::blend_rgb(theme::BASE_BG_RGB, self.backdrop_rgb, 0.55 * ambient_p),
            1.0,
        );
        let grad_stop = 0.38 + 0.34 * ambient_p;
        let blur_bg_opacity = 0.06 + 0.12 * ambient_p;

        let fade_p = if self.reduced_motion {
            1.0
        } else {
            self.view_fade_spring.value.clamp(0.0, 1.0)
        };
        let prev_el = if fade_p < 0.995 {
            self.prev_view_key.as_ref().map(|prev_key| {
                div()
                    .absolute()
                    .inset_0()
                    .pl(px(84.0))
                    .pr_5()
                    .py_3()
                    .opacity(1.0 - fade_p)
                    .child(self.render_view_for_key(prev_key, viewport_w, true, window, cx))
                    .into_any_element()
            })
        } else {
            None
        };
        let incoming_el = div()
            .absolute()
            .inset_0()
            .pl(px(84.0))
            .pr_5()
            .py_3()
            .opacity(fade_p)
            .child(self.render_view_for_key(&self.current_view_key, viewport_w, false, window, cx));

        let q = self.queue_spring.value.clamp(0.0, 1.0);
        let show_queue = q > 0.005;
        let q_right = if self.reduced_motion {
            8.0
        } else {
            8.0 - 340.0 * (1.0 - q)
        };

        let active_remote_for_render = self.active_lan_remote();

        div()
            .id("vasyan-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(drag_capture_layer)
            .size_full()
            .relative()
            .bg(linear_gradient(
                145.0,
                linear_color_stop(backdrop.opacity(self.window_alpha.value), 0.0),
                linear_color_stop(theme::base_bg().opacity(self.window_alpha.value), grad_stop),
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
                        .opacity(blur_bg_opacity),
                )
            })
            // Subtle contrast scrim so typography and icons stay crisp on bright/light covers
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(theme::hex_alpha(theme::BASE_BG_HEX, 0.28)),
            )
            // Foreground app chrome
            .child(
                div()
                    .relative()
                    .size_full()
                    .pb_3()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    // Top window drag & controls bar flush with y=0 for reliable drag & double-click maximize
                    .child(Titlebar::render(self, "titlebar-drag", window, cx))
                    // Full-bleed center workspace: content sits directly on the ambient canvas,
                    // while the Liquid Glass navigation pill floats cleanly on top at left
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .mx_3()
                            .relative()
                            .child(
                                div()
                                    .size_full()
                                    .relative()
                                    .overflow_hidden()
                                    .when_some(prev_el, |el, prev| el.child(prev))
                                    .child(incoming_el),
                            )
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
                                el.child(lan_banner::render(self, remote, cx))
                            })
                            // Bottom floating Liquid Glass player bar (floats above content so GPU backdrop_blur blurs scrolling items)
                            .child(
                                div()
                                    .absolute()
                                    .bottom(px(8.0))
                                    .left(px(8.0))
                                    .right(px(8.0))
                                    .child(player_bar::render(self, window, cx)),
                            ),
                    ),
            )
            .children(update_panel)
            .when_some(self.context_menu.as_ref(), |el, menu| {
                el.child(context_menu::render(self, menu, window, cx))
            })
            .into_any_element()
    }
}
