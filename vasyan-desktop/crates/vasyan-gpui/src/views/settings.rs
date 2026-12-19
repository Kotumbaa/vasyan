use crate::app::VasyanApp;
use crate::theme::{self, FONT_FAMILY};
use crate::views::badge::StatusDot;
use crate::views::button::GlassButton;
use crate::views::scroll_area::smooth_scroll_container;
use crate::views::surface::GlassSurface;
use gpui::{AnyElement, Context, div, prelude::*, px};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let (cache_count, cache_bytes) = app.cache_stats;
    let cache_mb = cache_bytes as f64 / (1024.0 * 1024.0);

    smooth_scroll_container(
        "settings-scroll",
        &app.settings_scroll,
        |this| &mut this.settings_scroll,
        cx,
    )
    .size_full()
    .pr_2()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .w_full()
                .max_w(px(960.0))
                .mx_auto()
                .flex()
                .flex_col()
                .gap_5()
                .pb(px(112.0))
                .child(
                    div()
                        .text_size(px(theme::TEXT_TITLE))
                        .line_height(gpui::relative(theme::LEADING_TIGHT))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::text_primary())
                        .child("Настройки"),
                )
                .child(
                    GlassSurface::settings_card(16.0).w_full().render(
                        app,
                        div()
                            .p_5()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child("Приоритет источника аудио"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        GlassButton::new("pref-yt", "YouTube (по умолчанию)")
                                            .selected(app.preferred_platform == "youtube")
                                            .render(
                                                app,
                                                cx,
                                                cx.listener(|this, _, _, cx| {
                                                    this.set_preferred_platform(
                                                        "youtube".to_string(),
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    )
                                    .child(
                                        GlassButton::new("pref-sc", "SoundCloud")
                                            .selected(app.preferred_platform == "soundcloud")
                                            .render(
                                                app,
                                                cx,
                                                cx.listener(|this, _, _, cx| {
                                                    this.set_preferred_platform(
                                                        "soundcloud".to_string(),
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .pt_2()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme::text_primary())
                                                    .child("Плавный переход между треками"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme::text_secondary())
                                                    .child(match app.last_startup_ms {
                                                        Some(ms) => format!(
                                                            "Мягкое нарастание при переключении · последний старт: {ms} мс"
                                                        ),
                                                        None => "Мягкое нарастание громкости при старте и переключении треков".to_string(),
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(
                                                GlassButton::new("fade-on", "Включён")
                                                    .selected(app.smooth_transition)
                                                    .render(
                                                        app,
                                                        cx,
                                                        cx.listener(|this, _, _, cx| {
                                                            this.set_smooth_transition(true, cx);
                                                        }),
                                                    ),
                                            )
                                            .child(
                                                GlassButton::new("fade-off", "Выключен")
                                                    .selected(!app.smooth_transition)
                                                    .render(
                                                        app,
                                                        cx,
                                                        cx.listener(|this, _, _, cx| {
                                                            this.set_smooth_transition(false, cx);
                                                        }),
                                                    ),
                                            ),
                                    ),
                            ),
                    ),
                )
                .child(
                    GlassSurface::settings_card(16.0).w_full().render(
                        app,
                        div().p_5().flex().flex_wrap().items_center().gap_2()
                            .child(div().flex_1().text_color(theme::text_primary()).child("Моя волна"))
                            .children([
                                ("wave-familiar", "Больше знакомого", 0.2_f32),
                                ("wave-balanced", "Баланс", 0.5),
                                ("wave-new", "Больше открытий", 0.8),
                            ].into_iter().map(|(id, label, value)| {
                                GlassButton::new(id, label)
                                    .selected((app.wave_exploration - value).abs() < 0.01)
                                    .render(app, cx, cx.listener(move |this, _, _, cx| {
                                        this.wave_exploration = value;
                                        this.save_settings();
                                        cx.notify();
                                    }))
                            })),
                    ),
                )
                .child(render_youtube_oauth_card(app, cx))
                .child(render_network_diagnostics_card(app, cx))
                .child(
                    GlassSurface::settings_card(16.0).w_full().render(
                        app,
                        div()
                            .p_5()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme::text_primary())
                                            .child("Аудиокэш на диске"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme::text_secondary())
                                            .child(format!(
                                                "Сохранено треков: {cache_count} ({cache_mb:.1} МБ, лимит {} МБ)",
                                                app.cache_max_mb
                                            )),
                                    ),
                            )
                            .child(
                                GlassButton::new("clear-cache-btn", "Очистить кэш").render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.clear_audio_cache_async(cx);
                                    }),
                                ),
                            ),
                    ),
                )
                .child(
                    GlassSurface::settings_card(16.0).w_full().render(
                        app,
                        div()
                            .p_5()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child("Движение и анимации"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_secondary())
                                    .child("Уменьшение движения заменяет пространственные пружины и инерцию на мягкие переходы прозрачности"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        GlassButton::new("rm-off", "Плавные анимации")
                                            .selected(!app.reduced_motion)
                                            .render(
                                                app,
                                                cx,
                                                cx.listener(|this, _, _, cx| {
                                                    this.set_reduced_motion(false, cx);
                                                }),
                                            ),
                                    )
                                    .child(
                                        GlassButton::new("rm-on", "Уменьшение движения")
                                            .selected(app.reduced_motion)
                                            .render(
                                                app,
                                                cx,
                                                cx.listener(|this, _, _, cx| {
                                                    this.set_reduced_motion(true, cx);
                                                }),
                                            ),
                                    ),
                            ),
                    ),
                )
                .child(
                    GlassSurface::settings_card(16.0).w_full().render(
                        app,
                        div()
                            .p_5()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child("LAN Connect"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_secondary())
                                    .child(format!(
                                        "Устройство: {} · UDP {} · WS {}",
                                        app.lan.device_name(),
                                        vasyan_core::lan_connect::LAN_DISCOVERY_PORT,
                                        vasyan_core::lan_connect::LAN_WS_PORT
                                    )),
                            )
                            .when(app.lan_peers.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::text_muted())
                                        .child("Нет подключённых устройств в локальной сети"),
                                )
                            })
                            .children(app.lan_peers.iter().map(|peer| {
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded_xl()
                                    .bg(theme::hex_alpha(0xFFFFFF, 0.05))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(StatusDot::new(true, 7.0))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme::text_primary())
                                                    .child(peer.device_name.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme::text_muted())
                                            .child(peer.platform.clone()),
                                    )
                            })),
                    ),
                ),
        )
        .into_any_element()
}

fn render_network_diagnostics_card(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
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
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child("Диагностика подключения"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_secondary())
                                    .child("Проверка DNS, сервера Vasyan, YouTube и SoundCloud без передачи паролей и токенов"),
                            ),
                    )
                    .child(
                        GlassButton::new(
                            "settings-run-diag",
                            if app.diag_running {
                                "Проверка…"
                            } else {
                                "Проверить"
                            },
                        )
                        .render(
                            app,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.run_network_diagnostics(cx);
                            }),
                        ),
                    ),
            )
            .when(!app.diag_results.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .children(app.diag_results.iter().map(|item| {
                            div()
                                .px_3()
                                .py_2()
                                .rounded_xl()
                                .bg(theme::hex_alpha(0xFFFFFF, 0.05))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(StatusDot::new(item.ok, 7.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme::text_primary())
                                                .child(item.name.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(if item.ok {
                                            theme::text_secondary()
                                        } else {
                                            theme::text_muted()
                                        })
                                        .child(format!(
                                            "{} · {} мс",
                                            item.detail, item.latency_ms
                                        )),
                                )
                        })),
                )
            }),
    )
}

fn render_youtube_oauth_card(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let mut card = div()
        .p_5()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(StatusDot::new(app.yt_oauth_signed_in, 7.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme::text_primary())
                                        .child("Аккаунт YouTube (TV OAuth)"),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_secondary())
                                .child(if app.yt_oauth_signed_in {
                                    "Подключён — используется для обхода бот-чека и 403 через TVHTML5"
                                } else {
                                    "Снимает «Sign in to confirm you're not a bot» при воспроизведении с YouTube"
                                }),
                        ),
                )
                .when(app.yt_oauth_signed_in, |el| {
                    el.child(
                        GlassButton::new("yt-oauth-logout", "Отключить").render(
                            app,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.sign_out_youtube_oauth(cx);
                            }),
                        ),
                    )
                })
                .when(!app.yt_oauth_signed_in && app.yt_oauth_device.is_none(), |el| {
                    let label = if app.yt_oauth_loading {
                        "Запрос кода..."
                    } else {
                        "Войти в YouTube"
                    };
                    el.child(
                        GlassButton::new("yt-oauth-login", label).render(
                            app,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.start_youtube_oauth(cx);
                            }),
                        ),
                    )
                }),
        );

    if let Some(ref info) = app.yt_oauth_device {
        let code_for_copy = info.user_code.clone();
        let url_for_open = info.verification_url.clone();
        card = card.child(
            div()
                .p_4()
                .rounded_xl()
                .bg(theme::hex_alpha(0xFFFFFF, 0.05))
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_secondary())
                        .child(format!(
                            "Откройте {} и введите код подтверждения:",
                            info.verification_url
                        )),
                )
                .child(
                    div()
                        .text_xl()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::text_primary())
                        .child(info.user_code.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            GlassButton::new("yt-oauth-copy", "Скопировать код").render(
                                app,
                                cx,
                                cx.listener(move |_, _, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        code_for_copy.clone(),
                                    ));
                                }),
                            ),
                        )
                        .child(
                            GlassButton::new("yt-oauth-open", "Открыть страницу").render(
                                app,
                                cx,
                                cx.listener(move |_, _, _, _| {
                                    VasyanApp::open_external_url(&url_for_open);
                                }),
                            ),
                        )
                        .child(
                            GlassButton::new("yt-oauth-cancel", "Отмена").render(
                                app,
                                cx,
                                cx.listener(|this, _, _, cx| {
                                    this.cancel_youtube_oauth(cx);
                                }),
                            ),
                        ),
                ),
        );
    }

    if let Some(ref err) = app.yt_oauth_error {
        card = card.child(
            div()
                .text_xs()
                .text_color(theme::hex_alpha(0xFF9A9A, 0.95))
                .child(err.clone()),
        );
    }

    GlassSurface::settings_card(16.0)
        .w_full()
        .render(app, card)
        .into_any_element()
}
