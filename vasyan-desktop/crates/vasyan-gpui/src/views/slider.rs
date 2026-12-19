//! Единый интерактивный ползунок (`GlassSlider`) для перемотки и громкости.

use crate::app::VasyanApp;
use crate::motion;
use crate::theme;
use gpui::{
    AnyElement, Bounds, Context, Hsla, MouseButton, MouseDownEvent, Pixels, ScrollWheelEvent,
    SharedString, Window, canvas, div, prelude::*, px,
};
use std::cell::Cell;
use std::rc::Rc;

const HIT_HEIGHT_PX: f32 = 26.0;

pub struct GlassSlider {
    id: SharedString,
    value: f32,
    dragging: bool,
    width_px: Option<f32>,
    thumb_size: f32,
    bounds_cell: Rc<Cell<Option<Bounds<Pixels>>>>,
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
        let thumb_x = self.bounds_cell.get().map(|b| {
            (f32::from(b.size.width) * self.value - thumb_size * 0.5)
                .clamp(0.0, (f32::from(b.size.width) - thumb_size).max(0.0))
        });
        let thumb_top = (HIT_HEIGHT_PX - thumb_size) * 0.5;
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
                    .h(px(4.0 + 2.0 * h))
                    .rounded_full()
                    .bg(theme::hex_alpha(0xFFFFFF, 0.14 + 0.06 * h))
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(self.value))
                            .rounded_full()
                            .bg(accent),
                    ),
            )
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
                            .opacity(h),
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
