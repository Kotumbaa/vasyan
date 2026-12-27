//! Единый компонент поверхности/контейнера (`GlassSurface`):
//! - `LiquidGlass`: реальный `backdrop_blur`, градиентный блеск под цвет обложки, верхний блик, рамка и тень;
//! - `Card` / `SettingsCard`: лёгкие полупрозрачные карточки без `backdrop_blur` (безопасно для кнопок с собственным блюром внутри).

use crate::app::VasyanApp;
use crate::theme;
use gpui::{
    AnyElement, BoxShadow, SharedString, div, linear_color_stop, linear_gradient, point,
    prelude::*, px,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SurfaceVariant {
    LiquidGlass,
    Card,
    SettingsCard,
}

pub struct GlassSurface {
    variant: SurfaceVariant,
    radius: f32,
    blur_radius: f32,
    tint_mix: f32,
    tint_alpha: f32,
    border_alpha: f32,
    bottom_reflection: bool,
    shadow_enabled: bool,
    shadow_offset_x: f32,
    width: Option<f32>,
    height: Option<f32>,
    full_width: bool,
    full_height: bool,
    flex_none: bool,
    occlude_id: Option<SharedString>,
}

impl GlassSurface {
    pub fn liquid(radius: f32) -> Self {
        Self {
            variant: SurfaceVariant::LiquidGlass,
            radius,
            blur_radius: 26.0,
            tint_mix: 0.56,
            tint_alpha: 0.34,
            border_alpha: 0.14,
            bottom_reflection: false,
            shadow_enabled: false,
            shadow_offset_x: 0.0,
            width: None,
            height: None,
            full_width: false,
            full_height: false,
            flex_none: false,
            occlude_id: None,
        }
    }

    pub fn card(radius: f32) -> Self {
        Self {
            variant: SurfaceVariant::Card,
            radius,
            blur_radius: 0.0,
            tint_mix: 0.0,
            tint_alpha: 0.04,
            border_alpha: 0.0,
            bottom_reflection: false,
            shadow_enabled: false,
            shadow_offset_x: 0.0,
            width: None,
            height: None,
            full_width: true,
            full_height: false,
            flex_none: false,
            occlude_id: None,
        }
    }

    pub fn settings_card(radius: f32) -> Self {
        Self {
            variant: SurfaceVariant::SettingsCard,
            radius,
            blur_radius: 0.0,
            tint_mix: 0.0,
            tint_alpha: 0.68,
            border_alpha: 0.0,
            bottom_reflection: false,
            shadow_enabled: false,
            shadow_offset_x: 0.0,
            width: None,
            height: None,
            full_width: false,
            full_height: false,
            flex_none: false,
            occlude_id: None,
        }
    }

    pub fn blur_radius(mut self, blur: f32) -> Self {
        self.blur_radius = blur;
        self
    }

    pub fn tint_alpha(mut self, alpha: f32) -> Self {
        self.tint_alpha = alpha;
        self
    }

    pub fn border_alpha(mut self, alpha: f32) -> Self {
        self.border_alpha = alpha;
        self
    }

    pub fn bottom_reflection(mut self) -> Self {
        self.bottom_reflection = true;
        self
    }

    pub fn shadow_offset_x(mut self, dx: f32) -> Self {
        self.shadow_offset_x = dx;
        self
    }

    pub fn no_shadow(mut self) -> Self {
        self.shadow_enabled = false;
        self
    }

    pub fn w_px(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn h_px(mut self, h: f32) -> Self {
        self.height = Some(h);
        self
    }

    pub fn w_full(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn h_full(mut self) -> Self {
        self.full_height = true;
        self
    }

    pub fn flex_none(mut self) -> Self {
        self.flex_none = true;
        self
    }

    pub fn occlude(mut self, id: impl Into<SharedString>) -> Self {
        self.occlude_id = Some(id.into());
        self
    }

    pub fn render(self, app: &VasyanApp, content: impl IntoElement) -> AnyElement {
        match self.variant {
            SurfaceVariant::Card => div()
                .when(self.full_width, |el| el.w_full())
                .when_some(self.width, |el, w| el.w(px(w)))
                .when_some(self.height, |el, h| el.h(px(h)))
                .rounded(px(self.radius))
                .bg(theme::hex_alpha(0xFFFFFF, self.tint_alpha))
                .child(content)
                .into_any_element(),
            SurfaceVariant::SettingsCard => div()
                .when(self.full_width, |el| el.w_full())
                .when_some(self.width, |el, w| el.w(px(w)))
                .when_some(self.height, |el, h| el.h(px(h)))
                .rounded(px(self.radius))
                .bg(theme::surface_glass(self.tint_alpha))
                .child(content)
                .into_any_element(),
            SurfaceVariant::LiquidGlass => {
                // AppKit blurs the desktop, not other GPUI layers. Keep the text
                // behind floating controls from competing with their labels.
                let tint_alpha = if cfg!(target_os = "macos") && self.occlude_id.is_some() {
                    let density = ((app.window_alpha.value - 0.78) / 0.22).clamp(0.0, 1.0);
                    self.tint_alpha.max(0.94 + 0.06 * density)
                } else {
                    self.tint_alpha
                };
                let tint_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, self.tint_mix);
                let top_rgb = theme::blend_rgb(tint_rgb, app.accent_rgb, 0.12);
                let bottom_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.40);
                let r = self.radius;

                let base = div()
                    .when(self.full_width, |el| el.w_full())
                    .when(self.full_height, |el| el.h_full())
                    .when_some(self.width, |el, w| el.w(px(w)))
                    .when_some(self.height, |el, h| el.h(px(h)))
                    .when(self.flex_none, |el| el.flex_none())
                    .rounded(px(r))
                    .relative()
                    .overflow_hidden()
                    .border_1()
                    .border_color(theme::hex_alpha(0xFFFFFF, self.border_alpha))
                    .when(self.shadow_enabled, |el| {
                        el.shadow(vec![
                            BoxShadow {
                                color: theme::hex_alpha(0x000000, 0.34),
                                offset: point(px(self.shadow_offset_x), px(8.0)),
                                blur_radius: px(20.0),
                                spread_radius: px(0.0),
                            },
                            BoxShadow {
                                color: theme::hex_alpha(0x000000, 0.18),
                                offset: point(px(0.0), px(2.0)),
                                blur_radius: px(6.0),
                                spread_radius: px(0.0),
                            },
                        ])
                    })
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(r))
                            .bg(gpui::backdrop_blur(
                                theme::rgb_f32(tint_rgb, tint_alpha),
                                self.blur_radius,
                            )),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(r))
                            .bg(linear_gradient(
                                160.0,
                                linear_color_stop(theme::rgb_f32(top_rgb, 0.18), 0.0),
                                linear_color_stop(theme::rgb_f32(bottom_rgb, 0.32), 1.0),
                            )),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(r))
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.06), 0.0),
                                linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.14),
                            )),
                    )
                    .when(self.bottom_reflection, |el| {
                        el.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(px(r))
                                .bg(linear_gradient(
                                    0.0,
                                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.05), 0.0),
                                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.12),
                                )),
                        )
                    })
                    .child(div().relative().size_full().child(content));

                if let Some(id) = self.occlude_id {
                    base.id(id).occlude().into_any_element()
                } else {
                    base.into_any_element()
                }
            }
        }
    }
}
