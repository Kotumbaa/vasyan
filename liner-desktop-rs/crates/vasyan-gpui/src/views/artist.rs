use crate::app::{DetailPageEntry, VasyanApp};
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components::{self, TrackClickAction};
use gpui::{AnyElement, BoxShadow, Context, SharedString, div, point, prelude::*, px};
use vasyan_core::models::ArtistDetails;

pub fn render(app: &VasyanApp, entry: &DetailPageEntry, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let back_hk = motion::hover_key("artist-back-btn");
    let back_h = app.hover_val(back_hk);

    let header = div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .id("artist-back-btn")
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
                .child("Исполнитель"),
        );

    let content: AnyElement = if entry.loading && entry.artist.is_none() {
        div()
            .w_full()
            .py_12()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(theme::text_secondary())
            .child(if entry.title_hint.is_empty() {
                "Загрузка страницы исполнителя...".to_string()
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
    } else if let Some(artist) = &entry.artist {
        render_loaded_artist(app, artist, entry.show_all_tracks, entry.bio_expanded, accent, cx)
    } else {
        div()
            .py_8()
            .text_sm()
            .text_color(theme::text_muted())
            .child("Исполнитель не найден")
            .into_any_element()
    };

    div()
        .id("artist-scroll")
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

fn format_followers(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M подписчиков", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K подписчиков", count as f64 / 1_000.0)
    } else {
        format!("{count} подписчиков")
    }
}

fn render_loaded_artist(
    app: &VasyanApp,
    artist: &ArtistDetails,
    show_all_tracks: bool,
    bio_expanded: bool,
    accent: gpui::Hsla,
    cx: &Context<VasyanApp>,
) -> AnyElement {
    let cover = artist
        .cover
        .as_ref()
        .and_then(|c| c.url.as_deref())
        .and_then(|u| app.cover_for_url(u));

    let play_hk = motion::hover_key("artist-play-btn");
    let play_h = app.hover_val(play_hk);
    let shuf_hk = motion::hover_key("artist-shuffle-btn");
    let shuf_h = app.hover_val(shuf_hk);
    let show_all_hk = motion::hover_key("artist-show-all-btn");
    let show_all_h = app.hover_val(show_all_hk);
    let bio_hk = motion::hover_key("artist-bio-btn");
    let bio_h = app.hover_val(bio_hk);

    let mut meta_parts: Vec<String> = Vec::new();
    if let Some(listeners) = &artist.monthly_listeners {
        if !listeners.trim().is_empty() {
            meta_parts.push(listeners.trim().to_string());
        }
    }
    if let Some(followers) = artist.followers {
        if followers > 0 {
            meta_parts.push(format_followers(followers));
        }
    }
    if !artist.tracks.is_empty() {
        meta_parts.push(format!("{} треков", artist.tracks.len()));
    }
    let meta_text = meta_parts.join(" · ");

    let bio_text = artist
        .bio
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let visible_tracks = if show_all_tracks || artist.tracks.len() <= 5 {
        &artist.tracks[..]
    } else {
        &artist.tracks[..5]
    };

    let has_tracks = !artist.tracks.is_empty();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_7()
        .child(
            div()
                .w_full()
                .px_6()
                .py_7()
                .rounded_2xl()
                .bg(theme::hex_alpha(0xFFFFFF, 0.04))
                .flex()
                .flex_col()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .w(px(180.0))
                        .h(px(180.0))
                        .flex_none()
                        .rounded(px(90.0))
                        .shadow(vec![BoxShadow {
                            color: theme::hex_alpha(0x000000, 0.45),
                            offset: point(px(0.0), px(14.0)),
                            blur_radius: px(34.0),
                            spread_radius: px(0.0),
                        }])
                        .child(components::render_cover(cover, 180.0, 90.0)),
                )
                .child(
                    div()
                        .w_full()
                        .max_w(px(680.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_3xl()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme::text_primary())
                                        .child(artist.name.clone()),
                                )
                                .when(artist.verified, |el| {
                                    el.child(
                                        div()
                                            .w(px(22.0))
                                            .h(px(22.0))
                                            .relative()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(icons::icon(
                                                icons::VERIFIED_SEAL,
                                                22.0,
                                                theme::hex_alpha(0x1D9BF0, 1.0),
                                            ))
                                            .child(
                                                div()
                                                    .absolute()
                                                    .inset_0()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(icons::icon(
                                                        icons::CHECK,
                                                        13.0,
                                                        theme::hex_alpha(0xFFFFFF, 1.0),
                                                    )),
                                            ),
                                    )
                                }),
                        )
                        .when(!meta_text.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_sm()
                                    .text_color(theme::text_secondary())
                                    .child(meta_text),
                            )
                        })
                        .when_some(bio_text, |el, bio| {
                            let is_long = bio.chars().count() > 160;
                            let preview = if !bio_expanded && is_long {
                                let short: String = bio.chars().take(157).collect();
                                format!("{short}...")
                            } else {
                                bio
                            };
                            el.child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_center()
                                            .text_xs()
                                            .text_color(theme::text_muted())
                                            .child(preview),
                                    )
                                    .when(is_long, |b| {
                                        b.child(
                                            div()
                                                .id("artist-bio-toggle")
                                                .cursor_pointer()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme::hex_alpha(
                                                    0xFFFFFF,
                                                    0.65 + 0.30 * bio_h,
                                                ))
                                                .on_hover(cx.listener(
                                                    move |this, hovered, window, cx| {
                                                        this.set_hover(bio_hk, *hovered, window, cx);
                                                    },
                                                ))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_detail_bio(cx);
                                                }))
                                                .child(if bio_expanded {
                                                    "Свернуть"
                                                } else {
                                                    "Читать полностью"
                                                }),
                                        )
                                    }),
                            )
                        })
                        .when(has_tracks, |el| {
                            el.child(
                                div()
                                    .mt_2()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .gap_2p5()
                                    .child(
                                        div()
                                            .id("artist-play-all")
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
                                            .id("artist-shuffle-play")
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
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("Популярные треки"),
                        )
                        .when(artist.tracks.len() > 5, |el| {
                            el.child(
                                div()
                                    .id("artist-show-all")
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .bg(theme::hex_alpha(0xFFFFFF, 0.06 + 0.08 * show_all_h))
                                    .cursor_pointer()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme::text_secondary())
                                    .on_hover(cx.listener(move |this, hovered, window, cx| {
                                        this.set_hover(show_all_hk, *hovered, window, cx);
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_detail_show_all_tracks(cx);
                                    }))
                                    .child(if show_all_tracks {
                                        "Свернуть"
                                    } else {
                                        "Показать все"
                                    }),
                            )
                        }),
                )
                .when(artist.tracks.is_empty(), |el| {
                    el.child(
                        div()
                            .text_sm()
                            .text_color(theme::text_muted())
                            .child("Популярные треки не найдены"),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(visible_tracks.iter().enumerate().map(|(idx, track)| {
                            components::render_track_row(
                                app,
                                track,
                                format!("artist-track-{idx}"),
                                TrackClickAction::PlayDetail(idx),
                                accent,
                                cx,
                            )
                        })),
                ),
        )
        .when(!artist.albums.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child("Альбомы"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_4()
                            .children(artist.albums.iter().enumerate().map(|(idx, album)| {
                                let cover_url =
                                    album.cover.as_ref().and_then(|c| c.url.clone());
                                let sub = format_release_meta(
                                    album.year,
                                    album.total_tracks.or(album.track_count),
                                    None,
                                );
                                release_card(
                                    app,
                                    format!("art-album-{idx}"),
                                    album.id.clone(),
                                    album.title.clone(),
                                    cover_url,
                                    sub,
                                    cx,
                                )
                            })),
                    ),
            )
        })
        .when(!artist.singles.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child("Синглы и EP"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_4()
                            .children(artist.singles.iter().enumerate().map(|(idx, single)| {
                                let cover_url =
                                    single.cover.as_ref().and_then(|c| c.url.clone());
                                let kind_label = if single.release_type.eq_ignore_ascii_case("ep")
                                {
                                    Some("EP")
                                } else if single.release_type.eq_ignore_ascii_case("single") {
                                    Some("Сингл")
                                } else {
                                    None
                                };
                                let sub = format_release_meta(
                                    single.year,
                                    single.total_tracks.or(single.track_count),
                                    kind_label,
                                );
                                release_card(
                                    app,
                                    format!("art-single-{idx}"),
                                    single.id.clone(),
                                    single.title.clone(),
                                    cover_url,
                                    sub,
                                    cx,
                                )
                            })),
                    ),
            )
        })
        .into_any_element()
}

fn format_release_meta(
    year: Option<u32>,
    track_count: Option<usize>,
    kind_label: Option<&str>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(y) = year {
        if y > 0 {
            parts.push(y.to_string());
        }
    }
    if let Some(kind) = kind_label {
        parts.push(kind.to_string());
    }
    if let Some(n) = track_count {
        if n > 0 {
            parts.push(format!("{n} треков"));
        }
    }
    parts.join(" · ")
}

fn release_card(
    app: &VasyanApp,
    card_id: String,
    album_id: String,
    title: String,
    cover_url: Option<String>,
    subtitle: String,
    cx: &Context<VasyanApp>,
) -> AnyElement {
    let cover = cover_url.as_deref().and_then(|u| app.cover_for_url(u));
    let hk = motion::hover_key(&card_id);
    let h = app.hover_val(hk);
    let title_for_click = title.clone();
    let cover_for_click = cover_url;

    div()
        .id(SharedString::from(card_id))
        .w(px(172.0))
        .p_2p5()
        .rounded_2xl()
        .bg(theme::hex_alpha(0xFFFFFF, 0.03 + 0.07 * h))
        .active(|s| s.opacity(0.84))
        .cursor_pointer()
        .flex()
        .flex_col()
        .gap_2p5()
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_album_by_id(
                album_id.clone(),
                title_for_click.clone(),
                cover_for_click.clone(),
                cx,
            );
        }))
        .child(components::render_cover(cover, 152.0, 14.0))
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
                        .line_clamp(2)
                        .child(title),
                )
                .when(!subtitle.is_empty(), |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .line_clamp(1)
                            .child(subtitle),
                    )
                }),
        )
        .into_any_element()
}
