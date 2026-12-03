#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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

const FONT_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/sf_pro_regular.ttf");
const FONT_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/sf_pro_medium.ttf");
const FONT_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/sf_pro_semibold.ttf");
const FONT_BOLD: &[u8] = include_bytes!("../../../assets/fonts/sf_pro_bold.ttf");

fn main() {
    logger::log("gpui", "Starting vasyan-gpui");

    Application::new()
        .with_assets(icons::IconAssets)
        .run(|cx: &mut App| {
        let fonts = vec![
            Cow::Borrowed(FONT_REGULAR),
            Cow::Borrowed(FONT_MEDIUM),
            Cow::Borrowed(FONT_SEMIBOLD),
            Cow::Borrowed(FONT_BOLD),
        ];
        if let Err(err) = cx.text_system().add_fonts(fonts) {
            logger::log("gpui", format!("Failed to register SF Pro fonts: {err}"));
        }

        let bounds = Bounds::centered(None, size(px(1220.0), px(780.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(900.0), px(600.0))),
            window_background: WindowBackgroundAppearance::Opaque,
            titlebar: Some(TitlebarOptions {
                title: Some("vasyan".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            ..Default::default()
        };

        cx.open_window(options, |window, cx| {
            cx.new(|cx| app::VasyanApp::new(window, cx))
        })
        .expect("failed to open vasyan-gpui window");

        cx.activate(true);
    });
}
