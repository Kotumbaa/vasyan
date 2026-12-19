//! Повторяющиеся информационные блоки: заголовки секций, плашки ошибок и тексты загрузки/пустых состояний.

use crate::icons;
use crate::theme::{self, FONT_FAMILY, FONT_META};
use gpui::{AnyElement, SharedString, div, prelude::*, px, relative};

pub struct AlertBanner;

impl AlertBanner {
    pub fn error(message: impl Into<SharedString>) -> AnyElement {
        div()
            .w_full()
            .px_3()
            .py_2()
            .rounded_xl()
            .bg(theme::hex_alpha(0xE05252, 0.16))
            .font_family(FONT_META)
            .text_size(px(theme::TEXT_SECONDARY))
            .line_height(relative(theme::LEADING_NORMAL))
            .text_color(theme::hex_alpha(0xFFA8A8, 1.0))
            .child(message.into())
            .into_any_element()
    }
}

pub struct StatusMessage;

impl StatusMessage {
    pub fn loading(text: impl Into<SharedString>) -> AnyElement {
        div()
            .py_6()
            .font_family(FONT_META)
            .text_size(px(theme::TEXT_BODY))
            .line_height(relative(theme::LEADING_NORMAL))
            .text_color(theme::text_secondary())
            .child(text.into())
            .into_any_element()
    }

    pub fn muted(text: impl Into<SharedString>) -> AnyElement {
        div()
            .py_8()
            .font_family(FONT_META)
            .text_size(px(theme::TEXT_BODY))
            .line_height(relative(theme::LEADING_NORMAL))
            .text_color(theme::text_muted())
            .child(text.into())
            .into_any_element()
    }

    pub fn compact(text: impl Into<SharedString>) -> AnyElement {
        div()
            .py_6()
            .px_1p5()
            .font_family(FONT_META)
            .text_size(px(theme::TEXT_CAPTION))
            .line_height(relative(theme::LEADING_NORMAL))
            .text_color(theme::text_muted())
            .child(text.into())
            .into_any_element()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HeaderSize {
    Sm,
    Lg,
    Xl,
}

pub struct SectionHeader {
    title: SharedString,
    icon: Option<&'static str>,
    size: HeaderSize,
    right_slot: Option<AnyElement>,
}

impl SectionHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            icon: None,
            size: HeaderSize::Lg,
            right_slot: None,
        }
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn size(mut self, size: HeaderSize) -> Self {
        self.size = size;
        self
    }

    pub fn right_opt(mut self, right: Option<AnyElement>) -> Self {
        self.right_slot = right;
        self
    }

    pub fn render(self) -> AnyElement {
        let mut title_el = div()
            .font_family(FONT_FAMILY)
            .font_weight(gpui::FontWeight::BOLD)
            .line_height(relative(theme::LEADING_TIGHT))
            .text_color(theme::text_primary());
        title_el = match self.size {
            HeaderSize::Sm => title_el.text_size(px(theme::TEXT_SUBTITLE)),
            HeaderSize::Lg => title_el.text_size(px(theme::TEXT_SECTION)),
            HeaderSize::Xl => title_el.text_size(px(theme::TEXT_TITLE)),
        };
        let left = div()
            .flex()
            .items_center()
            .gap_2()
            .when_some(self.icon, |el, ic| {
                el.child(icons::icon(ic, 18.0, theme::text_primary()))
            })
            .child(title_el.child(self.title));

        if let Some(right) = self.right_slot {
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .child(left)
                .child(right)
                .into_any_element()
        } else {
            left.into_any_element()
        }
    }
}
