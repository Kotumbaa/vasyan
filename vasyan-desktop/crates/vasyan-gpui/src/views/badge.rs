//! Мелкие бейджи и индикаторы (`Badge`, `StatusDot`): источник потока, галочка верификации, статус-точка.

use crate::icons;
use crate::theme;
use gpui::{AnyElement, SharedString, div, linear_color_stop, linear_gradient, prelude::*, px};

pub struct Badge;

impl Badge {
    /// Компактный бейдж источника потока (`SC` / `YT` / `CACHE`) в стиле Liquid Glass.
    pub fn source(label: impl Into<SharedString>, pill: bool) -> AnyElement {
        div()
            .flex_none()
            .whitespace_nowrap()
            .when(pill, |el| el.px_2p5().py_1())
            .when(!pill, |el| el.px_2().py(px(1.5)))
            .rounded_full()
            .relative()
            .overflow_hidden()
            .bg(theme::hex_alpha(0xFFFFFF, if pill { 0.10 } else { 0.08 }))
            .border_1()
            .border_color(theme::hex_alpha(0xFFFFFF, 0.12))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_full()
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.07), 0.0),
                        linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.55),
                    )),
            )
            .text_xs()
            .font_family(theme::FONT_META)
            .font_weight(if pill {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::MEDIUM
            })
            .text_color(theme::text_secondary())
            .child(label.into())
            .into_any_element()
    }

    /// Значок верифицированного артиста (голубая печать с белой галочкой).
    pub fn verified(size_px: f32) -> AnyElement {
        let check_px = (size_px * 0.59).round();
        div()
            .w(px(size_px))
            .h(px(size_px))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .child(icons::icon(
                icons::VERIFIED_SEAL,
                size_px,
                theme::hex_alpha(0x1D9BF0, 1.0),
            ))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icons::icon(
                        icons::CHECK,
                        check_px,
                        theme::hex_alpha(0xFFFFFF, 1.0),
                    )),
            )
            .into_any_element()
    }
}

pub struct StatusDot;

impl StatusDot {
    pub fn new(active: bool, size_px: f32) -> AnyElement {
        div()
            .w(px(size_px))
            .h(px(size_px))
            .flex_none()
            .rounded_full()
            .bg(if active {
                theme::hex_alpha(0x4ADE80, 1.0)
            } else {
                theme::text_muted()
            })
            .into_any_element()
    }
}
