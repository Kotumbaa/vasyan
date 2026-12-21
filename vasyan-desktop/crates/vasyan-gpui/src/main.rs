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
gpui::actions!(vasyan, [Quit, Hide]);

const GEIST_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/geist_regular.ttf");
const GEIST_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/geist_medium.ttf");
const GEIST_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/geist_semibold.ttf");
const GEIST_BOLD: &[u8] = include_bytes!("../../../assets/fonts/geist_bold.ttf");

const IBM_PLEX_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/ibm_plex_sans_regular.ttf");
const IBM_PLEX_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/ibm_plex_sans_medium.ttf");
const IBM_PLEX_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/ibm_plex_sans_semibold.ttf");
const IBM_PLEX_BOLD: &[u8] = include_bytes!("../../../assets/fonts/ibm_plex_sans_bold.ttf");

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
                gpui::KeyBinding::new("cmd-q", Quit, None),
                gpui::KeyBinding::new("cmd-h", Hide, None),
            ]);
            cx.set_menus(vec![gpui::Menu {
                name: "vasyan".into(),
                items: vec![
                    gpui::MenuItem::action("Скрыть vasyan", Hide),
                    gpui::MenuItem::separator(),
                    gpui::MenuItem::action("Завершить vasyan", Quit),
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

        cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| app::VasyanApp::new(window, cx));
            #[cfg(windows)]
            view.update(cx, |app, cx| app.check_updates(false, cx));
            view
        })
        .expect("failed to open vasyan-gpui window");

        cx.activate(true);
    });
}
