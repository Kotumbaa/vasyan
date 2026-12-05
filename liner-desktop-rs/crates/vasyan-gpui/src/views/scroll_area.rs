use crate::app::VasyanApp;
use crate::smooth_scroll::SmoothScroll;
use gpui::{Context, Div, ElementId, Stateful, div, prelude::*};

/// Shared smooth-scrolling vertical container with wheel handling bound to a `SmoothScroll`.
pub fn smooth_scroll_container<F>(
    id: impl Into<ElementId>,
    scroll: &SmoothScroll,
    get_scroll: F,
    cx: &Context<VasyanApp>,
) -> Stateful<Div>
where
    F: Fn(&mut VasyanApp) -> &mut SmoothScroll + 'static,
{
    div()
        .id(id)
        .track_scroll(&scroll.handle)
        .on_scroll_wheel(cx.listener(move |this, ev, _, cx| {
            cx.stop_propagation();
            let reduced = this.reduced_motion;
            get_scroll(this).on_wheel(ev, reduced);
            cx.notify();
        }))
        .overflow_y_scroll()
}
