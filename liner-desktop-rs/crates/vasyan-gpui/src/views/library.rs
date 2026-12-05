use crate::app::{LibraryTab, VasyanApp};
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::button::GlassButton;
use crate::views::components::{self, TrackClickAction};
use crate::views::feedback::StatusMessage;
use crate::views::scroll_area::smooth_scroll_container;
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
        );

    let body: AnyElement = match app.library_tab {
        LibraryTab::Liked => div()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .when(app.library_loading && app.liked_tracks.is_empty(), |el| {
                el.child(StatusMessage::loading("Загрузка понравившихся треков..."))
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
        LibraryTab::Playlists => {
            if let Some(pl) = &app.selected_playlist {
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                GlassButton::new("pl-back-btn", "Назад")
                                    .icon(icons::CHEVRON_LEFT)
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
                                    .text_base()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child(pl.title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .w_full()
                            .overflow_hidden()
                            .when(app.playlist_loading, |el| {
                                el.child(StatusMessage::loading("Загрузка треков плейлиста..."))
                            })
                            .when(!app.playlist_tracks.is_empty(), |el| {
                                el.child(components::virtual_track_list(
                                    "pl-tracks-scroll",
                                    app.playlist_tracks.len(),
                                    &app.library_scroll,
                                    |this| &mut this.library_scroll,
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
                    &app.library_scroll,
                    |this| &mut this.library_scroll,
                    cx,
                )
                .flex_1()
                .w_full()
                .pr_2()
                    .pb(px(112.0))
                    .flex()
                    .flex_col()
                    .gap_2()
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
        .child(body)
        .into_any_element()
}

