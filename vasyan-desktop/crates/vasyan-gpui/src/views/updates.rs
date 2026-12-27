use super::button::{ButtonSize, ButtonVariant, GlassButton};
use super::surface::GlassSurface;
use crate::app::{
    VasyanApp,
    updates::{Status, VERSION},
};
use crate::theme;
use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px, relative};
use vasyan_core::updater::UpdateChannel;

pub fn settings(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let updates = &app.updates;
    let summary = match &updates.status {
        Status::Idle => "Проверяем новые версии при запуске.".into(),
        Status::Checking => "Проверяем выпуски на GitHub…".into(),
        Status::Current => "В этом канале нет более новой версии.".into(),
        Status::Available(u) => format!("Доступна версия {}", u.version),
        Status::Downloading(p) => format!("Загрузка обновления · {p}%"),
        Status::Installing => "Подготовка к перезапуску…".into(),
        Status::Error(message) => message.clone(),
    };
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .children(
            [
                ("channel-stable", "Стабильный", UpdateChannel::Stable),
                ("channel-beta", "Бета", UpdateChannel::Beta),
            ]
            .into_iter()
            .map(|(id, title, channel)| {
                GlassButton::new(id, title)
                    .selected(updates.channel == channel)
                    .size(ButtonSize::Sm)
                    .render(
                        app,
                        cx,
                        cx.listener(move |app, _, _, cx| app.select_update_channel(channel, cx)),
                    )
            }),
        )
        .when(!matches!(updates.status, Status::Checking), |el| {
            el.child(
                GlassButton::new("check-updates", "Проверить обновления")
                    .size(ButtonSize::Sm)
                    .render(
                        app,
                        cx,
                        cx.listener(|app, _, _, cx| app.check_updates(true, cx)),
                    ),
            )
        });
    GlassSurface::settings_card(16.0).w_full().render(
        app,
        div()
            .p_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_primary())
                            .child("Обновления"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_secondary())
                            .child(format!("vasyan {VERSION}")),
                    ),
            )
            .when(!updates.status.installing(), |el| el.child(actions))
            .child(
                div()
                    .text_xs()
                    .text_color(theme::text_secondary())
                    .child(summary),
            ),
    )
}

pub fn panel(app: &VasyanApp, window: &Window, cx: &Context<VasyanApp>) -> Option<AnyElement> {
    let state = &app.updates;
    let p = state.spring.value.clamp(0.0, 1.0);
    if p < 0.001 {
        return None;
    }
    let viewport = window.viewport_size();
    let width = (f32::from(viewport.width) - 32.0).min(384.0);
    let height = f32::from(viewport.height);
    if height < 300.0 || width < 290.0 {
        return None;
    }
    let bottom = if app.logged_in && height >= 450.0 {
        124.0
    } else {
        16.0
    };
    let title = match &state.status {
        Status::Checking => "Проверяем обновления…".into(),
        Status::Current => format!("Установлена последняя версия · {VERSION}"),
        Status::Available(update) => format!("Доступна версия {}", update.version),
        Status::Downloading(100) => "Проверяем пакет…".into(),
        Status::Downloading(percent) => format!("Загрузка обновления · {percent}%"),
        Status::Installing => "Подготовка к перезапуску…".into(),
        Status::Error(_) => "Обновление vasyan".into(),
        _ => return None,
    };
    let mut body = div()
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .font_family(theme::FONT_FAMILY)
        .text_sm()
        .text_color(theme::text_primary())
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .line_clamp(2)
                .child(title),
        );
    match &state.status {
        Status::Current => {
            body = body.child(div().flex().justify_end().child(
                GlassButton::new("update-done", "Готово").render(
                    app, cx, cx.listener(|app, _, _, cx| app.dismiss_update(cx)),
                ),
            ));
        }
        Status::Available(update) => {
            let subtitle = format!(
                "{:.1} МБ · После установки vasyan перезапустится",
                update.size_mb()
            );
            body = body
                .when(!update.notes.is_empty(), |el| {
                    el.child(
                        div()
                            .id("update-notes")
                            .max_h(px((height - bottom - 200.0).clamp(48.0, 148.0)))
                            .overflow_y_scroll()
                            .text_color(theme::text_secondary())
                            .child(update.notes.clone()),
                    )
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_secondary())
                        .child(subtitle),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(GlassButton::new("update-later", "Позже").render(
                            app,
                            cx,
                            cx.listener(|app, _, _, cx| app.dismiss_update(cx)),
                        ))
                        .child(
                            GlassButton::new("update-install", "Обновить")
                                .variant(ButtonVariant::Primary)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|app, _, _, cx| app.install_update(cx)),
                                ),
                        ),
                );
        }
        Status::Downloading(percent) => {
            let accent = theme::rgb_f32(app.accent_rgb, 1.0);
            body = body.child(
                div()
                    .w_full()
                    .h(px(4.0))
                    .rounded_full()
                    .bg(accent.opacity(0.18))
                    .child(
                        div()
                            .w(relative(f32::from(*percent) / 100.0))
                            .h_full()
                            .rounded_full()
                            .bg(accent),
                    ),
            );
        }
        Status::Error(message) => {
            body = body
                .child(
                    div()
                        .text_color(theme::text_secondary())
                        .child(message.clone()),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(GlassButton::new("update-close", "Закрыть").render(
                            app,
                            cx,
                            cx.listener(|app, _, _, cx| app.dismiss_update(cx)),
                        ))
                        .child(GlassButton::new("update-retry", "Повторить").render(
                            app,
                            cx,
                            cx.listener(|app, _, _, cx| app.check_updates(true, cx)),
                        )),
                );
        }
        _ => {}
    }
    let dy = if app.reduced_motion {
        0.0
    } else {
        8.0 * (1.0 - p)
    };
    Some(
        div()
            .absolute()
            .right(px(16.0))
            .bottom(px(bottom - dy))
            .opacity(p)
            .child(
                GlassSurface::liquid(18.0)
                    .occlude("update-panel")
                    .w_px(width)
                    .blur_radius(28.0)
                    .border_alpha(0.0)
                    .tint_alpha(0.9)
                    .render(app, body),
            )
            .into_any_element(),
    )
}
