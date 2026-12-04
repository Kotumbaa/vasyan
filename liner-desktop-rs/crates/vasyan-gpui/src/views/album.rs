use crate::app::{DetailPageEntry, VasyanApp};
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components::{self, TrackClickAction};
use gpui::{AnyElement, BoxShadow, Context, SharedString, div, point, prelude::*, px};
use vasyan_core::models::AlbumDetails;

pub fn render(app: &VasyanApp, entry: &DetailPageEntry, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let back_hk = motion::hover_key("album-back-btn");
    let back_h = app.hover_val(back_hk);

    let header = div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .id("album-back-btn")
                .px_3p5()
                .h(px(34.0))
                .rounded_full()
                .bg(theme::hex_alpha(0xFFFFFF, 0.08 + 0.09 * back_h))
                .active(|s| s.opacity(0.78))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .gap_1()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme::text_primary())
                .on_hover(cx.listener(move |this, hovered, window, cx| {
                    this.set_hover(back_hk, *hovered, window, cx);
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.navigate_detail_back(cx);
                }))
                .child(icons::icon(icons::CHEVRON_LEFT, 14.0, theme::text_primary()))
                .child("Назад"),
        )
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme::text_secondary())
                .child("Альбом"),
        );

    let content: AnyElement = if entry.loading && entry.album.is_none() {
        div()
            .w_full()
            .py_12()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(theme::text_secondary())
            .child(if entry.title_hint.is_empty() {
                "Загрузка альбома...".to_string()
            } else {
                format!("Загрузка «{}»...", entry.title_hint)
            })
            .into_any_element()
    } else if let Some(err) = &entry.error {
        div()
            .w_full()
            .p_5()
            .rounded_2xl()
            .bg(theme::hex_alpha(0xE05252, 0.14))
            .text_sm()
            .text_color(theme::hex_alpha(0xFFB0B0, 1.0))
            .child(err.clone())
            .into_any_element()
    } else if let Some(album) = &entry.album {
        render_loaded_album(app, album, accent, cx)
    } else {
        div()
            .py_8()
            .text_sm()
            .text_color(theme::text_muted())
            .child("Альбом не найден")
            .into_any_element()
    };

    div()
        .id("album-scroll")
        .track_scroll(&app.detail_scroll.handle)
        .on_scroll_wheel(cx.listener(|this, ev, _, cx| {
            cx.stop_propagation();
            this.detail_scroll.on_wheel(ev, this.reduced_motion);
            cx.notify();
        }))
        .size_full()
        .overflow_y_scroll()
        .pr_2()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .w_full()
                .max_w(px(1200.0))
                .mx_auto()
                .flex()
                .flex_col()
                .gap_5()
                .pb(px(116.0))
                .child(header)
                .child(content),
        )
        .into_any_element()
}

fn format_total_duration(ms: u64) -> String {
    let total_mins = ms / 60_000;
    let secs = (ms % 60_000) / 1_000;
    if total_mins >= 60 {
        let hrs = total_mins / 60;
        let mins = total_mins % 60;
        format!("{hrs} ч {mins} мин")
    } else if total_mins > 0 {
        format!("{total_mins} мин {secs:02} сек")
    } else {
        format!("{secs} сек")
    }
}

fn render_loaded_album(
    app: &VasyanApp,
    album: &AlbumDetails,
    accent: gpui::Hsla,
    cx: &Context<VasyanApp>,
) -> AnyElement {
    let cover = album
        .cover
        .as_ref()
        .and_then(|c| c.url.as_deref())
        .and_then(|u| app.cover_for_url(u));

    let play_hk = motion::hover_key("album-play-btn");
    let play_h = app.hover_val(play_hk);
    let shuf_hk = motion::hover_key("album-shuffle-btn");
    let shuf_h = app.hover_val(shuf_hk);

    let mut meta_parts: Vec<String> = Vec::new();
    if let Some(year) = album.year {
        if year > 0 {
            meta_parts.push(year.to_string());
        }
    }
    let count = album
        .track_count
        .filter(|&c| c > 0)
        .unwrap_or(album.tracks.len());
    if count > 0 {
        meta_parts.push(format!("{count} треков"));
    }
    let total_ms = album.total_duration_ms();
    if total_ms > 0 {
        meta_parts.push(format_total_duration(total_ms));
    }
    let meta_text = meta_parts.join(" · ");

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_6()
        .child(
            div()
                .w_full()
                .p_6()
                .rounded_2xl()
                .bg(theme::hex_alpha(0xFFFFFF, 0.04))
                .flex()
                .items_center()
                .gap_6()
                .child(
                    div()
                        .w(px(176.0))
                        .h(px(176.0))
                        .flex_none()
                        .rounded(px(18.0))
                        .shadow(vec![BoxShadow {
                            color: theme::hex_alpha(0x000000, 0.45),
                            offset: point(px(0.0), px(14.0)),
                            blur_radius: px(32.0),
                            spread_radius: px(0.0),
                        }])
                        .child(components::render_cover(cover, 176.0, 18.0)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::text_muted())
                                .child("АЛЬБОМ"),
                        )
                        .child(
                            div()
                                .text_3xl()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child(album.title.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .children(album.artists.iter().enumerate().map(|(idx, artist)| {
                                    let a_id = artist.id.clone();
                                    let a_name = artist.name.clone();
                                    let hk = motion::hover_key_indexed("album-artist", idx);
                                    let h = app.hover_val(hk);
                                    div()
                                        .id(SharedString::from(format!("album-artist-{idx}")))
                                        .px_2p5()
                                        .py_1()
                                        .rounded_full()
                                        .bg(theme::hex_alpha(0xFFFFFF, 0.06 + 0.09 * h))
                                        .cursor_pointer()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme::text_primary())
                                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                                            this.set_hover(hk, *hovered, window, cx);
                                        }))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_artist_for_ref(
                                                a_id.clone(),
                                                a_name.clone(),
                                                cx,
                                            );
                                        }))
                                        .child(artist.name.clone())
                                }))
                                .when(album.artists.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_sm()
                                            .text_color(theme::text_secondary())
                                            .child(album.artist_names()),
                                    )
                                }),
                        )
                        .when(!meta_text.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_secondary())
                                    .child(meta_text),
                            )
                        })
                        .when(!album.tracks.is_empty(), |el| {
                            el.child(
                                div()
                                    .mt_2()
                                    .flex()
                                    .items_center()
                                    .gap_2p5()
                                    .child(
                                        div()
                                            .id("album-play-all")
                                            .px_5()
                                            .h(px(38.0))
                                            .rounded_full()
                                            .bg(accent.opacity(0.90 + 0.10 * play_h))
                                            .active(|s| s.opacity(0.80))
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .gap_2()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme::base_bg())
                                            .on_hover(cx.listener(
                                                move |this, hovered, window, cx| {
                                                    this.set_hover(play_hk, *hovered, window, cx);
                                                },
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.play_detail_collection(false, cx);
                                            }))
                                            .child(icons::icon(icons::PLAY, 14.0, theme::base_bg()))
                                            .child("Слушать"),
                                    )
                                    .child(
                                        div()
                                            .id("album-shuffle-play")
                                            .px_4()
                                            .h(px(38.0))
                                            .rounded_full()
                                            .bg(theme::hex_alpha(0xFFFFFF, 0.08 + 0.09 * shuf_h))
                                            .active(|s| s.opacity(0.78))
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .gap_2()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(theme::text_primary())
                                            .on_hover(cx.listener(
                                                move |this, hovered, window, cx| {
                                                    this.set_hover(shuf_hk, *hovered, window, cx);
                                                },
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.play_detail_collection(true, cx);
                                            }))
                                            .child(icons::icon(
                                                icons::SHUFFLE,
                                                14.0,
                                                theme::text_primary(),
                                            ))
                                            .child("Перемешать"),
                                    ),
                            )
                        }),
                ),
        )
        .when(album.tracks.is_empty(), |el| {
            el.child(
                div()
                    .text_sm()
                    .text_color(theme::text_muted())
                    .child("В альбоме нет доступных треков"),
            )
        })
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .children(album.tracks.iter().enumerate().map(|(idx, track)| {
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(28.0))
                                .flex_none()
                                .text_right()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child(format!("{}", idx + 1)),
                        )
                        .child(
                            div().flex_1().min_w_0().child(components::render_track_row(
                                app,
                                track,
                                format!("album-track-{idx}"),
                                TrackClickAction::PlayDetail(idx),
                                accent,
                                cx,
                            )),
                        )
                })),
        )
        .into_any_element()
}
