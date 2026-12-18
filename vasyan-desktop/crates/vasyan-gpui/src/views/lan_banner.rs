//! Плавающий баннер LAN Connect (управление воспроизведением на сопряжённом телефоне и перехват на ПК).

use crate::app::VasyanApp;
use crate::icons;
use crate::theme;
use crate::views::badge::StatusDot;
use crate::views::button::{ButtonSize, GlassButton};
use crate::views::icon_button::{IconButton, IconButtonVariant};
use crate::views::surface::GlassSurface;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px};
use vasyan_core::lan_connect::{LanCommandAction, LanRemoteState};

pub fn render(app: &VasyanApp, remote: LanRemoteState, cx: &Context<VasyanApp>) -> AnyElement {
    let dev_id_prev = remote.device_id.clone();
    let dev_id_toggle = remote.device_id.clone();
    let dev_id_next = remote.device_id.clone();
    let remote_handoff = remote.clone();
    let is_playing = remote.is_playing;
    let track_title = remote
        .track
        .as_ref()
        .map(|t| t.title.clone())
        .unwrap_or_default();
    let track_artist = remote
        .track
        .as_ref()
        .map(|t| t.artist.clone())
        .filter(|a| !a.is_empty());

    div()
        .absolute()
        .bottom(px(100.0))
        .left(px(76.0))
        .right(px(16.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            GlassSurface::liquid(18.0)
                .occlude("lan-connect-banner")
                .w_full()
                .h_px(42.0)
                .blur_radius(24.0)
                .tint_alpha(0.42)
                .render(
                    app,
                    div()
                        .size_full()
                        .px_3p5()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .flex_1()
                                .child(StatusDot::new(is_playing, 7.0))
                                .child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme::text_secondary())
                                        .child(format!(
                                            "{} {}",
                                            if is_playing {
                                                "Играет на"
                                            } else {
                                                "На паузе на"
                                            },
                                            remote.device_name
                                        )),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .text_color(theme::text_muted())
                                        .child("•"),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme::text_primary())
                                                .child(track_title),
                                        )
                                        .when_some(track_artist, |row, artist| {
                                            row.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme::text_muted())
                                                    .child(format!("— {artist}")),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    IconButton::new("lan-prev-btn", icons::PREV)
                                        .size(26.0)
                                        .icon_size(13.0)
                                        .icon_color(theme::text_primary())
                                        .render(
                                            app,
                                            cx,
                                            cx.listener(move |this, _, _, _| {
                                                this.send_lan_command(
                                                    LanCommandAction::Prev,
                                                    dev_id_prev.clone(),
                                                );
                                            }),
                                        ),
                                )
                                .child(
                                    IconButton::new(
                                        "lan-toggle-btn",
                                        if is_playing {
                                            icons::PAUSE
                                        } else {
                                            icons::PLAY
                                        },
                                    )
                                    .size(26.0)
                                    .icon_size(12.0)
                                    .variant(IconButtonVariant::SolidAccent)
                                    .render(
                                        app,
                                        cx,
                                        cx.listener(move |this, _, _, _| {
                                            this.send_lan_command(
                                                LanCommandAction::Toggle,
                                                dev_id_toggle.clone(),
                                            );
                                        }),
                                    ),
                                )
                                .child(
                                    IconButton::new("lan-next-btn", icons::NEXT)
                                        .size(26.0)
                                        .icon_size(13.0)
                                        .icon_color(theme::text_primary())
                                        .render(
                                            app,
                                            cx,
                                            cx.listener(move |this, _, _, _| {
                                                this.send_lan_command(
                                                    LanCommandAction::Next,
                                                    dev_id_next.clone(),
                                                );
                                            }),
                                        ),
                                )
                                .child(
                                    div().ml_1().child(
                                        GlassButton::new("lan-handoff-btn", "Слушать на ПК")
                                            .size(ButtonSize::Xs)
                                            .frosted(false)
                                            .render(
                                                app,
                                                cx,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.handoff_lan_to_desktop(
                                                        remote_handoff.clone(),
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    ),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
