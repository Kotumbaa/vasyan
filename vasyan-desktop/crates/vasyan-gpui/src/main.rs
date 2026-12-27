#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod icons;
mod input;
mod motion;
mod playback;
mod runtime;
mod smooth_scroll;
mod theme;
mod views;
mod win32_window;

use gpui::{
    App, Application, Bounds, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, prelude::*, px, size,
};
use std::borrow::Cow;
use vasyan_core::logger;

#[cfg(target_os = "macos")]
gpui::actions!(vasyan, [Quit, Hide, Preferences, CheckUpdates, Minimize, FullScreen, MiniPlayer, Home, Search, Library, Queue]);

const GEIST_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/geist_regular.ttf");
const GEIST_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/geist_medium.ttf");
const GEIST_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/geist_semibold.ttf");
const GEIST_BOLD: &[u8] = include_bytes!("../../../assets/fonts/geist_bold.ttf");

const IBM_PLEX_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/ibm_plex_sans_regular.ttf");
const IBM_PLEX_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/ibm_plex_sans_medium.ttf");
const IBM_PLEX_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/ibm_plex_sans_semibold.ttf");
const IBM_PLEX_BOLD: &[u8] = include_bytes!("../../../assets/fonts/ibm_plex_sans_bold.ttf");

#[cfg(target_os = "macos")]
type MenuHandler = Box<dyn FnOnce(&mut app::VasyanApp, &mut gpui::Window, &mut gpui::Context<app::VasyanApp>)>;

fn main() {
    logger::log("gpui", "Starting vasyan-gpui");
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic payload".to_string()
        };
        logger::log("panic", format!("PANIC at {loc}: {msg}"));
    }));

    Application::new()
        .with_assets(icons::IconAssets)
        .run(|cx: &mut App| {
        #[cfg(target_os = "macos")]
        {
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.on_action(|_: &Hide, cx| cx.hide());
            cx.bind_keys([
                gpui::KeyBinding::new("cmd-1", Home, None),
                gpui::KeyBinding::new("cmd-2", Search, None),
                gpui::KeyBinding::new("cmd-3", Library, None),
                gpui::KeyBinding::new("cmd-4", Queue, None),
                gpui::KeyBinding::new("cmd-,", Preferences, None),
                gpui::KeyBinding::new("cmd-m", Minimize, None),
                gpui::KeyBinding::new("ctrl-cmd-f", FullScreen, None),
                gpui::KeyBinding::new("cmd-shift-m", MiniPlayer, None),
                gpui::KeyBinding::new("cmd-q", Quit, None),
                gpui::KeyBinding::new("cmd-h", Hide, None),
            ]);
            cx.set_menus(vec![gpui::Menu {
                name: "vasyan".into(),
                items: vec![
                    gpui::MenuItem::action("Настройки…", Preferences),
                    gpui::MenuItem::action("Проверить обновления…", CheckUpdates),
                    gpui::MenuItem::separator(),
                    gpui::MenuItem::action("Скрыть vasyan", Hide),
                    gpui::MenuItem::separator(),
                    gpui::MenuItem::action("Завершить vasyan", Quit),
                ],
            }, gpui::Menu {
                name: "Переход".into(),
                items: vec![
                    gpui::MenuItem::action("Главная", Home),
                    gpui::MenuItem::action("Поиск", Search),
                    gpui::MenuItem::action("Библиотека", Library),
                    gpui::MenuItem::action("Очередь", Queue),
                ],
            }, gpui::Menu {
                name: "Окно".into(),
                items: vec![
                    gpui::MenuItem::action("Свернуть", Minimize),
                    gpui::MenuItem::action("Мини-плеер", MiniPlayer),
                    gpui::MenuItem::action("Полноэкранный режим", FullScreen),
                ],
            }]);
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            }).detach();
        }
        let fonts = vec![
            Cow::Borrowed(GEIST_REGULAR),
            Cow::Borrowed(GEIST_MEDIUM),
            Cow::Borrowed(GEIST_SEMIBOLD),
            Cow::Borrowed(GEIST_BOLD),
            Cow::Borrowed(IBM_PLEX_REGULAR),
            Cow::Borrowed(IBM_PLEX_MEDIUM),
            Cow::Borrowed(IBM_PLEX_SEMIBOLD),
            Cow::Borrowed(IBM_PLEX_BOLD),
        ];
        if let Err(err) = cx.text_system().add_fonts(fonts) {
            logger::log("gpui", format!("Failed to register Geist / IBM Plex Sans fonts: {err}"));
        }

        let bounds = Bounds::centered(None, size(px(1220.0), px(780.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(360.0), px(168.0))),
            window_background: if cfg!(target_os = "macos") {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            },
            titlebar: Some(TitlebarOptions {
                title: Some("vasyan".into()),
                appears_transparent: true,
                traffic_light_position: cfg!(target_os = "macos")
                    .then(|| gpui::point(px(14.0), px(12.0))),
            }),
            ..Default::default()
        };

        let _handle = cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| app::VasyanApp::new(window, cx));
            #[cfg(any(windows, target_os = "macos"))]
            view.update(cx, |app, cx| app.check_updates(false, cx));
            view
        })
        .expect("failed to open vasyan-gpui window");

        #[cfg(target_os = "macos")]
        {
            // Global menu actions run while GPUI has borrowed the active window.
            // Defer handle access until it is back in the window table.
            let dispatch = move |cx: &mut App, action: MenuHandler| {
                cx.defer(move |cx| {
                    if let Err(err) = _handle.update(cx, action) {
                        logger::log("menu", format!("Window action failed: {err}"));
                    }
                });
            };
            cx.on_action(move |_: &Minimize, cx| {
                dispatch(cx, Box::new(|_, window, _| window.minimize_window()));
            });
            cx.on_action(move |_: &FullScreen, cx| {
                dispatch(cx, Box::new(app::VasyanApp::toggle_fullscreen));
            });
            cx.on_action(move |_: &MiniPlayer, cx| {
                dispatch(cx, Box::new(|app, window, cx| {
                    if app.logged_in { app.toggle_mini_player(window, cx); }
                }));
            });
            let navigate = move |cx: &mut App, page: Option<app::Page>| {
                dispatch(cx, Box::new(move |app, window, cx| {
                    if !app.logged_in { return; }
                    if app.mini_player_mode { app.toggle_mini_player(window, cx); }
                    if let Some(page) = page {
                        if app.queue_open { app.toggle_queue(cx); }
                        app.set_page(page, cx);
                    } else {
                        app.toggle_queue(cx);
                    }
                }));
            };
            cx.on_action(move |_: &Home, cx| navigate(cx, Some(app::Page::Home)));
            cx.on_action(move |_: &Search, cx| navigate(cx, Some(app::Page::Search)));
            cx.on_action(move |_: &Library, cx| navigate(cx, Some(app::Page::Library)));
            cx.on_action(move |_: &Queue, cx| navigate(cx, None));
            cx.on_action(move |_: &Preferences, cx| navigate(cx, Some(app::Page::Settings)));
            cx.on_action(move |_: &CheckUpdates, cx| {
                dispatch(cx, Box::new(|app, window, cx| {
                    if app.mini_player_mode { app.toggle_mini_player(window, cx); }
                    app.check_updates(true, cx);
                }));
            });
        }
        cx.activate(true);
        #[cfg(target_os = "macos")]
        if std::env::var_os("VASYAN_UPDATE_START").is_some() {
            println!("vasyan-window-ready");
        }
    });
}
