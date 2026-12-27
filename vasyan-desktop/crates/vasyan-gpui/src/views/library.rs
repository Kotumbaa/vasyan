use crate::app::{LibraryTab, VasyanApp};
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::button::{ButtonSize, ButtonVariant, GlassButton};
use crate::views::components::{self, BackHeader, TrackClickAction};
use crate::views::feedback::StatusMessage;
use crate::views::scroll_area::smooth_scroll_container;
use crate::views::surface::GlassSurface;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let tabs = div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            GlassButton::new("lib-tab-liked", "Понравившиеся")
                .selected(app.library_tab == LibraryTab::Liked)
                .render(
                    app,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.set_library_tab(LibraryTab::Liked, cx);
                    }),
                ),
        )
        .child(
            GlassButton::new("lib-tab-playlists", "Плейлисты")
                .selected(app.library_tab == LibraryTab::Playlists)
                .render(
                    app,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.set_library_tab(LibraryTab::Playlists, cx);
                    }),
                ),
        )
        .child(GlassButton::new("lib-tab-history", "История")
            .selected(app.library_tab == LibraryTab::History)
            .render(app, cx, cx.listener(|this, _, _, cx| this.set_library_tab(LibraryTab::History, cx))))
        .child(div().flex_1())
        .child(GlassButton::new("lib-refresh", "Обновить").size(ButtonSize::Sm)
            .render(app, cx, cx.listener(|this, _, _, cx| {
                if this.library_tab == LibraryTab::History { this.load_history(false, cx); }
                else { this.refresh_library(true, cx); }
            })));

    let body: AnyElement = match app.library_tab {
        LibraryTab::Liked => div()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .when(app.library_loading && app.liked_tracks.is_empty(), |el| {
                el.child(components::loading_tracks(10, None))
            })
            .when(!app.library_loading && app.liked_tracks.is_empty(), |el| {
                el.child(StatusMessage::muted("Пока нет понравившихся треков"))
            })
            .when(!app.liked_tracks.is_empty(), |el| {
                el.child(components::virtual_track_list(
                    "lib-liked-scroll",
                    app.liked_tracks.len(),
                    &app.library_scroll,
                    |this| &mut this.library_scroll,
                    |this| &this.liked_tracks,
                    "liked",
                    TrackClickAction::PlayLiked,
                    cx,
                ))
            })
            .into_any_element(),
        LibraryTab::History => div()
            .flex().flex_col().flex_1().w_full().overflow_hidden().gap_2()
            .when(app.history_error, |el| el.child(StatusMessage::muted("Не удалось обновить историю")))
            .when(app.history_loading && app.history_tracks.is_empty(), |el| el.child(components::loading_tracks(8, None)))
            .when(!app.history_loading && !app.history_error && app.history_tracks.is_empty(), |el| {
                el.child(StatusMessage::muted("Здесь появятся треки, которые ты слушал"))
            })
            .when(!app.history_tracks.is_empty(), |el| el.child(div().flex_1().overflow_hidden().child(
                components::virtual_track_list(
                    "lib-history-scroll", app.history_tracks.len(), &app.library_scroll,
                    |this| &mut this.library_scroll, |this| &this.history_tracks,
                    "history", TrackClickAction::PlayHistory, cx,
                )
            )))
            .when(app.history_cursor.is_some() && !app.history_loading, |el| el.child(
                GlassButton::new("history-more", "Загрузить ещё").size(ButtonSize::Sm)
                    .render(app, cx, cx.listener(|this, _, _, cx| this.load_history(true, cx)))
            ))
            .into_any_element(),
        LibraryTab::Playlists => {
            if let Some(pl) = &app.selected_playlist {
                let header_bar = if app.renaming_playlist {
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(
                            GlassButton::new("pl-back-btn", "Назад")
                                .icon(crate::icons::CHEVRON_LEFT)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.close_playlist(cx);
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .max_w(px(340.0))
                                .h(px(34.0))
                                .px_3()
                                .rounded_full()
                                .bg(theme::hex_alpha(0xFFFFFF, 0.08))
                                .flex()
                                .items_center()
                                .child(app.playlist_rename_input.clone()),
                        )
                        .child(
                            GlassButton::new("pl-rename-save", "Сохранить")
                                .variant(ButtonVariant::Primary)
                                .size(ButtonSize::Sm)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.commit_rename_playlist(cx);
                                    }),
                                ),
                        )
                        .child(
                            GlassButton::new("pl-rename-cancel", "Отмена")
                                .size(ButtonSize::Sm)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.cancel_rename_playlist(cx);
                                    }),
                                ),
                        )
                        .into_any_element()
                } else {
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            BackHeader::new("pl-back-btn", pl.title.clone())
                                .prominent(true)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.close_playlist(cx);
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    GlassButton::new("pl-rename-btn", "Переименовать")
                                        .size(ButtonSize::Sm)
                                        .render(
                                            app,
                                            cx,
                                            cx.listener(|this, _, _, cx| {
                                                this.start_rename_playlist(cx);
                                            }),
                                        ),
                                )
                                .child(
                                    GlassButton::new("pl-delete-btn", "Удалить")
                                        .size(ButtonSize::Sm)
                                        .render(
                                            app,
                                            cx,
                                            cx.listener(|this, _, _, cx| {
                                                this.delete_selected_playlist(cx);
                                            }),
                                        ),
                                ),
                        )
                        .into_any_element()
                };

                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(header_bar)
                    .child(
                        div()
                            .flex_1()
                            .w_full()
                            .overflow_hidden()
                            .when(app.playlist_loading, |el| {
                                el.child(components::loading_tracks(10, None))
                            })
                            .when(!app.playlist_tracks.is_empty(), |el| {
                                el.child(components::virtual_track_list(
                                    "pl-tracks-scroll",
                                    app.playlist_tracks.len(),
                                    &app.playlist_tracks_scroll,
                                    |this| &mut this.playlist_tracks_scroll,
                                    |this| &this.playlist_tracks,
                                    "pl-track",
                                    TrackClickAction::PlayPlaylist,
                                    cx,
                                ))
                            }),
                    )
                    .into_any_element()
            } else {
                smooth_scroll_container(
                    "lib-playlists-scroll",
                    &app.playlists_scroll,
                    |this| &mut this.playlists_scroll,
                    cx,
                )
                .flex_1()
                .w_full()
                .pr_2()
                    .pb(px(112.0))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        GlassSurface::liquid(20.0)
                            .w_full()
                            .h_px(44.0)
                            .no_shadow()
                            .border_alpha(0.12)
                            .render(
                                app,
                                div()
                                    .size_full()
                                    .pl_4()
                                    .pr_1p5()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(app.playlist_title_input.clone()),
                                    )
                                    .child(
                                        GlassButton::new("create-pl-btn", "Создать")
                                            .variant(ButtonVariant::Primary)
                                            .size(ButtonSize::Sm)
                                            .render(
                                                app,
                                                cx,
                                                cx.listener(|this, _, _, cx| {
                                                    this.create_playlist_from_input(cx);
                                                }),
                                            ),
                                    ),
                            ),
                    )
                    .when_some(app.library_notice.as_ref(), |el, msg| {
                        el.child(
                            div()
                                .px_1()
                                .text_xs()
                                .text_color(theme::text_secondary())
                                .child(msg.clone()),
                        )
                    })
                    .when(app.playlists.is_empty(), |el| {
                        el.child(StatusMessage::muted("Плейлисты не найдены"))
                    })
                    .children(app.playlists.iter().enumerate().map(|(idx, pl)| {
                        let pl_clone = pl.clone();
                        let pid = format!("playlist-{idx}");
                        let hk = motion::hover_key(&pid);
                        let h = app.hover_val(hk);
                        div()
                            .id(SharedString::from(pid))
                            .w_full()
                            .px_4()
                            .py_3()
                            .rounded_xl()
                            .bg(theme::hex_alpha(0xFFFFFF, 0.04 + 0.08 * h))
                            .active(|s| s.opacity(0.82))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .on_hover(cx.listener(move |this, hovered, window, cx| {
                                this.set_hover(hk, *hovered, window, cx);
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_playlist(pl_clone.clone(), cx);
                            }))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme::text_primary())
                                    .child(pl.title.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child(format!("{} треков", pl.track_count)),
                            )
                    }))
                    .into_any_element()
            }
        }
    };

    div()
        .size_full()
        .max_w(px(1160.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap_4()
        .font_family(FONT_FAMILY)
        .child(tabs)
        .when_some(app.library_issue.as_ref(), |el, msg| el.child(StatusMessage::muted(msg.clone())))
        .child(body)
        .into_any_element()
}

