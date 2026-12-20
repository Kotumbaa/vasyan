//! Единый компонент круглой кнопки с иконкой (`IconButton`).
//! Объединяет кнопки управления плеером, лайки, иконки сайдбара, закрытие очереди и LAN-контролы.

use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme;
use gpui::{
    Animation, AnimationExt as _, AnyElement, ClickEvent, Context, Hsla, MouseButton, SharedString,
    Window, div, prelude::*, px,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconButtonVariant {
    /// Подсветка самой иконки без круга при наведении и нажатии.
    Plain { active: bool },
    /// Прозрачная в покое, подсветка 0.11 при наведении (лайки, prev/next).
    Ghost,
    /// Лёгкая подложка 0.08 в покое (закрытие очереди, лайк в NowPlaying).
    Subtle,
    /// Активная подсветка акцентом (активный shuffle/repeat/sidebar).
    Tinted,
    /// Контрастная заливка для главного Play/Pause.
    SolidPrimary,
    /// Акцентная заливка для LAN toggle.
    SolidAccent,
}

pub struct IconButton {
    id: SharedString,
    icon: &'static str,
    size: f32,
    icon_size: f32,
    variant: IconButtonVariant,
    icon_color: Option<Hsla>,
    stop_propagation: bool,
    indicator_dot: Option<bool>,
    corner_dot: bool,
    active_border: bool,
    pop_anim_gen: Option<u64>,
}

impl IconButton {
    pub fn new(id: impl Into<SharedString>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            icon,
            size: 32.0,
            icon_size: 16.0,
            variant: IconButtonVariant::Ghost,
            icon_color: None,
            stop_propagation: false,
            indicator_dot: None,
            corner_dot: false,
            active_border: false,
            pop_anim_gen: None,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn icon_size(mut self, icon_size: f32) -> Self {
        self.icon_size = icon_size;
        self
    }

    pub fn variant(mut self, variant: IconButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn icon_color(mut self, color: Hsla) -> Self {
        self.icon_color = Some(color);
        self
    }

    /// Останавливает всплытие клика/mouse_down (нужно для кнопок лайка внутри строк треков).
    pub fn stop_propagation(mut self) -> Self {
        self.stop_propagation = true;
        self
    }

    /// Рисует 4px точку снизу под иконкой (`Some(active)` -> видимость точки).
    pub fn indicator_dot(mut self, visible: bool) -> Self {
        self.indicator_dot = Some(visible);
        self
    }

    /// Рисует 6px акцентную точку-бейдж в правом верхнем углу (например, очередь в сайдбаре).
    pub fn corner_dot(mut self, show: bool) -> Self {
        self.corner_dot = show;
        self
    }

    pub fn active_border(mut self, show: bool) -> Self {
        self.active_border = show;
        self
    }

    pub fn pop_anim(mut self, anim_gen: Option<u64>) -> Self {
        self.pop_anim_gen = anim_gen;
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
        let fg = self.icon_color.unwrap_or_else(|| match self.variant {
            IconButtonVariant::Plain { active: true } => accent,
            IconButtonVariant::Plain { active: false } => {
                theme::text_primary().opacity(0.73 + 0.27 * h.clamp(0.0, 1.0))
            }
            IconButtonVariant::SolidPrimary | IconButtonVariant::SolidAccent => theme::base_bg(),
            IconButtonVariant::Tinted => accent,
            IconButtonVariant::Ghost | IconButtonVariant::Subtle => {
                if h > 0.35 {
                    theme::text_primary()
                } else {
                    theme::text_secondary()
                }
            }
        });
        let base_icon = icons::icon(self.icon, self.icon_size, fg);
        let icon_el: AnyElement = if let Some(anim_gen) = self.pop_anim_gen {
            div()
                .child(base_icon)
                .with_animation(
                    ("icon-btn-pop", anim_gen),
                    Animation::new(motion::DURATION_FAST).with_easing(motion::ease_out_strong),
                    |el, t| el.opacity(0.45 + 0.55 * t),
                )
                .into_any_element()
        } else {
            base_icon.into_any_element()
        };
        self.render_with_icon(app, cx, on_click, icon_el)
    }

    pub fn render_with_icon(
        self,
        app: &VasyanApp,
        cx: &Context<VasyanApp>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
        icon_el: AnyElement,
    ) -> AnyElement {
        let hk = motion::hover_key(&self.id);
        let h = app.hover_val(hk);
        let p = if app.reduced_motion {
            0.0
        } else {
            app.press_val(hk)
        };
        let accent = theme::rgb_f32(app.accent_rgb, 1.0);

        let bg = match self.variant {
            IconButtonVariant::Plain { .. } => gpui::transparent_black(),
            IconButtonVariant::Ghost => theme::hex_alpha(0xFFFFFF, 0.11 * h + 0.08 * p),
            IconButtonVariant::Subtle => theme::hex_alpha(0xFFFFFF, 0.08 + 0.10 * h + 0.07 * p),
            IconButtonVariant::Tinted => accent.opacity(0.22 + 0.08 * h + 0.08 * p),
            IconButtonVariant::SolidPrimary => {
                theme::text_primary().opacity(1.0 - 0.10 * h - 0.12 * p)
            }
            IconButtonVariant::SolidAccent => accent.opacity(0.88 + 0.12 * h - 0.12 * p),
        };

        let inset = px(2.0 * p);
        let stop = self.stop_propagation;
        div()
            .id(self.id)
            .w(px(self.size))
            .h(px(self.size))
            .flex_none()
            .rounded_full()
            .relative()
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .on_hover(cx.listener(move |this, hovered, window, cx| {
                this.set_hover(hk, *hovered, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if stop {
                        cx.stop_propagation();
                    }
                    this.set_pressed(hk, cx);
                }),
            )
            .on_click(move |ev, window, app_cx| {
                if stop {
                    app_cx.stop_propagation();
                }
                on_click(ev, window, app_cx);
            })
            .when(!matches!(self.variant, IconButtonVariant::Plain { .. }), |el| el.child(
                div()
                    .absolute()
                    .top(inset)
                    .bottom(inset)
                    .left(inset)
                    .right(inset)
                    .rounded_full()
                    .bg(bg)
                    .when(self.active_border, |el| {
                        let border_color = match self.variant {
                            IconButtonVariant::Tinted => accent.opacity(0.45 + 0.20 * h),
                            IconButtonVariant::SolidPrimary | IconButtonVariant::SolidAccent => {
                                theme::hex_alpha(0xFFFFFF, 0.35 + 0.20 * h)
                            }
                            _ => theme::hex_alpha(0xFFFFFF, 0.14 + 0.14 * h),
                        };
                        el.border_1().border_color(border_color)
                    }),
            ))
            .child(div().relative().opacity(1.0 - 0.18 * p).child(icon_el))
            .when_some(self.indicator_dot, |el, visible| {
                el.when(visible, |el| {
                    el.child(
                        div()
                            .absolute()
                            .bottom(px(3.0))
                            .left(px((self.size - 4.0) * 0.5))
                            .w(px(4.0))
                            .h(px(4.0))
                            .rounded_full()
                            .bg(accent),
                    )
                })
            })
            .when(self.corner_dot, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(7.0))
                        .right(px(7.0))
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(accent),
                )
            })
            .into_any_element()
    }
}
