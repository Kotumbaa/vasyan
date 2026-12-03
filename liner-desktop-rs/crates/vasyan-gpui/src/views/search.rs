use crate::app::VasyanApp;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components::{self, TrackClickAction};
use gpui::{AnyElement, Context, div, prelude::*, px};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let btn_hk = motion::hover_key("search-submit-btn");
    let btn_h = app.hover_val(btn_hk);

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
                .flex()
                .items_center()
                .gap_2p5()
                .child(div().flex_1().child(app.search_input.clone()))
                .child(
                    div()
                        .id("search-submit-btn")
                        .px_4()
                        .h(px(42.0))
                        .rounded_xl()
                        .bg(accent.opacity(0.28 + 0.14 * btn_h))
                        .active(|s| s.opacity(0.78))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_sm()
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
        )
        .child(
            div()
                .id("search-scroll")
                .track_scroll(&app.search_scroll.handle)
                .on_scroll_wheel(cx.listener(|this, ev, window, cx| {
                    cx.stop_propagation();
                    this.search_scroll.on_wheel(ev, this.reduced_motion);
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
                        && app.search_error.is_none(),
                    |el| {
                        el.child(
                            div()
                                .py_8()
                                .text_sm()
                                .text_color(theme::text_muted())
                                .child("Введите название трека или имя артиста и нажмите Enter"),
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
