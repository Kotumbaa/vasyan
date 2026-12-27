use crate::app::VasyanApp;
use crate::icons;
use crate::theme::{self, FONT_FAMILY};
use crate::views::button::{ButtonVariant, GlassButton};
use crate::views::components::{self, TrackClickAction};
use crate::views::feedback::{AlertBanner, HeaderSize, SectionHeader, StatusMessage};
use crate::views::media_card::MediaCard;
use crate::views::scroll_area::smooth_scroll_container;
use crate::views::surface::GlassSurface;
use gpui::{AnyElement, Context, div, prelude::*, px};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let loading = app.search_loading && app.search_results.is_empty()
        && app.search_artists.is_empty() && app.search_albums.is_empty();
    let show_cards = loading && !app.search_direct;

    div()
        .size_full()
        .max_w(px(1160.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap_4()
        .font_family(FONT_FAMILY)
        .child(
            GlassSurface::liquid(26.0)
                .w_full()
                .h_px(52.0)
                .border_alpha(0.15)
                .no_shadow()
                .render(
                    app,
                    div()
                        .size_full()
                        .pl_4()
                        .pr_2()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(icons::icon(icons::SEARCH, 16.0, theme::text_muted()))
                        .child(div().flex_1().child(app.search_input.clone()))
                        .when(!app.recent_queries.is_empty(), |row| row.child(
                            GlassButton::new("history-toggle", if app.show_queries { "Скрыть" } else { "История" })
                                .render(app, cx, cx.listener(|this, _, _, cx| {
                                    this.show_queries = !this.show_queries;
                                    this.search_scroll.reset();
                                    cx.notify();
                                }))
                        ))
                        .child(
                            GlassButton::new("search-submit-btn", "Найти")
                                .variant(ButtonVariant::Selected)
                                .frosted(false)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.submit_search(cx);
                                    }),
                                ),
                        ),
                ),
        )
        .child(
            smooth_scroll_container(
                "search-scroll",
                &app.search_scroll,
                |this| &mut this.search_scroll,
                cx,
            )
            .flex_1()
            .w_full()
            .pr_2()
                .pb(px(112.0))
                .flex()
                .flex_col()
                .gap_1()
                .when(app.show_queries && !app.recent_queries.is_empty(), |el| {
                    el.child(div().flex().items_center().justify_between()
                        .child("Недавние запросы")
                        .child(GlassButton::new("history-clear", "Очистить всё")
                            .render(app, cx, cx.listener(|this, _, _, cx| this.change_searches(None, false, cx)))))
                    .children(app.recent_queries.iter().enumerate().map(|(i, query)| {
                        let repeat = query.clone();
                        let remove = query.clone();
                        div().flex().items_center().gap_2().py_1()
                            .child(div().id(("repeat-query", i)).flex_1().min_w_0().cursor_pointer()
                                .text_sm().text_color(theme::text_secondary()).line_clamp(1)
                                .hover(|style| style.text_color(theme::text_primary()))
                                .child(query.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.search_input.update(cx, |input, cx| input.set_value(repeat.clone(), cx));
                                    this.submit_search_query(repeat.clone(), cx);
                                })))
                            .child(GlassButton::new(format!("remove-query-{i}"), "×")
                                .render(app, cx, cx.listener(move |this, _, _, cx| {
                                    this.change_searches(Some(&remove), false, cx);
                                })))
                    }))
                })
                .when_some(app.search_error.as_ref(), |el, err| {
                    el.child(AlertBanner::error(err.clone()))
                })
                .when(
                    !app.search_loading
                        && app.search_results.is_empty()
                        && app.search_artists.is_empty()
                        && app.search_albums.is_empty()
                        && app.search_error.is_none(),
                    |el| {
                        el.child(StatusMessage::muted(
                            "Введите название трека, артиста или вставьте прямую ссылку SoundCloud / YouTube / Spotify",
                        ))
                    },
                )
                .when(show_cards || !app.search_artists.is_empty(), |el| {
                    el.child(
                        div()
                            .mb_3()
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .child(SectionHeader::new("Исполнители").size(HeaderSize::Sm).render())
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_3()
                                    .when(show_cards, |el| el.children((0..3).map(|_| {
                                        MediaCard::new("artist-loading", "").width(142.0)
                                            .cover(None, 108.0, 54.0).center_text().loading(false)
                                    })))
                                    .children(app.search_artists.iter().enumerate().map(|(idx, artist)| {
                                        let aid = artist.id.clone();
                                        let name = artist.name.clone();
                                        let cover_url =
                                            artist.cover.as_ref().and_then(|c| c.url.clone());
                                        let cover = cover_url
                                            .as_deref()
                                            .and_then(|u| app.cover_for_url(u));
                                        let name_click = name.clone();
                                        MediaCard::new(format!("search-artist-{idx}"), name)
                                            .width(142.0)
                                            .cover(cover, 108.0, 54.0)
                                            .center_text()
                                            .render(
                                                app,
                                                cx,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.open_artist_by_id(
                                                        aid.clone(),
                                                        name_click.clone(),
                                                        cover_url.clone(),
                                                        cx,
                                                    );
                                                }),
                                            )
                                    })),
                            ),
                    )
                })
                .when(show_cards || !app.search_albums.is_empty(), |el| {
                    el.child(
                        div()
                            .mb_3()
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .child(SectionHeader::new("Альбомы").size(HeaderSize::Sm).render())
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_3()
                                    .when(show_cards, |el| el.children((0..3).map(|_| {
                                        MediaCard::new("album-loading", "").width(156.0)
                                            .cover(None, 136.0, 12.0).loading(true)
                                    })))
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
                                        let title_click = title.clone();
                                        MediaCard::new(format!("search-album-{idx}"), title)
                                            .subtitle(sub)
                                            .width(156.0)
                                            .cover(cover, 136.0, 12.0)
                                            .render(
                                                app,
                                                cx,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.open_album_by_id(
                                                        al_id.clone(),
                                                        title_click.clone(),
                                                        cover_url.clone(),
                                                        cx,
                                                    );
                                                }),
                                            )
                                    })),
                            ),
                    )
                })
                .when(
                    show_cards || (!app.search_results.is_empty()
                        && (!app.search_artists.is_empty() || !app.search_albums.is_empty())),
                    |el| {
                        el.child(
                            div()
                                .mb_1()
                                .child(SectionHeader::new("Треки").size(HeaderSize::Sm).render()),
                        )
                    },
                )
                .when(loading, |el| el.child(components::loading_tracks(8, None)))
                .when(!app.search_results.is_empty(), |el| el.child(components::virtual_track_grid(
                    app.search_results.len(), |app| &app.search_results, &app.search_scroll, 1,
                    "search", TrackClickAction::PlaySearch, cx,
                ))),
        )
        .into_any_element()
}
