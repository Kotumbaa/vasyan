use crate::app::{Page, VasyanApp};
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use gpui::{AnyElement, Context, Hsla, SharedString, div, img, prelude::*, px};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let queue_len = app.queue.len();

    div()
        .w(px(184.0))
        .h_full()
        .flex_none()
        .rounded_2xl()
        .bg(theme::surface_glass(0.72))
        .p_2p5()
        .flex()
        .flex_col()
        .justify_between()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .when_some(app.logo_image.clone(), |el, logo| {
                            el.child(img(logo).w(px(28.0)).h(px(28.0)).rounded_lg())
                        })
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("vasyan"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(nav_item(
                            app,
                            "nav-home",
                            "Главная",
                            icons::HOME,
                            app.page == Page::Home && !app.now_playing_open,
                            accent,
                            None,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.set_page(Page::Home, cx);
                            }),
                        ))
                        .child(nav_item(
                            app,
                            "nav-search",
                            "Поиск",
                            icons::SEARCH,
                            app.page == Page::Search && !app.now_playing_open,
                            accent,
                            None,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.set_page(Page::Search, cx);
                            }),
                        ))
                        .child(nav_item(
                            app,
                            "nav-library",
                            "Медиатека",
                            icons::LIBRARY,
                            app.page == Page::Library && !app.now_playing_open,
                            accent,
                            None,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.set_page(Page::Library, cx);
                            }),
                        ))
                        .child(nav_item(
                            app,
                            "nav-queue",
                            "Очередь",
                            icons::QUEUE,
                            app.queue_open,
                            accent,
                            if queue_len > 0 {
                                Some(queue_len.to_string())
                            } else {
                                None
                            },
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.toggle_queue(cx);
                            }),
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(nav_item(
                    app,
                    "nav-settings",
                    "Настройки",
                    icons::SETTINGS,
                    app.page == Page::Settings && !app.now_playing_open,
                    accent,
                    None,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.set_page(Page::Settings, cx);
                    }),
                ))
                .child(nav_item(
                    app,
                    "nav-logout",
                    "Выйти",
                    icons::LOGOUT,
                    false,
                    accent,
                    None,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.logout(cx);
                    }),
                )),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn nav_item(
    app: &VasyanApp,
    id: &'static str,
    label: &'static str,
    icon_path: &'static str,
    active: bool,
    accent: Hsla,
    badge: Option<String>,
    cx: &Context<VasyanApp>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let hk = motion::hover_key(id);
    let h = app.hover_val(hk);
    let bg = if active {
        accent.opacity(0.22 + 0.08 * h)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.08 * h)
    };

    div()
        .id(id)
        .w_full()
        .h(px(38.0))
        .px_3()
        .rounded_xl()
        .bg(bg)
        .active(|s| s.opacity(0.78))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(on_click)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .child(icons::icon(
                    icon_path,
                    16.0,
                    if active {
                        accent
                    } else if h > 0.35 {
                        theme::text_primary()
                    } else {
                        theme::text_secondary()
                    },
                ))
                .child(
                    div()
                        .text_sm()
                        .font_weight(if active {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(if active || h > 0.45 {
                            theme::text_primary()
                        } else {
                            theme::text_secondary()
                        })
                        .child(label),
                ),
        )
        .when_some(badge, |el, b| {
            el.child(
                div()
                    .px_2()
                    .py(px(2.0))
                    .rounded_full()
                    .bg(theme::surface_elevated(0.85))
                    .text_xs()
                    .text_color(theme::text_secondary())
                    .child(SharedString::from(b)),
            )
        })
        .into_any_element()
}
