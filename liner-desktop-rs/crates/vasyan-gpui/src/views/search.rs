use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components::{self, TrackClickAction};
use gpui::{
    AnyElement, BoxShadow, Context, SharedString, div, linear_color_stop, linear_gradient, point,
    prelude::*, px,
};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let btn_hk = motion::hover_key("search-submit-btn");
    let btn_h = app.hover_val(btn_hk);

    let search_tint_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.54);
    let search_top_rgb = theme::blend_rgb(search_tint_rgb, app.accent_rgb, 0.12);
    let search_bottom_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.38);

    div()
        .size_full()
        .max_w(px(1160.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap_4()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .w_full()
                .h(px(52.0))
                .rounded(px(26.0))
                .relative()
                .overflow_hidden()
                .border_1()
                .border_color(theme::hex_alpha(0xFFFFFF, 0.15))
                .shadow(vec![BoxShadow {
                    color: theme::hex_alpha(0x000000, 0.32),
                    offset: point(px(0.0), px(8.0)),
                    blur_radius: px(22.0),
                    spread_radius: px(0.0),
                }])
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(26.0))
                        .bg(gpui::backdrop_blur(theme::rgb_f32(search_tint_rgb, 0.34), 26.0)),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(26.0))
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(theme::rgb_f32(search_top_rgb, 0.18), 0.0),
                            linear_color_stop(theme::rgb_f32(search_bottom_rgb, 0.30), 1.0),
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(52.0))
                        .rounded(px(26.0))
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.10), 0.0),
                            linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.45),
                        )),
                )
                .child(
                    div()
                        .relative()
                        .size_full()
                        .pl_4()
                        .pr_2()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(icons::icon(icons::SEARCH, 16.0, theme::text_muted()))
                        .child(div().flex_1().child(app.search_input.clone()))
                        .child(
                            div()
                                .id("search-submit-btn")
                                .px_5()
                                .h(px(36.0))
                                .rounded_full()
                                .bg(accent.opacity(0.24 + 0.16 * btn_h))
                                .active(|s| s.opacity(0.78))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::text_primary())
                                .on_hover(cx.listener(move |this, hovered, window, cx| {
                                    this.set_hover(btn_hk, *hovered, window, cx);
                                }))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.submit_search(cx);
                                }))
                                .child("Найти"),
                        ),
                ),
        )
        .child(
            div()
                .id("search-scroll")
                .track_scroll(&app.search_scroll.handle)
                .on_scroll_wheel(cx.listener(|this, ev, _, cx| {
                    cx.stop_propagation();
                    this.search_scroll.on_wheel(ev, this.reduced_motion);
                    cx.notify();
                }))
                .flex_1()
                .w_full()
                .overflow_y_scroll()
                .pr_2()
                .pb(px(112.0))
                .flex()
                .flex_col()
                .gap_1()
                .when(app.search_loading, |el| {
                    el.child(
                        div()
                            .py_6()
                            .text_sm()
                            .text_color(theme::text_secondary())
                            .child("Поиск треков..."),
                    )
                })
                .when_some(app.search_error.as_ref(), |el, err| {
                    el.child(
                        div()
                            .px_3()
                            .py_2()
                            .rounded_xl()
                            .bg(theme::hex_alpha(0xE05252, 0.16))
                            .text_xs()
                            .text_color(theme::hex_alpha(0xFF9A9A, 1.0))
                            .child(err.clone()),
                    )
                })
                .when(
                    !app.search_loading
                        && app.search_results.is_empty()
                        && app.search_artists.is_empty()
                        && app.search_albums.is_empty()
                        && app.search_error.is_none(),
                    |el| {
                        el.child(
                            div()
                                .py_8()
                                .text_sm()
                                .text_color(theme::text_muted())
                                .child("Введите название трека, альбома или артиста и нажмите Enter"),
                        )
                    },
                )
                .when(!app.search_artists.is_empty(), |el| {
                    el.child(
                        div()
                            .mb_3()
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme::text_primary())
                                    .child("Исполнители"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_3()
                                    .children(app.search_artists.iter().enumerate().map(|(idx, artist)| {
                                        let aid = artist.id.clone();
                                        let name = artist.name.clone();
                                        let cover_url =
                                            artist.cover.as_ref().and_then(|c| c.url.clone());
                                        let cover = cover_url
                                            .as_deref()
                                            .and_then(|u| app.cover_for_url(u));
                                        let hk = motion::hover_key_indexed("search-artist", idx);
                                        let h = app.hover_val(hk);
                                        let name_click = name.clone();
                                        div()
                                            .id(SharedString::from(format!("search-artist-{idx}")))
                                            .w(px(142.0))
                                            .p_2p5()
                                            .rounded_2xl()
                                            .bg(theme::hex_alpha(0xFFFFFF, 0.03 + 0.07 * h))
                                            .active(|s| s.opacity(0.84))
                                            .cursor_pointer()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .gap_2()
                                            .on_hover(cx.listener(
                                                move |this, hovered, window, cx| {
                                                    this.set_hover(hk, *hovered, window, cx);
                                                },
                                            ))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_artist_by_id(
                                                    aid.clone(),
                                                    name_click.clone(),
                                                    cover_url.clone(),
                                                    cx,
                                                );
                                            }))
                                            .child(components::render_cover(cover, 108.0, 54.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .text_center()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme::text_primary())
                                                    .line_clamp(1)
                                                    .child(name),
                                            )
                                    })),
                            ),
                    )
                })
                .when(!app.search_albums.is_empty(), |el| {
                    el.child(
                        div()
                            .mb_3()
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme::text_primary())
                                    .child("Альбомы"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_3()
                                    .children(app.search_albums.iter().enumerate().map(|(idx, album)| {
                                        let al_id = album.id.clone();
                                        let title = album.title.clone();
                                        let cover_url =
                                            album.cover.as_ref().and_then(|c| c.url.clone());
                                        let cover = cover_url
                                            .as_deref()
                                            .and_then(|u| app.cover_for_url(u));
                                        let sub = match album.year {
                                            Some(y) if y > 0 => {
                                                format!("{} · {}", album.artist_names(), y)
                                            }
                                            _ => album.artist_names(),
                                        };
                                        let hk = motion::hover_key_indexed("search-album", idx);
                                        let h = app.hover_val(hk);
                                        let title_click = title.clone();
                                        div()
                                            .id(SharedString::from(format!("search-album-{idx}")))
                                            .w(px(156.0))
                                            .p_2p5()
                                            .rounded_2xl()
                                            .bg(theme::hex_alpha(0xFFFFFF, 0.03 + 0.07 * h))
                                            .active(|s| s.opacity(0.84))
                                            .cursor_pointer()
                                            .flex()
                                            .flex_col()
                                            .gap_2()
                                            .on_hover(cx.listener(
                                                move |this, hovered, window, cx| {
                                                    this.set_hover(hk, *hovered, window, cx);
                                                },
                                            ))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_album_by_id(
                                                    al_id.clone(),
                                                    title_click.clone(),
                                                    cover_url.clone(),
                                                    cx,
                                                );
                                            }))
                                            .child(components::render_cover(cover, 136.0, 12.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(theme::text_primary())
                                                            .line_clamp(1)
                                                            .child(title),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(theme::text_muted())
                                                            .line_clamp(1)
                                                            .child(sub),
                                                    ),
                                            )
                                    })),
                            ),
                    )
                })
                .when(
                    !app.search_results.is_empty()
                        && (!app.search_artists.is_empty() || !app.search_albums.is_empty()),
                    |el| {
                        el.child(
                            div()
                                .mb_1()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("Треки"),
                        )
                    },
                )
                .children(app.search_results.iter().enumerate().map(|(idx, track)| {
                    components::render_track_row(
                        app,
                        track,
                        format!("search-{idx}"),
                        TrackClickAction::PlaySearch(idx),
                        accent,
                        cx,
                    )
                })),
        )
        .into_any_element()
}
