use crate::app::VasyanApp;
use crate::theme::{self, FONT_FAMILY};
use crate::views::button::{ButtonSize, ButtonVariant, GlassButton};
use crate::views::feedback::AlertBanner;
use crate::views::surface::GlassSurface;
use crate::views::titlebar::Titlebar;
use gpui::{AnyElement, Context, Window, div, img, prelude::*, px};

pub fn render(app: &VasyanApp, window: &Window, cx: &Context<VasyanApp>) -> AnyElement {
    let submit = match (app.registering, app.login_loading) {
        (true, true) => "Создаём аккаунт…",
        (true, false) => "Создать аккаунт",
        (false, true) => "Входим…",
        (false, false) => "Войти",
    };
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
                        .w_px(400.0)
                        .tint_alpha(0.85)
                        .render(
                            app,
                            div()
                                .p_6()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_3()
                                .when_some(app.logo_image.clone(), |el, logo| {
                                    el.child(img(logo).w(px(48.0)).h(px(48.0)).rounded_2xl())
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
                                                .child(if app.registering {
                                                    "Регистрация в vasyan"
                                                } else {
                                                    "Войдите, чтобы слушать музыку"
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap_3()
                                        .child(app.email_input.clone())
                                        .when(app.registering, |el| el.child(app.username_input.clone()))
                                        .child(app.password_input.clone()),
                                )
                                .when(app.registering, |el| {
                                    el.child(
                                        div()
                                            .w_full()
                                            .text_xs()
                                            .text_color(theme::text_secondary())
                                            .child("Для имени подойдут 3–24 латинские буквы, цифры и знак _. Новый профиль публичный."),
                                    )
                                })
                                .when_some(app.login_error.as_ref(), |el, err| {
                                    el.child(AlertBanner::error(err.clone()))
                                })
                                .child(
                                    GlassButton::new("login-submit", submit)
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
                                )
                                .child(
                                    GlassButton::new(
                                        "login-switch",
                                        if app.registering { "Уже есть аккаунт? Войти" } else { "Регистрация" },
                                    )
                                    .full_width()
                                    .render(
                                        app,
                                        cx,
                                        cx.listener(|this, _, _, cx| this.toggle_registration(cx)),
                                    ),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
