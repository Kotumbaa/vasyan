//! Плавная замкнутая бегущая строка (`MarqueeText`) для длинных названий треков и артистов.
//! Занимает строго фиксированную высоту и не расширяет родителя — кнопки плеера никогда не сдвигаются.

use crate::app::VasyanApp;
use crate::theme::{FONT_FAMILY, LEADING_TIGHT};
use gpui::{
    AnyElement, ContentMask, Context, Font, FontFeatures, FontStyle, FontWeight, Hsla,
    SharedString, TextRun, canvas, div, point, prelude::*, px,
};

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
    text: SharedString,
    font_family: &'static str,
    font_size: f32,
    line_height_ratio: f32,
    font_weight: FontWeight,
    color: Hsla,
}

impl MarqueeText {
    pub fn new(text: impl Into<SharedString>, font_size: f32, color: Hsla) -> Self {
        Self {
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
        let weak = cx.entity().downgrade();

        div()
            .w_full()
            .min_w_0()
            .h(px(line_height_px))
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, app_cx| {
                        let width_f = f32::from(bounds.size.width);
                        if width_f <= 2.0 || text.is_empty() {
                            return;
                        }
                        let font = Font {
                            family: font_family.into(),
                            features: FontFeatures::default(),
                            fallbacks: None,
                            weight: font_weight,
                            style: FontStyle::Normal,
                        };
                        let run = TextRun {
                            len: text.len(),
                            font,
                            color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let shaped = window.text_system().shape_line(
                            text.clone(),
                            px(font_size),
                            &[run],
                            None,
                        );
                        let text_w = f32::from(shaped.width);
                        let overflows = text_w > width_f + 1.0;

                        if overflows && !reduced {
                            let was_active = active_flag.replace(true);
                            if !was_active {
                                let wake_entity = weak.clone();
                                window.on_next_frame(move |_, cx| {
                                    let _ = wake_entity.update(cx, |_, cx| cx.notify());
                                });
                            }
                        }

                        let offset = if overflows && !reduced {
                            marquee_offset(elapsed, text_w, width_f)
                        } else {
                            0.0
                        };
                        let lh = px(line_height_px);
                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            let origin0 = point(bounds.origin.x - px(offset), bounds.origin.y);
                            let _ = shaped.paint(origin0, lh, window, app_cx);
                            if overflows && !reduced {
                                let x1 = bounds.origin.x - px(offset)
                                    + shaped.width
                                    + px(MARQUEE_GAP_PX);
                                if f32::from(x1) < f32::from(bounds.right()) {
                                    let _ = shaped.paint(
                                        point(x1, bounds.origin.y),
                                        lh,
                                        window,
                                        app_cx,
                                    );
                                }
                            }
                        });
                    },
                )
                .size_full(),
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
