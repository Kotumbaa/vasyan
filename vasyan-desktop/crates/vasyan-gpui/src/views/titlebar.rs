//! Единая верхняя полоса безрамочного окна (`Titlebar`) с областью перетаскивания и кнопками управления.

use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme;
use crate::win32_window;
use gpui::{AnyElement, Context, MouseButton, SharedString, Window, WindowControlArea, div, prelude::*, px};

pub struct Titlebar;

impl Titlebar {
    pub fn render(
        app: &VasyanApp,
        drag_id: impl Into<SharedString>,
        window: &Window,
        cx: &Context<VasyanApp>,
    ) -> AnyElement {
        div()
            .w_full()
            .h(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .child(
                div()
                    .id(drag_id.into())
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
            .child(window_controls(app, window, cx))
            .into_any_element()
    }
}

fn window_controls(app: &VasyanApp, window: &Window, cx: &Context<VasyanApp>) -> AnyElement {
    let is_max = window.is_maximized();
    let is_fs = window.is_fullscreen();
    div()
        .flex()
        .items_center()
        .gap_1()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(app.logged_in, |el| {
            el.child(window_btn(
                app,
                "win-mini-player",
                icons::MINI_PLAYER,
                false,
                cx,
                cx.listener(|this, _, window, cx| {
                    this.toggle_mini_player(window, cx);
                }),
            ))
            .child(window_btn(
                app,
                "win-fullscreen",
                if is_fs {
                    icons::FULLSCREEN_EXIT
                } else {
                    icons::FULLSCREEN
                },
                false,
                cx,
                cx.listener(|this, _, window, cx| {
                    this.toggle_fullscreen(window, cx);
                }),
            ))
        })
        .child(window_btn(
            app,
            "win-min",
            icons::WIN_MIN,
            false,
            cx,
            |_, window, _| {
                window.minimize_window();
            },
        ))
        .child(window_btn(
            app,
            "win-max",
            if is_max {
                icons::WIN_RESTORE
            } else {
                icons::WIN_MAX
            },
            false,
            cx,
            |_, _, _| {
                win32_window::toggle_maximize();
            },
        ))
        .child(window_btn(
            app,
            "win-close",
            icons::WIN_CLOSE,
            true,
            cx,
            |_, window, _| {
                window.remove_window();
            },
        ))
        .into_any_element()
}

fn window_btn(
    app: &VasyanApp,
    id: &'static str,
    icon_path: &'static str,
    is_close: bool,
    cx: &Context<VasyanApp>,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let hk = motion::hover_key(id);
    let h = app.hover_val(hk);
    let bg = if is_close {
        theme::hex_alpha(0xD94848, 0.85 * h)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.12 * h)
    };
    let icon_color = if h > 0.35 {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    div()
        .id(id)
        .w(px(36.0))
        .h(px(28.0))
        .rounded_lg()
        .bg(bg)
        .active(|s| s.opacity(0.72))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(on_click)
        .child(icons::icon(icon_path, 14.0, icon_color))
}
