use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components::{self, TrackClickAction};
use gpui::{AnyElement, BoxShadow, Context, div, point, prelude::*, px};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let close_hk = motion::hover_key("queue-close-btn");
    let close_h = app.hover_val(close_hk);

    div()
        .w(px(280.0))
        .h_full()
        .flex_none()
        .rounded_2xl()
        .bg(theme::surface_glass(0.92))
        .shadow(vec![BoxShadow {
            color: theme::hex_alpha(0x000000, 0.38),
            offset: point(px(-8.0), px(0.0)),
            blur_radius: px(24.0),
            spread_radius: px(0.0),
        }])
        .p_3()
        .flex()
        .flex_col()
        .gap_3()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .px_1()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .child(format!("Очередь ({})", app.queue.len())),
                )
                .child(
                    div()
                        .id("queue-close-btn")
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded_full()
                        .bg(theme::hex_alpha(0xFFFFFF, 0.12 * close_h))
                        .active(|s| s.opacity(0.72))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(close_hk, *hovered, window, cx);
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_queue(cx);
                        }))
                        .child(icons::icon(icons::WIN_CLOSE, 14.0, theme::text_secondary())),
                ),
        )
        .child(
            div()
                .id("queue-scroll")
                .track_scroll(&app.queue_scroll.handle)
                .on_scroll_wheel(cx.listener(|this, ev, window, cx| {
                    cx.stop_propagation();
                    this.queue_scroll.on_wheel(ev, this.reduced_motion);
                    window.request_animation_frame();
                    cx.notify();
                }))
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .pr_1()
                .flex()
                .flex_col()
                .gap_1()
                .when(app.queue.is_empty(), |el| {
                    el.child(
                        div()
                            .py_6()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child("Очередь пуста"),
                    )
                })
                .children(app.queue.iter().enumerate().map(|(idx, track)| {
                    components::render_track_row(
                        app,
                        track,
                        format!("q-{idx}"),
                        TrackClickAction::PlayIndexInQueue(idx),
                        accent,
                        cx,
                    )
                })),
        )
        .into_any_element()
}
