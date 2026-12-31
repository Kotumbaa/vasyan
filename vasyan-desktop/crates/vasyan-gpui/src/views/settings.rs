use crate::app::navigation::GLASS_SLIDER_SPECS;
use crate::app::VasyanApp;
use crate::theme::{self, FONT_FAMILY};
use crate::views::badge::StatusDot;
use crate::views::button::GlassButton;
use crate::views::scroll_area::smooth_scroll_container;
use crate::views::slider::GlassSlider;
use crate::views::surface::GlassSurface;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let (cache_count, cache_bytes) = app.cache_stats;
    let cache_mb = cache_bytes as f64 / (1024.0 * 1024.0);
    #[cfg(any(windows, target_os = "macos"))]
    let update_card = Some(super::updates::settings(app, cx));
    #[cfg(not(any(windows, target_os = "macos")))]
    let update_card: Option<AnyElement> = None;
    #[cfg(target_os = "macos")]
    let sleep_timer = Some(sleep_timer_row(app, cx));
    #[cfg(not(target_os = "macos"))]
    let sleep_timer: Option<AnyElement> = None;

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
                .children(update_card)
                .when(cfg!(target_os = "macos"), |el| el.child(mac_material(app, cx)))
                .child(render_server_mode_card(app, cx))
                .when(cfg!(windows), |el| el.child(render_liquid_glass_tuner_card(app, cx)))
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
                                    )
                                    .child(
                                        GlassButton::new("pref-ym", "Яндекс Музыка")
                                            .selected(app.preferred_platform == "yandex")
                                            .render(
                                                app,
                                                cx,
                                                cx.listener(|this, _, _, cx| {
                                                    this.set_preferred_platform(
                                                        "yandex".to_string(),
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
                                                    .child("Переход между треками"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme::text_secondary())
                                                    .child(match app.last_startup_ms {
                                                        Some(ms) => format!(
                                                            "Плавное сведение соседних треков · старт за {ms} мс"
                                                        ),
                                                        None => "Плавное сведение соседних треков".to_string(),
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(
                                                GlassButton::new("fade-on", "Crossfade")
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
                            )
                            .children(sleep_timer),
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
                // TVHTML5 (OAuth) temporarily disabled in innertube.rs.
                // .child(render_youtube_oauth_card(app, cx))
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
                .child(render_yandex_music_card(app, cx))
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

fn render_yandex_music_card(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let status_text = if app.yandex_connected {
        match app.yandex_account_label.as_deref() {
            Some(label) => format!("Подключена · {label}"),
            None => "Подключена".to_string(),
        }
    } else {
        "Не подключена · токен хранится только локально".to_string()
    };

    let mut body = div()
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
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(StatusDot::new(app.yandex_connected, 7.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme::text_primary())
                                        .child("Яндекс Музыка (FLAC)"),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_secondary())
                                .child(status_text),
                        ),
                )
                .when(app.yandex_connected, |el| {
                    el.child(
                        GlassButton::new("ym-disconnect-btn", "Отключить").render(
                            app,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.disconnect_yandex_music(cx);
                            }),
                        ),
                    )
                }),
        );

    if !app.yandex_connected {
        body = body
            .child(app.yandex_token_input.clone())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        GlassButton::new(
                            "ym-connect-btn",
                            if app.yandex_loading {
                                "Проверка…"
                            } else {
                                "Подключить"
                            },
                        )
                        .selected(true)
                        .render(
                            app,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.submit_yandex_token(cx);
                            }),
                        ),
                    )
                    .child(
                        GlassButton::new("ym-get-token-btn", "Получить токен").render(
                            app,
                            cx,
                            cx.listener(|_, _, _, cx| {
                                cx.open_url(vasyan_core::yandex_music::OAUTH_URL);
                            }),
                        ),
                    ),
            );
    }

    if let Some(ref msg) = app.yandex_status_message {
        body = body.child(
            div()
                .text_xs()
                .text_color(theme::text_secondary())
                .child(msg.clone()),
        );
    }

    GlassSurface::settings_card(16.0)
        .w_full()
        .render(app, body)
        .into_any_element()
}

#[allow(dead_code)]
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
                                cx.listener(move |_, _, _, cx| {
                                    cx.open_url(&url_for_open);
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

fn render_liquid_glass_tuner_card(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let formatted_for_copy = app.format_liquid_glass_params();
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
                                .child("Шейдер Liquid Glass (живая настройка)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_secondary())
                                .child("Изменения сразу применяются ко всем стеклянным панелям и кнопкам без пересборки"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            GlassButton::new("glass-copy-params", "Скопировать").render(
                                app,
                                cx,
                                cx.listener(move |_, _, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        formatted_for_copy.clone(),
                                    ));
                                }),
                            ),
                        )
                        .child(
                            GlassButton::new("glass-reset-params", "Сбросить").render(
                                app,
                                cx,
                                cx.listener(|this, _, _, cx| {
                                    this.reset_liquid_glass_params(cx);
                                }),
                            ),
                        ),
                ),
        );

    for (idx, (label, _field, min_v, max_v)) in GLASS_SLIDER_SPECS.iter().enumerate() {
        let val = app.glass_slider_value(idx);
        let ratio = ((val - *min_v) / (*max_v - *min_v).max(1e-5)).clamp(0.0, 1.0);
        let val_text = if *max_v <= 0.1 {
            format!("{val:.4}")
        } else if *max_v <= 2.5 {
            format!("{val:.2}")
        } else {
            format!("{val:.1}")
        };
        let bounds_cell = app.glass_slider_bounds[idx].clone();
        let dragging = app.dragging_glass_slider == Some(idx);

        card = card.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .w(px(176.0))
                        .flex_none()
                        .text_xs()
                        .text_color(theme::text_secondary())
                        .child(*label),
                )
                .child(
                    GlassSlider::new(
                        SharedString::from(format!("glass-slider-{idx}")),
                        ratio,
                        bounds_cell,
                    )
                    .dragging(dragging)
                    .thumb_size(12.0)
                    .render(
                        app,
                        accent,
                        cx,
                        cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                            this.dragging_glass_slider = Some(idx);
                            this.update_glass_slider_from_x(idx, ev.position.x, cx);
                        }),
                    ),
                )
                .child(
                    div()
                        .w(px(56.0))
                        .flex_none()
                        .text_right()
                        .font_family(theme::FONT_META)
                        .text_xs()
                        .text_color(theme::text_primary())
                        .child(val_text),
                ),
        );
    }

    GlassSurface::settings_card(16.0)
        .w_full()
        .render(app, card)
        .into_any_element()
}

fn render_server_mode_card(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let active_url = app.api.base_url();
    let mode_desc = if app.use_railway_server {
        format!(
            "Активно: {active_url} · API, обложки (/v1/cover) и SoundCloud-релей через Railway; YouTube напрямую с fallback на Railway"
        )
    } else {
        format!(
            "Активно: {active_url} · стандартный режим Cloudflare Worker, обложки напрямую"
        )
    };

    GlassSurface::settings_card(16.0)
        .w_full()
        .render(
            app,
            div()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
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
                                        .child("Сервер и прокси"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::text_secondary())
                                        .child(mode_desc),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    GlassButton::new("srv-default", "Обычный (Cloudflare)")
                                        .selected(!app.use_railway_server)
                                        .render(
                                            app,
                                            cx,
                                            cx.listener(|this, _, _, cx| {
                                                this.set_railway_mode(false, cx);
                                            }),
                                        ),
                                )
                                .child(
                                    GlassButton::new("srv-railway", "Railway (прокси)")
                                        .selected(app.use_railway_server)
                                        .render(
                                            app,
                                            cx,
                                            cx.listener(|this, _, _, cx| {
                                                this.set_railway_mode(true, cx);
                                            }),
                                        ),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

#[cfg(target_os = "macos")]
fn sleep_timer_row(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    use crate::motion;
    use crate::views::button::ButtonSize;
    use gpui::{Animation, AnimationExt as _};

    let (selected, left) = app.sleep_timer_minutes().unwrap_or_default();
    let status = match left {
        0 => "Пауза на этом Mac".to_string(),
        1 => "Пауза в течение минуты".to_string(),
        _ => format!("Пауза через {left} мин"),
    };
    let choices = [
        ("sleep-off", "Выкл.", 0),
        ("sleep-15", "15 мин", 15),
        ("sleep-30", "30 мин", 30),
        ("sleep-45", "45 мин", 45),
        ("sleep-60", "60 мин", 60),
    ];
    let row = div()
        .pt_2()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div().flex().flex_col().gap(px(2.0))
                .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::text_primary()).child("Таймер сна"))
                .child(div().text_xs().text_color(theme::text_secondary()).child(status)),
        )
        .child(div().flex().flex_wrap().gap_2().children(
            choices.into_iter().map(|(id, label, minutes)| {
                GlassButton::new(id, label)
                    .size(ButtonSize::Sm)
                    .selected(minutes == selected)
                    .render(app, cx, cx.listener(move |this, _, _, cx| {
                        this.set_sleep_timer(minutes, cx);
                    }))
            }),
        ));
    if app.reduced_motion {
        row.into_any_element()
    } else {
        row.with_animation(
            ("sleep-timer", u64::from(selected)),
            Animation::new(motion::DURATION_FAST).with_easing(motion::ease_out_strong),
            |el, t| el.opacity(0.55 + 0.45 * t),
        ).into_any_element()
    }
}

fn mac_material(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let description = if app.system_opaque {
        "В macOS включено уменьшение прозрачности. Фон окна остаётся плотным."
    } else {
        "Системное стекло macOS пропускает цвет рабочего стола. Плотный фон оставляет только оттенки обложки."
    };
    GlassSurface::settings_card(16.0).w_full().render(
        app,
        div().p_5().flex().flex_col().gap_3()
            .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme::text_primary()).child("Фон окна"))
            .child(div().text_xs().text_color(theme::text_secondary()).child(description))
            .child(div().flex().flex_wrap().gap_2().children(
                [("system-glass", "Стекло macOS", false), ("opaque", "Плотный", true)]
                    .into_iter().map(|(id, label, opaque)| {
                        GlassButton::new(id, label).selected(app.opaque_background == opaque)
                            .size(crate::views::button::ButtonSize::Sm)
                            .render(app, cx, cx.listener(move |this, _, window, cx| {
                                this.opaque_background = opaque;
                                this.system_opaque = window.prefers_reduced_transparency();
                                let alpha = if opaque || this.system_opaque { 1.0 } else { theme::WINDOW_ALPHA };
                                this.window_alpha.set_target(alpha, this.reduced_motion);
                                this.save_settings();
                                cx.notify();
                            }))
                    })
            )),
    )
}
