use crate::app::{LibraryTab, Page, VasyanApp};
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use gpui::{
    AnyElement, BoxShadow, Context, Hsla, MouseButton, ObjectFit, SharedString, div, img,
    linear_color_stop, linear_gradient, point, prelude::*, px,
};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let blurred = app.current_blurred_cover();
    let queue_len = app.queue.len();

    let logo_hk = motion::hover_key("rail-logo");
    let logo_h = app.hover_val(logo_hk);

    let liked_hk = motion::hover_key("rail-liked");
    let liked_h = app.hover_val(liked_hk);
    let liked_active = app.page == Page::Library
        && app.library_tab == LibraryTab::Liked
        && !app.now_playing_open;

    // Collect hovered tooltip to render cleanly outside the clipped glass body
    let mut tooltip: Option<(f32, String, f32)> = None;
    let mut track_tip = |y: f32, label: String, h: f32| {
        if h > 0.04 && tooltip.as_ref().map(|t| h > t.2).unwrap_or(true) {
            tooltip = Some((y, label, h));
        }
    };

    // Vertical Y offsets inside the pill (used to align floating tooltip next to each icon)
    track_tip(14.0, "vasyan".to_string(), logo_h);
    track_tip(62.0, "Главная".to_string(), app.hover_val(motion::hover_key("nav-home")));
    track_tip(106.0, "Поиск".to_string(), app.hover_val(motion::hover_key("nav-search")));
    track_tip(150.0, "Медиатека".to_string(), app.hover_val(motion::hover_key("nav-library")));
    track_tip(
        194.0,
        if queue_len > 0 {
            format!("Очередь ({queue_len})")
        } else {
            "Очередь".to_string()
        },
        app.hover_val(motion::hover_key("nav-queue")),
    );
    track_tip(238.0, "Настройки".to_string(), app.hover_val(motion::hover_key("nav-settings")));
    track_tip(294.0, "Понравившиеся".to_string(), liked_h);

    let visible_playlists: Vec<_> = app.playlists.iter().take(4).cloned().collect();
    for (idx, pl) in visible_playlists.iter().enumerate() {
        let hk = motion::hover_key_indexed("rail-pl", idx);
        let h = app.hover_val(hk);
        track_tip(340.0 + (idx as f32) * 46.0, pl.title.clone(), h);
    }
    let logout_y = 344.0 + (visible_playlists.len() as f32) * 46.0;
    track_tip(logout_y, "Выйти".to_string(), app.hover_val(motion::hover_key("nav-logout")));

    let glass_top_rgb = theme::blend_rgb(
        theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.75),
        app.accent_rgb,
        0.14,
    );
    let glass_bottom_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.45);

    // Liquid Glass pill body
    let glass_pill = div()
        .w(px(56.0))
        .rounded(px(28.0))
        .relative()
        .overflow_hidden()
        .border_1()
        .border_color(theme::hex_alpha(0xFFFFFF, 0.16))
        .shadow(vec![
            BoxShadow {
                color: theme::hex_alpha(0x000000, 0.48),
                offset: point(px(0.0), px(14.0)),
                blur_radius: px(32.0),
                spread_radius: px(0.0),
            },
            BoxShadow {
                color: theme::hex_alpha(0x000000, 0.25),
                offset: point(px(0.0), px(2.0)),
                blur_radius: px(8.0),
                spread_radius: px(0.0),
            },
        ])
        // Layer 1: Frosted ambient backdrop refraction (blurred cover art inside glass)
        .when_some(blurred, |el, blur_img| {
            el.child(
                img(blur_img)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(28.0))
                    .object_fit(ObjectFit::Fill)
                    .opacity(0.42),
            )
        })
        // Layer 2: Tinted Liquid Glass gradient body adapting to cover art ambient colors
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(28.0))
                .bg(linear_gradient(
                    160.0,
                    linear_color_stop(theme::rgb_f32(glass_top_rgb, 0.72), 0.0),
                    linear_color_stop(theme::rgb_f32(glass_bottom_rgb, 0.82), 1.0),
                )),
        )
        // Layer 3: Top specular light-catch rim + soft bottom reflection
        // Height >= 2 * radius (56px) so GPUI clamp_radii_for_quad_size preserves the full 28px corner radius
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(56.0))
                .rounded_t(px(28.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.16), 0.0),
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.65),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(56.0))
                .rounded_b(px(28.0))
                .bg(linear_gradient(
                    0.0,
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.07), 0.0),
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.45),
                )),
        )
        // Layer 4: Foreground icons & mini covers (no text)
        .child(
            div()
                .relative()
                .w_full()
                .py_3()
                .flex()
                .flex_col()
                .items_center()
                .gap_1p5()
                // Brand logo
                .child(
                    div()
                        .id("rail-logo")
                        .w(px(38.0))
                        .h(px(38.0))
                        .mb_1()
                        .rounded_full()
                        .bg(theme::hex_alpha(0xFFFFFF, 0.10 * logo_h))
                        .active(|s| s.opacity(0.75))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(logo_hk, *hovered, window, cx);
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_page(Page::Home, cx);
                        }))
                        .when_some(app.logo_image.clone(), |el, logo| {
                            el.child(img(logo).w(px(30.0)).h(px(30.0)).rounded_lg())
                        }),
                )
                // Core nav icons
                .child(rail_icon(
                    app,
                    "nav-home",
                    icons::HOME,
                    20.0,
                    app.page == Page::Home && !app.now_playing_open,
                    accent,
                    false,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.set_page(Page::Home, cx);
                    }),
                ))
                .child(rail_icon(
                    app,
                    "nav-search",
                    icons::SEARCH,
                    20.0,
                    app.page == Page::Search && !app.now_playing_open,
                    accent,
                    false,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.set_page(Page::Search, cx);
                    }),
                ))
                .child(rail_icon(
                    app,
                    "nav-library",
                    icons::LIBRARY,
                    20.0,
                    app.page == Page::Library && !app.now_playing_open,
                    accent,
                    false,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.set_page(Page::Library, cx);
                    }),
                ))
                .child(rail_icon(
                    app,
                    "nav-queue",
                    icons::QUEUE,
                    20.0,
                    app.queue_open,
                    accent,
                    queue_len > 0,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_queue(cx);
                    }),
                ))
                .child(rail_icon(
                    app,
                    "nav-settings",
                    icons::SETTINGS,
                    19.0,
                    app.page == Page::Settings && !app.now_playing_open,
                    accent,
                    false,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.set_page(Page::Settings, cx);
                    }),
                ))
                // Subtle glass divider (like Electron SidebarLibrary)
                .child(
                    div()
                        .my_1()
                        .w(px(24.0))
                        .h(px(1.0))
                        .bg(theme::hex_alpha(0xFFFFFF, 0.14)),
                )
                // Quick access: Liked tracks tile (40x40)
                .child(
                    div()
                        .id("rail-liked")
                        .w(px(40.0))
                        .h(px(40.0))
                        .rounded(px(14.0))
                        .bg(linear_gradient(
                            135.0,
                            linear_color_stop(accent.opacity(0.65 + 0.25 * liked_h), 0.0),
                            linear_color_stop(theme::hex_alpha(0x2A3248, 0.85), 1.0),
                        ))
                        .when(liked_active, |el| {
                            el.border_1().border_color(theme::hex_alpha(0xFFFFFF, 0.45))
                        })
                        .active(|s| s.opacity(0.76))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(liked_hk, *hovered, window, cx);
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_liked_from_sidebar(cx);
                        }))
                        .child(icons::icon(icons::HEART_FILL, 18.0, theme::text_primary())),
                )
                // Quick access: up to 4 user playlists (40x40 mini covers)
                .children(visible_playlists.into_iter().enumerate().map(|(idx, pl)| {
                    let hk = motion::hover_key_indexed("rail-pl", idx);
                    let h = app.hover_val(hk);
                    let is_open = app.page == Page::Library
                        && app.library_tab == LibraryTab::Playlists
                        && !app.now_playing_open
                        && app
                            .selected_playlist
                            .as_ref()
                            .map(|s| s.id == pl.id)
                            .unwrap_or(false);
                    let cover = pl
                        .cover_urls
                        .first()
                        .and_then(|u| app.cover_for_url(u));
                    let pl_clone = pl.clone();

                    div()
                        .id(SharedString::from(format!("rail-pl-{idx}")))
                        .w(px(40.0))
                        .h(px(40.0))
                        .rounded(px(14.0))
                        .overflow_hidden()
                        .bg(theme::hex_alpha(0xFFFFFF, 0.07 + 0.08 * h))
                        .when(is_open, |el| {
                            el.border_1().border_color(accent.opacity(0.85))
                        })
                        .active(|s| s.opacity(0.76))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(hk, *hovered, window, cx);
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_playlist_from_sidebar(pl_clone.clone(), cx);
                        }))
                        .child(match cover {
                            Some(c) => img(c)
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .opacity(0.86 + 0.14 * h)
                                .into_any_element(),
                            None => icons::icon(
                                icons::MUSIC_NOTE,
                                17.0,
                                if is_open || h > 0.35 {
                                    theme::text_primary()
                                } else {
                                    theme::text_muted()
                                },
                            )
                            .into_any_element(),
                        })
                }))
                // Bottom subtle logout icon
                .child(
                    div()
                        .mt_1()
                        .child(rail_icon(
                            app,
                            "nav-logout",
                            icons::LOGOUT,
                            17.0,
                            false,
                            accent,
                            false,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.logout(cx);
                            }),
                        )),
                ),
        );

    // Outer non-clipped wrapper holds the Liquid Glass pill + floating 180Hz hover tooltip
    div()
        .relative()
        .font_family(FONT_FAMILY)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(glass_pill)
        .when_some(tooltip, |el, (y, label, h)| {
            el.child(
                div()
                    .absolute()
                    .left(px(66.0))
                    .top(px(y))
                    .px_3()
                    .py_1p5()
                    .rounded_full()
                    .bg(theme::hex_alpha(0x161A24, 0.92))
                    .border_1()
                    .border_color(theme::hex_alpha(0xFFFFFF, 0.16))
                    .shadow(vec![BoxShadow {
                        color: theme::hex_alpha(0x000000, 0.38),
                        offset: point(px(0.0), px(6.0)),
                        blur_radius: px(16.0),
                        spread_radius: px(0.0),
                    }])
                    .opacity(h)
                    .whitespace_nowrap()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme::text_primary())
                    .child(SharedString::from(label)),
            )
        })
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn rail_icon(
    app: &VasyanApp,
    id: &'static str,
    icon_path: &'static str,
    icon_size: f32,
    active: bool,
    accent: Hsla,
    show_badge_dot: bool,
    cx: &Context<VasyanApp>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let hk = motion::hover_key(id);
    let h = app.hover_val(hk);
    let bg = if active {
        accent.opacity(0.26 + 0.08 * h)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.12 * h)
    };

    div()
        .id(id)
        .w(px(38.0))
        .h(px(38.0))
        .rounded_full()
        .relative()
        .bg(bg)
        .when(active, |el| {
            el.border_1().border_color(theme::hex_alpha(0xFFFFFF, 0.18))
        })
        .active(|s| s.opacity(0.74))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(on_click)
        .child(icons::icon(
            icon_path,
            icon_size,
            if active {
                theme::text_primary()
            } else if h > 0.3 {
                theme::text_primary()
            } else {
                theme::text_secondary()
            },
        ))
        .when(show_badge_dot, |el| {
            el.child(
                div()
                    .absolute()
                    .top(px(7.0))
                    .right(px(7.0))
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded_full()
                    .bg(accent),
            )
        })
        .into_any_element()
}
