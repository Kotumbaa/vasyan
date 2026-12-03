use crate::app::{LibraryTab, VasyanApp};
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components::{self, TrackClickAction};
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);

    let tabs = div()
        .flex()
        .items_center()
        .gap_2()
        .child(tab_chip(
            app,
            "lib-tab-liked",
            "Понравившиеся",
            app.library_tab == LibraryTab::Liked,
            accent,
            cx,
            cx.listener(|this, _, _, cx| {
                this.set_library_tab(LibraryTab::Liked, cx);
            }),
        ))
        .child(tab_chip(
            app,
            "lib-tab-playlists",
            "Плейлисты",
            app.library_tab == LibraryTab::Playlists,
            accent,
            cx,
            cx.listener(|this, _, _, cx| {
                this.set_library_tab(LibraryTab::Playlists, cx);
            }),
        ));

    let body: AnyElement = match app.library_tab {
        LibraryTab::Liked => div()
            .id("lib-liked-scroll")
            .track_scroll(&app.library_scroll.handle)
            .on_scroll_wheel(cx.listener(|this, ev, window, cx| {
                cx.stop_propagation();
                this.library_scroll.on_wheel(ev, this.reduced_motion);
                window.request_animation_frame();
                cx.notify();
            }))
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .pr_2()
            .flex()
            .flex_col()
            .gap_1()
            .when(app.library_loading && app.liked_tracks.is_empty(), |el| {
                el.child(
                    div()
                        .py_6()
                        .text_sm()
                        .text_color(theme::text_secondary())
                        .child("Загрузка понравившихся треков..."),
                )
            })
            .when(!app.library_loading && app.liked_tracks.is_empty(), |el| {
                el.child(
                    div()
                        .py_8()
                        .text_sm()
                        .text_color(theme::text_muted())
                        .child("Пока нет понравившихся треков"),
                )
            })
            .children(app.liked_tracks.iter().enumerate().map(|(idx, track)| {
                components::render_track_row(
                    app,
                    track,
                    format!("liked-{idx}"),
                    TrackClickAction::PlayLiked(idx),
                    accent,
                    cx,
                )
            }))
            .into_any_element(),
        LibraryTab::Playlists => {
            if let Some(pl) = &app.selected_playlist {
                let back_hk = motion::hover_key("pl-back-btn");
                let back_h = app.hover_val(back_hk);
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
                                div()
                                    .id("pl-back-btn")
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .bg(theme::hex_alpha(0xFFFFFF, 0.08 + 0.10 * back_h))
                                    .active(|s| s.opacity(0.78))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .text_xs()
                                    .text_color(theme::text_primary())
                                    .on_hover(cx.listener(move |this, hovered, window, cx| {
                                        this.set_hover(back_hk, *hovered, window, cx);
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_playlist(cx);
                                    }))
                                    .child(icons::icon(
                                        icons::CHEVRON_LEFT,
                                        14.0,
                                        theme::text_primary(),
                                    ))
                                    .child("Назад"),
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
                            .id("pl-tracks-scroll")
                            .track_scroll(&app.library_scroll.handle)
                            .on_scroll_wheel(cx.listener(|this, ev, window, cx| {
                                cx.stop_propagation();
                                this.library_scroll.on_wheel(ev, this.reduced_motion);
                                window.request_animation_frame();
                                cx.notify();
                            }))
                            .flex_1()
                            .w_full()
                            .overflow_y_scroll()
                            .pr_2()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .when(app.playlist_loading, |el| {
                                el.child(
                                    div()
                                        .py_6()
                                        .text_sm()
                                        .text_color(theme::text_secondary())
                                        .child("Загрузка треков плейлиста..."),
                                )
                            })
                            .children(app.playlist_tracks.iter().enumerate().map(|(idx, track)| {
                                components::render_track_row(
                                    app,
                                    track,
                                    format!("pl-track-{idx}"),
                                    TrackClickAction::PlayPlaylist(idx),
                                    accent,
                                    cx,
                                )
                            })),
                    )
                    .into_any_element()
            } else {
                div()
                    .id("lib-playlists-scroll")
                    .track_scroll(&app.library_scroll.handle)
                    .on_scroll_wheel(cx.listener(|this, ev, window, cx| {
                        cx.stop_propagation();
                        this.library_scroll.on_wheel(ev, this.reduced_motion);
                        window.request_animation_frame();
                        cx.notify();
                    }))
                    .flex_1()
                    .w_full()
                    .overflow_y_scroll()
                    .pr_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(app.playlists.is_empty(), |el| {
                        el.child(
                            div()
                                .py_8()
                                .text_sm()
                                .text_color(theme::text_muted())
                                .child("Плейлисты не найдены"),
                        )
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

#[allow(clippy::too_many_arguments)]
fn tab_chip(
    app: &VasyanApp,
    id: &'static str,
    label: &'static str,
    active: bool,
    accent: gpui::Hsla,
    cx: &Context<VasyanApp>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let hk = motion::hover_key(id);
    let h = app.hover_val(hk);
    let bg = if active {
        accent.opacity(0.28 + 0.10 * h)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.06 + 0.08 * h)
    };
    div()
        .id(id)
        .px_4()
        .h(px(34.0))
        .rounded_full()
        .bg(bg)
        .active(|s| s.opacity(0.78))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(if active || h > 0.4 {
            theme::text_primary()
        } else {
            theme::text_secondary()
        })
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
