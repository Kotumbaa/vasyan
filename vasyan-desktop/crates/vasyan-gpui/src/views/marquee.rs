//! Плавная замкнутая бегущая строка (`MarqueeText`) для длинных названий треков и артистов.
//! Рендерит текст нативными GPUI `div()` (с полным наследованием шрифтов, fallback'ов и кириллицы)
//! внутри `absolute` слоя — никогда не ломает текст и не сдвигает кнопки плеера.

use crate::app::VasyanApp;
use crate::motion;
use crate::theme::{FONT_FAMILY, LEADING_TIGHT};
use gpui::{
    AnyElement, Context, FontWeight, Hsla, SharedString, canvas, div, prelude::*, px,
};
use std::rc::Rc;

const MARQUEE_PAUSE_SEC: f32 = 1.8;
const MARQUEE_SPEED_PX: f32 = 32.0;
const MARQUEE_GAP_PX: f32 = 48.0;

pub fn marquee_offset(elapsed_sec: f32, text_width: f32, container_width: f32) -> f32 {
    if text_width <= container_width + 1.0 || elapsed_sec <= 0.0 {
        return 0.0;
    }
    let period_px = text_width + MARQUEE_GAP_PX;
    let scroll_dur = period_px / MARQUEE_SPEED_PX;
    let cycle = MARQUEE_PAUSE_SEC + scroll_dur;
    let phase = elapsed_sec % cycle;
    if phase < MARQUEE_PAUSE_SEC {
        0.0
    } else {
        (phase - MARQUEE_PAUSE_SEC) * MARQUEE_SPEED_PX
    }
}

pub struct MarqueeText {
    slot: &'static str,
    text: SharedString,
    font_family: &'static str,
    font_size: f32,
    line_height_ratio: f32,
    font_weight: FontWeight,
    color: Hsla,
}

impl MarqueeText {
    pub fn new(slot: &'static str, text: impl Into<SharedString>, font_size: f32, color: Hsla) -> Self {
        Self {
            slot,
            text: text.into(),
            font_family: FONT_FAMILY,
            font_size,
            line_height_ratio: LEADING_TIGHT,
            font_weight: FontWeight::NORMAL,
            color,
        }
    }

    pub fn font_family(mut self, family: &'static str) -> Self {
        self.font_family = family;
        self
    }

    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.font_weight = weight;
        self
    }

    #[allow(dead_code)]
    pub fn line_height(mut self, ratio: f32) -> Self {
        self.line_height_ratio = ratio;
        self
    }

    pub fn render(self, app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
        let line_height_px = (self.font_size * self.line_height_ratio).ceil();
        let text = self.text;
        let font_family = self.font_family;
        let font_size = self.font_size;
        let font_weight = self.font_weight;
        let color = self.color;
        let reduced = app.reduced_motion;
        let elapsed = app.marquee_elapsed;
        let active_flag = app.marquee_active.clone();
        let metrics = app.marquee_metrics.clone();
        let key = motion::hover_key(self.slot) ^ motion::hover_key(text.as_ref());
        let (container_w, text_w) = metrics.borrow().get(&key).copied().unwrap_or((0.0, 0.0));
        let overflows = container_w > 4.0 && text_w > container_w + 1.0;
        let offset = if overflows && !reduced {
            marquee_offset(elapsed, text_w, container_w)
        } else {
            0.0
        };

        let weak_container = cx.entity().downgrade();
        let metrics_container = Rc::clone(&metrics);
        let active_container = Rc::clone(&active_flag);

        let weak_text = cx.entity().downgrade();
        let metrics_text = Rc::clone(&metrics);
        let active_text = Rc::clone(&active_flag);

        let text_style = move |el: gpui::Div| {
            el.flex_none()
                .whitespace_nowrap()
                .font_family(font_family)
                .text_size(px(font_size))
                .line_height(px(line_height_px))
                .font_weight(font_weight)
                .text_color(color)
        };

        div()
            .w_full()
            .min_w_0()
            .h(px(line_height_px))
            .flex_none()
            .relative()
            .overflow_hidden()
            // Invisible container width probe
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let cw = f32::from(bounds.size.width);
                        let (prev_cw, tw) = metrics_container
                            .borrow()
                            .get(&key)
                            .copied()
                            .unwrap_or((0.0, 0.0));
                        if (prev_cw - cw).abs() > 0.5 {
                            metrics_container.borrow_mut().insert(key, (cw, tw));
                        }
                        if cw > 4.0 && tw > cw + 1.0 && !reduced {
                            let was_active = active_container.replace(true);
                            if !was_active {
                                let wake = weak_container.clone();
                                window.on_next_frame(move |_, cx| {
                                    let _ = wake.update(cx, |_, cx| cx.notify());
                                });
                            }
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            // Native GPUI text track (absolute so it can never push or shift controls)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(-offset))
                    .h(px(line_height_px))
                    .flex()
                    .flex_row()
                    .items_center()
                    .whitespace_nowrap()
                    .child(
                        text_style(div().relative())
                            .child(text.clone())
                            .child(
                                canvas(
                                    |_, _, _| {},
                                    move |bounds, _, window, _| {
                                        let tw = f32::from(bounds.size.width);
                                        let (cw, prev_tw) = metrics_text
                                            .borrow()
                                            .get(&key)
                                            .copied()
                                            .unwrap_or((0.0, 0.0));
                                        if (prev_tw - tw).abs() > 0.5 {
                                            metrics_text.borrow_mut().insert(key, (cw, tw));
                                        }
                                        if cw > 4.0 && tw > cw + 1.0 && !reduced {
                                            let was_active = active_text.replace(true);
                                            if !was_active {
                                                let wake = weak_text.clone();
                                                window.on_next_frame(move |_, cx| {
                                                    let _ = wake.update(cx, |_, cx| cx.notify());
                                                });
                                            }
                                        }
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            ),
                    )
                    .when(overflows && !reduced, |el| {
                        el.child(text_style(div().pl(px(MARQUEE_GAP_PX))).child(text))
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marquee_stays_still_when_text_fits_or_paused() {
        assert_eq!(marquee_offset(5.0, 120.0, 200.0), 0.0);
        assert_eq!(marquee_offset(0.5, 300.0, 150.0), 0.0);
        assert_eq!(marquee_offset(MARQUEE_PAUSE_SEC - 0.01, 300.0, 150.0), 0.0);
    }

    #[test]
    fn marquee_scrolls_and_wraps_cleanly() {
        let off = marquee_offset(MARQUEE_PAUSE_SEC + 1.0, 300.0, 150.0);
        assert!((off - MARQUEE_SPEED_PX).abs() < 1e-3);

        let cycle = MARQUEE_PAUSE_SEC + (300.0 + MARQUEE_GAP_PX) / MARQUEE_SPEED_PX;
        assert_eq!(marquee_offset(cycle + 0.1, 300.0, 150.0), 0.0);
    }
}
