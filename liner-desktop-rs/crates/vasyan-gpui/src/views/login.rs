use crate::app::VasyanApp;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components;
use crate::win32_window;
use gpui::{AnyElement, Context, MouseButton, Window, WindowControlArea, div, img, prelude::*, px};

pub fn render(app: &VasyanApp, window: &Window, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let can_submit = !app.login_loading;

    div()
        .size_full()
        .bg(theme::base_bg())
        .flex()
        .flex_col()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .w_full()
                .h(px(36.0))
                .px_3()
                .flex()
                .items_center()
                .child(
                    div()
                        .id("login-titlebar-drag")
                        .flex_1()
                        .h_full()
                        .window_control_area(WindowControlArea::Drag)
                        .on_mouse_down(MouseButton::Left, |ev, _, cx| {
                            cx.stop_propagation();
                            if ev.click_count >= 2 {
                                win32_window::toggle_maximize();
                            } else {
                                win32_window::start_drag();
                            }
                        }),
                )
                .child(components::titlebar_controls(app, window, cx)),
        )
        .child(
            div()
                .flex_1()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(380.0))
                        .p_8()
                        .rounded_2xl()
                        .bg(theme::surface_glass(0.85))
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
                            el.child(
                                div()
                                    .w_full()
                                    .px_3()
                                    .py_2()
                                    .rounded_xl()
                                    .bg(theme::hex_alpha(0xE05252, 0.16))
                                    .text_xs()
                                    .text_color(theme::hex_alpha(0xFF9A9A, 1.0))
                                    .child(err.clone()),
                            )
                        })
                        .child(
                            div()
                                .id("login-submit")
                                .w_full()
                                .h(px(44.0))
                                .rounded_xl()
                                .bg(if can_submit {
                                    accent
                                } else {
                                    accent.opacity(0.45)
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::hex_alpha(0x0D0F14, 1.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.92))
                                .active(|s| s.opacity(0.82))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.submit_login(cx);
                                }))
                                .child(if app.login_loading {
                                    "Вход..."
                                } else {
                                    "Войти"
                                }),
                        ),
                ),
        )
        .into_any_element()
}
