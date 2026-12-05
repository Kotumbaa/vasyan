//! Мелкие бейджи и индикаторы (`Badge`, `StatusDot`): источник потока, галочка верификации, статус-точка.

use crate::icons;
use crate::theme;
use gpui::{AnyElement, SharedString, div, prelude::*, px};

pub struct Badge;

impl Badge {
    /// Компактный бейдж источника потока (`SC` / `YT` / `CACHE`).
    pub fn source(label: impl Into<SharedString>, pill: bool) -> AnyElement {
        div()
            .when(pill, |el| el.px_2p5().py_1().rounded_full().bg(theme::hex_alpha(0xFFFFFF, 0.10)))
            .when(!pill, |el| {
                el.px_1p5()
                    .rounded_md()
                    .bg(theme::surface_elevated(0.85))
            })
            .text_xs()
            .font_family(theme::FONT_META)
            .font_weight(if pill {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .text_color(if pill {
                theme::text_secondary()
            } else {
                theme::text_muted()
            })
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
