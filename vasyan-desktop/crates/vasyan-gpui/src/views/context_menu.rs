use crate::app::{ContextMenu, TrackContextMenu, VasyanApp};
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY, FONT_META};
use crate::views::surface::GlassSurface;
use gpui::{
    AnyElement, Context, MouseButton, SharedString, Window, div, prelude::*, px,
};

pub fn render(
    app: &VasyanApp,
    menu: &ContextMenu,
    window: &Window,
    cx: &Context<VasyanApp>,
) -> AnyElement {
    let vw = f32::from(window.viewport_size().width).max(320.0);
    let vh = f32::from(window.viewport_size().height).max(240.0);
    let menu_w = 248.0_f32;
    let (position, est_h, items) = match menu {
        ContextMenu::Track(menu) => {
            let height = if menu.playlists_expanded {
                260.0 + (app.playlists.len().min(6) as f32 * 30.0)
            } else {
                250.0
            };
            (menu.position, height, track_items(app, menu, cx))
        }
        ContextMenu::Lyrics { position } => (*position, 144.0, lyrics_items(app, cx)),
    };
    let left = f32::from(position.x).clamp(12.0, (vw - menu_w - 12.0).max(12.0));
    let top = f32::from(position.y).clamp(44.0, (vh - est_h - 16.0).max(44.0));
    let p = if app.reduced_motion {
        1.0
    } else {
        app.context_menu_spring.value.clamp(0.0, 1.0)
    };
    let anim_top = top - 6.0 * (1.0 - p);

    div()
        .id("ctx-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            this.close_context_menu(cx);
        }))
        .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
            this.close_context_menu(cx);
        }))
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .absolute()
                .left(px(left))
                .top(px(anim_top))
                .opacity(p)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .child(
                    GlassSurface::liquid(16.0)
                        .occlude("context-menu")
                        .w_px(menu_w)
                        .blur_radius(26.0)
                        .tint_alpha(0.55)
                        .border_alpha(0.14)
                        .render(app, items),
                ),
        )
        .into_any_element()
}

fn lyrics_items(app: &VasyanApp, cx: &Context<VasyanApp>) -> gpui::Div {
    let offset = app.lyrics_offset_ms();
    let status = match offset.cmp(&0) {
        std::cmp::Ordering::Greater => format!("Раньше на {offset} мс"),
        std::cmp::Ordering::Less => format!("Позже на {} мс", -offset),
        std::cmp::Ordering::Equal => "Без сдвига".to_owned(),
    };
    div()
        .p_1p5()
        .flex()
        .flex_col()
        .font_family(FONT_META)
        .text_size(px(theme::TEXT_BODY))
        .text_color(theme::text_primary())
        .child(
            div()
                .px_2p5()
                .h(px(32.0))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(theme::TEXT_SECONDARY))
                .text_color(theme::text_secondary())
                .child("Текст песни")
                .child(status),
        )
        .children([
            ("lyrics-earlier", "На 250 мс раньше", 250),
            ("lyrics-later", "На 250 мс позже", -250),
            ("lyrics-reset", "Сбросить", 0),
        ].into_iter().map(|(id, label, delta)| {
            let key = motion::hover_key(id);
            div()
                .id(id)
                .h(px(32.0))
                .px_2p5()
                .flex()
                .items_center()
                .rounded_lg()
                .bg(theme::hex_alpha(0xFFFFFF, 0.10 * app.hover_val(key)))
                .on_hover(cx.listener(move |this, hovered, window, cx| {
                    this.set_hover(key, *hovered, window, cx);
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.context_menu_closing {
                        this.adjust_lyrics_offset(delta, cx);
                        if delta == 0 {
                            this.close_context_menu(cx);
                        }
                    }
                }))
                .child(label)
        }))
}

fn track_items(app: &VasyanApp, menu: &TrackContextMenu, cx: &Context<VasyanApp>) -> gpui::Div {
    let track = &menu.track;
    let track_for_next = track.clone();
    let track_for_queue = track.clone();
    let track_for_album = track.clone();
    let track_for_pl = track.clone();

    let artists: Vec<_> = track.artists.iter().filter(|a| !a.name.trim().is_empty()).collect();
    let has_album = track
        .album
        .as_ref()
        .map(|a| !a.title.trim().is_empty())
        .unwrap_or(false);

    let pl_pair = menu
        .playlist_id
        .clone()
        .zip(menu.playlist_item_id.clone());

    let mut items = div()
        .w_full()
        .p_1p5()
        .flex()
        .flex_col()
        .gap_0p5()
        .font_family(FONT_FAMILY)
        // Mini header
        .child(
            div()
                .px_2p5()
                .py_1p5()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .line_clamp(1)
                        .child(track.title.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(FONT_META)
                        .text_color(theme::text_muted())
                        .line_clamp(1)
                        .child(track.artist_names()),
                ),
        )
        .child(div().w_full().h(px(1.0)).my_1().bg(theme::hex_alpha(0xFFFFFF, 0.08)))
        .child(menu_row(
            app,
            "ctx-play-next",
            icons::NEXT,
            "Играть следующим",
            false,
            cx,
            cx.listener(move |this, _, _, cx| {
                this.play_next(track_for_next.clone(), cx);
                this.close_context_menu(cx);
            }),
        ))
        .child(menu_row(
            app,
            "ctx-add-queue",
            icons::QUEUE,
            "Добавить в очередь",
            false,
            cx,
            cx.listener(move |this, _, _, cx| {
                this.add_to_queue(track_for_queue.clone(), cx);
                this.close_context_menu(cx);
            }),
        ))
        .child(menu_row(
            app,
            "ctx-add-playlist",
            icons::LIBRARY,
            if menu.playlists_expanded {
                "Выберите плейлист ▾"
            } else {
                "Добавить в плейлист ▸"
            },
            false,
            cx,
            cx.listener(|this, _, _, cx| {
                this.toggle_context_menu_playlists(cx);
            }),
        ));

    if menu.playlists_expanded {
        if app.playlists.is_empty() {
            items = items.child(
                div()
                    .px_3()
                    .py_1p5()
                    .text_xs()
                    .font_family(FONT_META)
                    .text_color(theme::text_muted())
                    .child("Нет плейлистов"),
            );
        } else {
            let mut pl_box = div()
                .id("ctx-pl-list")
                .w_full()
                .pl_3()
                .max_h(px(180.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_0p5();
            for (idx, pl) in app.playlists.iter().enumerate() {
                let pid = pl.id.clone();
                let tr = track_for_pl.clone();
                pl_box = pl_box.child(menu_row(
                    app,
                    SharedString::from(format!("ctx-pl-{idx}")),
                    icons::MUSIC_NOTE,
                    pl.title.clone(),
                    false,
                    cx,
                    cx.listener(move |this, _, _, cx| {
                        this.add_track_to_playlist(pid.clone(), tr.clone(), cx);
                        this.close_context_menu(cx);
                    }),
                ));
            }
            items = items.child(pl_box);
        }
    }

    if let Some((pid, item_id)) = pl_pair {
        items = items.child(menu_row(
            app,
            "ctx-remove-pl",
            icons::WIN_CLOSE,
            "Удалить из плейлиста",
            true,
            cx,
            cx.listener(move |this, _, _, cx| {
                this.remove_playlist_item(pid.clone(), item_id.clone(), cx);
                this.close_context_menu(cx);
            }),
        ));
    }

    if !artists.is_empty() || has_album {
        items = items.child(div().w_full().h(px(1.0)).my_1().bg(theme::hex_alpha(0xFFFFFF, 0.08)));
    }
    for (index, artist) in artists.iter().enumerate() {
        let artist = (**artist).clone();
        items = items.child(menu_row(
            app,
            format!("ctx-go-artist-{index}"),
            icons::SEARCH,
            format!("К артисту · {}", artist.name),
            false,
            cx,
            cx.listener(move |this, _, _, cx| {
                this.close_context_menu(cx);
                this.open_artist_for_ref(artist.id.clone(), artist.name.clone(), cx);
            }),
        ));
    }
    if has_album {
        items = items.child(menu_row(
            app,
            "ctx-go-album",
            icons::MUSIC_NOTE,
            "Перейти к альбому",
            false,
            cx,
            cx.listener(move |this, _, _, cx| {
                this.close_context_menu(cx);
                this.open_album_for_track(track_for_album.clone(), cx);
            }),
        ));
    }

    items
}

fn menu_row(
    app: &VasyanApp,
    id: impl Into<SharedString>,
    icon: &'static str,
    label: impl Into<SharedString>,
    danger: bool,
    cx: &Context<VasyanApp>,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let id_s: SharedString = id.into();
    let hk = motion::hover_key(id_s.as_ref());
    let h = app.hover_val(hk);
    let color = if danger {
        theme::hex_alpha(0xFF8A8A, 0.92)
    } else if h > 0.3 {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };

    div()
        .id(id_s)
        .w_full()
        .px_2p5()
        .py_1p5()
        .rounded_lg()
        .bg(if danger {
            theme::hex_alpha(0xE05252, 0.14 * h)
        } else {
            theme::hex_alpha(0xFFFFFF, 0.10 * h)
        })
        .active(|s| s.opacity(0.8))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_2p5()
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(on_click)
        .child(icons::icon(icon, 14.0, color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(color)
                .line_clamp(1)
                .child(label.into()),
        )
        .into_any_element()
}
