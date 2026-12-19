use crate::app::VasyanApp;
use crate::theme::{self, FONT_FAMILY};
use crate::views::badge::StatusDot;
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
                                                .text_size(px(theme::TEXT_HERO))
                                                .line_height(gpui::relative(theme::LEADING_TIGHT))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(theme::text_primary())
                                                .child("vasyan"),
                                        )
                                        .child(
                                            div()
                                                .font_family(theme::FONT_META)
                                                .text_size(px(theme::TEXT_SECONDARY))
                                                .line_height(gpui::relative(theme::LEADING_NORMAL))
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
                                    el.child(AlertBanner::error(err.clone())).child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .gap_2()
                                            .when(app.register_ambiguous, |row| {
                                                row.child(
                                                    div().flex_1().child(
                                                        GlassButton::new(
                                                            "login-try-signin",
                                                            "Попробовать войти",
                                                        )
                                                        .variant(ButtonVariant::Selected)
                                                        .size(ButtonSize::Sm)
                                                        .full_width()
                                                        .render(
                                                            app,
                                                            cx,
                                                            cx.listener(|this, _, _, cx| {
                                                                this.try_login_after_register_error(
                                                                    cx,
                                                                );
                                                            }),
                                                        ),
                                                    ),
                                                )
                                            })
                                            .when(!app.register_ambiguous, |row| {
                                                row.child(
                                                    div().flex_1().child(
                                                        GlassButton::new(
                                                            "login-retry",
                                                            "Повторить",
                                                        )
                                                        .variant(ButtonVariant::Selected)
                                                        .size(ButtonSize::Sm)
                                                        .full_width()
                                                        .render(
                                                            app,
                                                            cx,
                                                            cx.listener(|this, _, _, cx| {
                                                                this.submit_login(cx);
                                                            }),
                                                        ),
                                                    ),
                                                )
                                            })
                                            .child(
                                                GlassButton::new(
                                                    "login-diag",
                                                    if app.diag_running {
                                                        "Проверка…"
                                                    } else {
                                                        "Проверить связь"
                                                    },
                                                )
                                                .size(ButtonSize::Sm)
                                                .render(
                                                    app,
                                                    cx,
                                                    cx.listener(|this, _, _, cx| {
                                                        this.run_network_diagnostics(cx);
                                                    }),
                                                ),
                                            ),
                                    )
                                })
                                .when(!app.diag_results.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .w_full()
                                            .p_2p5()
                                            .rounded_xl()
                                            .bg(theme::hex_alpha(0xFFFFFF, 0.04))
                                            .flex()
                                            .flex_col()
                                            .gap_1p5()
                                            .children(app.diag_results.iter().map(|item| {
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .child(StatusDot::new(item.ok, 6.0))
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(theme::text_primary())
                                                                    .child(item.name.clone()),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(theme::text_muted())
                                                            .child(format!(
                                                                "{} · {} мс",
                                                                item.detail, item.latency_ms
                                                            )),
                                                    )
                                            })),
                                    )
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
