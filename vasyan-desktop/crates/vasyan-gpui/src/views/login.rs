use crate::app::VasyanApp;
use crate::theme::{self, FONT_FAMILY};
use crate::views::button::{ButtonSize, ButtonVariant, GlassButton};
use crate::views::feedback::AlertBanner;
use crate::views::surface::GlassSurface;
use crate::views::titlebar::Titlebar;
use gpui::{AnyElement, Context, Window, div, img, prelude::*, px};

pub fn render(app: &VasyanApp, window: &Window, cx: &Context<VasyanApp>) -> AnyElement {
    div()
        .size_full()
        .bg(theme::base_bg())
        .flex()
        .flex_col()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .px_3()
                .child(Titlebar::render(app, "login-titlebar-drag", window, cx)),
        )
        .child(
            div()
                .flex_1()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    GlassSurface::settings_card(16.0)
                        .w_px(380.0)
                        .tint_alpha(0.85)
                        .render(
                            app,
                            div()
                                .p_8()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_5()
                                .when_some(app.logo_image.clone(), |el, logo| {
                                    el.child(img(logo).w(px(64.0)).h(px(64.0)).rounded_2xl())
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_2xl()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(theme::text_primary())
                                                .child("vasyan"),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(theme::text_secondary())
                                                .child("Войдите в аккаунт для прослушивания музыки"),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap_3()
                                        .child(app.email_input.clone())
                                        .child(app.password_input.clone()),
                                )
                                .when_some(app.login_error.as_ref(), |el, err| {
                                    el.child(AlertBanner::error(err.clone()))
                                })
                                .child(
                                    GlassButton::new(
                                        "login-submit",
                                        if app.login_loading {
                                            "Вход..."
                                        } else {
                                            "Войти"
                                        },
                                    )
                                    .variant(ButtonVariant::Primary)
                                    .size(ButtonSize::Lg)
                                    .full_width()
                                    .render(
                                        app,
                                        cx,
                                        cx.listener(|this, _, _, cx| {
                                            this.submit_login(cx);
                                        }),
                                    ),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
