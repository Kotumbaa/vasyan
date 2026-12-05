//! Единый компонент кнопки в стиле Liquid Glass («таблетка»).
//!
//! ```ignore
//! GlassButton::new("artist-play", "Слушать")
//!     .icon(icons::PLAY)
//!     .variant(ButtonVariant::Primary)
//!     .size(ButtonSize::Lg)
//!     .render(app, cx, cx.listener(|this, _, _, cx| this.play(cx)))
//! ```
//!
//! Ключ ховера считается из `id`, поэтому отдельно хранить `hover_key` не нужно.

use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use gpui::{
    AnyElement, BoxShadow, ClickEvent, Context, SharedString, Window, div, linear_color_stop,
    linear_gradient, point, prelude::*, px,
};

/// Внешний вид кнопки.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    /// Обычная стеклянная таблетка.
    Glass,
    /// Выбранный/активный чип (подсветка акцентом обложки).
    Selected,
    /// Главное действие: заливка акцентом и тёмный текст.
    Primary,
}

/// Размер кнопки.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonSize {
    /// 26 px: компактная кнопка в баннерах (например «Слушать на ПК»).
    Xs,
    /// 28 px: мелкие чипы («Показать все», артисты альбома).
    Sm,
    /// 34 px: «Назад», вкладки, вайбы.
    Md,
    /// 38 px: «Слушать», «Перемешать», «Найти», «Войти».
    Lg,
}

impl ButtonSize {
    fn height(self) -> f32 {
        match self {
            ButtonSize::Xs => 26.0,
            ButtonSize::Sm => 28.0,
            ButtonSize::Md => 34.0,
            ButtonSize::Lg => 38.0,
        }
    }

    fn padding_x(self) -> f32 {
        match self {
            ButtonSize::Xs => 12.0,
            ButtonSize::Sm => 12.0,
            ButtonSize::Md => 14.0,
            ButtonSize::Lg => 18.0,
        }
    }
}

/// Билдер стеклянной кнопки.
pub struct GlassButton {
    id: SharedString,
    label: SharedString,
    icon: Option<&'static str>,
    variant: ButtonVariant,
    size: ButtonSize,
    full_width: bool,
    frosted: bool,
}

impl GlassButton {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            variant: ButtonVariant::Glass,
            size: ButtonSize::Md,
            full_width: false,
            frosted: true,
        }
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Показывает иконку только при `cond`.
    pub fn when_icon(mut self, cond: bool, icon: &'static str) -> Self {
        self.icon = if cond { Some(icon) } else { None };
        self
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Удобный шорткат: `Selected`, если `selected`, иначе `Glass`.
    pub fn selected(mut self, selected: bool) -> Self {
        self.variant = if selected {
            ButtonVariant::Selected
        } else {
            ButtonVariant::Glass
        };
        self
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// Растягивает кнопку на всю ширину родителя.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// Отключает внутренний `backdrop_blur`, если кнопка уже лежит внутри стеклянной панели.
    pub fn frosted(mut self, frosted: bool) -> Self {
        self.frosted = frosted;
        self
    }

    pub fn render(
        self,
        app: &VasyanApp,
        cx: &Context<VasyanApp>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        let hk = motion::hover_key(&self.id);
        let h = app.hover_val(hk);
        let accent = theme::rgb_f32(app.accent_rgb, 1.0);
        let tint_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.54);
        let bottom_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.38);

        let (blur_bg, sheen_top, sheen_bottom, specular, border, fg) = match self.variant {
            ButtonVariant::Glass => (
                theme::rgb_f32(tint_rgb, 0.28 + 0.10 * h),
                theme::rgb_f32(
                    theme::blend_rgb(tint_rgb, app.accent_rgb, 0.12),
                    0.16 + 0.08 * h,
                ),
                theme::rgb_f32(bottom_rgb, 0.30 + 0.08 * h),
                0.06 + 0.04 * h,
                theme::hex_alpha(0xFFFFFF, 0.14 + 0.09 * h),
                theme::text_primary(),
            ),
            ButtonVariant::Selected => (
                accent.opacity(0.32 + 0.10 * h),
                accent.opacity(0.36 + 0.10 * h),
                theme::rgb_f32(theme::blend_rgb(tint_rgb, app.accent_rgb, 0.38), 0.44),
                0.11 + 0.04 * h,
                theme::hex_alpha(0xFFFFFF, 0.24 + 0.08 * h),
                theme::text_primary(),
            ),
            ButtonVariant::Primary => (
                accent.opacity(0.78 + 0.08 * h),
                accent.opacity(0.94 + 0.06 * h),
                accent.opacity(0.80 + 0.08 * h),
                0.14 + 0.06 * h,
                theme::hex_alpha(0xFFFFFF, 0.30 + 0.10 * h),
                theme::base_bg(),
            ),
        };

        let mut content = div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .gap_1p5()
            .font_family(FONT_FAMILY)
            .font_weight(match self.variant {
                ButtonVariant::Glass => gpui::FontWeight::MEDIUM,
                _ => gpui::FontWeight::SEMIBOLD,
            })
            .text_color(fg);
        content = if self.size == ButtonSize::Lg {
            content.text_sm()
        } else {
            content.text_xs()
        };
        if let Some(icon) = self.icon {
            content = content.child(icons::icon(icon, 14.0, fg));
        }
        content = content.child(self.label);

        let full_width = self.full_width;
        let frosted = self.frosted;
        let p = if app.reduced_motion {
            0.0
        } else {
            app.press_val(hk)
        };
        let h_px = self.size.height();
        let pill = div()
            .id(self.id)
            .size_full()
            .px(px(self.size.padding_x()))
            .rounded_full()
            .relative()
            .overflow_hidden()
            .border_1()
            .border_color(border)
            .shadow(vec![BoxShadow {
                color: theme::hex_alpha(0x000000, 0.22),
                offset: point(px(0.0), px(4.0)),
                blur_radius: px(12.0),
                spread_radius: px(0.0),
            }])
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .on_hover(cx.listener(move |this, hovered, window, cx| {
                this.set_hover(hk, *hovered, window, cx);
            }))
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                this.pressed_key = Some(hk);
                this.press.set(hk, true, this.reduced_motion);
                this.wake_ticker();
                cx.notify();
            }))
            .on_click(on_click)
            .child(div().absolute().inset_0().rounded_full().bg(if frosted {
                gpui::backdrop_blur(blur_bg, 20.0)
            } else {
                blur_bg.into()
            }))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_full()
                    .bg(linear_gradient(
                        170.0,
                        linear_color_stop(sheen_top, 0.0),
                        linear_color_stop(sheen_bottom, 1.0),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_full()
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(theme::hex_alpha(0xFFFFFF, specular), 0.0),
                        linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.40),
                    )),
            )
            .child(content);

        div()
            .when(full_width, |el| el.w_full())
            .h(px(h_px))
            .p(px(2.0 * p))
            .flex()
            .items_center()
            .justify_center()
            .child(pill)
            .into_any_element()
    }
}
