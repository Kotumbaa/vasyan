//! Единый интерактивный ползунок (`GlassSlider`) для перемотки и громкости.

use crate::app::VasyanApp;
use crate::motion;
use crate::theme;
use gpui::{
    AnyElement, Bounds, BoxShadow, Context, Hsla, MouseButton, MouseDownEvent, Pixels,
    ScrollWheelEvent, SharedString, Window, canvas, div, point, prelude::*, px,
};
use std::cell::Cell;
use std::rc::Rc;

const HIT_HEIGHT_PX: f32 = 26.0;
const TOOLTIP_WIDTH_PX: f32 = 48.0;

pub struct GlassSlider {
    id: SharedString,
    value: f32,
    dragging: bool,
    width_px: Option<f32>,
    thumb_size: f32,
    bounds_cell: Rc<Cell<Option<Bounds<Pixels>>>>,
    tooltip: Option<(u64, Option<f32>)>,
    on_wheel: Option<Box<dyn Fn(&ScrollWheelEvent, &mut Window, &mut gpui::App)>>,
}

impl GlassSlider {
    pub fn new(
        id: impl Into<SharedString>,
        value: f32,
        bounds_cell: Rc<Cell<Option<Bounds<Pixels>>>>,
    ) -> Self {
        Self {
            id: id.into(),
            value: value.clamp(0.0, 1.0),
            dragging: false,
            width_px: None,
            thumb_size: 12.0,
            bounds_cell,
            tooltip: None,
            on_wheel: None,
        }
    }

    pub fn dragging(mut self, dragging: bool) -> Self {
        self.dragging = dragging;
        self
    }

    pub fn width(mut self, width_px: f32) -> Self {
        self.width_px = Some(width_px);
        self
    }

    pub fn thumb_size(mut self, thumb_size: f32) -> Self {
        self.thumb_size = thumb_size;
        self
    }

    /// Показывает время под курсором (точное совпадение с целевой позицией перемотки).
    pub fn time_tooltip(mut self, duration_ms: u64, hover_ratio: Option<f32>) -> Self {
        self.tooltip = Some((duration_ms, hover_ratio));
        self
    }

    pub fn on_scroll_wheel(
        mut self,
        handler: impl Fn(&ScrollWheelEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_wheel = Some(Box::new(handler));
        self
    }

    pub fn render(
        self,
        app: &VasyanApp,
        accent: Hsla,
        cx: &Context<VasyanApp>,
        on_mouse_down: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        let hk = motion::hover_key(&self.id);
        let h = if self.dragging {
            1.0
        } else {
            app.hover_val(hk)
        };
        let thumb_size = self.thumb_size;
        let bounds_opt = self.bounds_cell.get();
        let track_w = bounds_opt.map(|b| f32::from(b.size.width));
        let thumb_x = track_w.map(|w| {
            (w * self.value - thumb_size * 0.5).clamp(0.0, (w - thumb_size).max(0.0))
        });
        let thumb_top = (HIT_HEIGHT_PX - thumb_size) * 0.5;
        let track_h = 4.0 + 2.0 * h;

        let hover_preview = match (self.tooltip, track_w) {
            (Some((dur, Some(raw_ratio))), Some(w)) if dur > 0 && w > 8.0 => {
                let ratio = raw_ratio.clamp(0.0, 1.0);
                let ms = crate::app::navigation::seek_ms_from_ratio(ratio, dur);
                let cursor_x = (w * ratio).clamp(0.0, w);
                let tip_left = (cursor_x - TOOLTIP_WIDTH_PX * 0.5)
                    .clamp(0.0, (w - TOOLTIP_WIDTH_PX).max(0.0));
                Some((ratio, cursor_x, tip_left, theme::format_duration(ms)))
            }
            _ => None,
        };

        let show_tip = self.tooltip.is_some() && (self.dragging || h > 0.05);
        let tip_opacity = if self.dragging { 1.0 } else { h };
        let bounds_cell = self.bounds_cell;
        let on_wheel = self.on_wheel;

        div()
            .id(self.id)
            .when_some(self.width_px, |el, w| el.w(px(w)))
            .when(self.width_px.is_none(), |el| el.flex_1())
            .h(px(HIT_HEIGHT_PX))
            .flex()
            .items_center()
            .cursor_pointer()
            .relative()
            .on_hover(cx.listener(move |this, hovered, window, cx| {
                this.set_hover(hk, *hovered, window, cx);
                if !*hovered && !this.dragging_seek {
                    this.clear_seek_hover(cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, move |ev, window, app_cx| {
                app_cx.stop_propagation();
                on_mouse_down(ev, window, app_cx);
            })
            .when_some(on_wheel, |el, handler| {
                el.on_scroll_wheel(move |ev, window, app_cx| {
                    app_cx.stop_propagation();
                    handler(ev, window, app_cx);
                })
            })
            .child(
                div()
                    .w_full()
                    .h(px(track_h))
                    .rounded_full()
                    .bg(theme::hex_alpha(0xFFFFFF, 0.14 + 0.07 * h))
                    .overflow_hidden()
                    .relative()
                    .when_some(hover_preview.as_ref(), |el, (ratio, _, _, _)| {
                        el.when(show_tip, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .bottom_0()
                                    .w(gpui::relative(*ratio))
                                    .rounded_full()
                                    .bg(theme::hex_alpha(0xFFFFFF, 0.20 * tip_opacity)),
                            )
                        })
                    })
                    .child(
                        div()
                            .relative()
                            .h_full()
                            .w(gpui::relative(self.value))
                            .rounded_full()
                            .bg(accent),
                    ),
            )
            // Subtle cursor tick on the track when hovering seek bar
            .when_some(hover_preview.as_ref(), |el, (_, cursor_x, _, _)| {
                el.when(show_tip && !self.dragging, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px((*cursor_x - 1.0).max(0.0)))
                            .top(px((HIT_HEIGHT_PX - 10.0) * 0.5))
                            .w(px(2.0))
                            .h(px(10.0))
                            .rounded_full()
                            .bg(theme::text_primary().opacity(0.65 * tip_opacity)),
                    )
                })
            })
            // Contrast-halo thumb
            .when_some(thumb_x, |el, tx| {
                el.when(h > 0.02, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px(tx))
                            .top(px(thumb_top))
                            .w(px(thumb_size))
                            .h(px(thumb_size))
                            .rounded_full()
                            .bg(theme::text_primary())
                            .border_1()
                            .border_color(theme::hex_alpha(0x0D0F14, 0.35))
                            .shadow(vec![BoxShadow {
                                color: theme::hex_alpha(0x000000, 0.45),
                                offset: point(px(0.0), px(2.0)),
                                blur_radius: px(6.0),
                                spread_radius: px(0.0),
                            }])
                            .opacity(h),
                    )
                })
            })
            // Floating frosted time tooltip aligned with cursor
            .when_some(hover_preview, |el, (_, _, tip_left, label)| {
                el.when(show_tip, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px(tip_left))
                            .bottom(px(HIT_HEIGHT_PX + 2.0))
                            .w(px(TOOLTIP_WIDTH_PX))
                            .py(px(3.0))
                            .rounded_full()
                            .bg(theme::hex_alpha(0x161A24, 0.94))
                            .shadow(vec![BoxShadow {
                                color: theme::hex_alpha(0x000000, 0.48),
                                offset: point(px(0.0), px(4.0)),
                                blur_radius: px(12.0),
                                spread_radius: px(0.0),
                            }])
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(theme::FONT_META)
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme::text_primary())
                            .opacity(tip_opacity)
                            .child(label),
                    )
                })
            })
            .child(
                canvas(
                    move |bounds, _, _| {
                        bounds_cell.set(Some(bounds));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .into_any_element()
    }
}
