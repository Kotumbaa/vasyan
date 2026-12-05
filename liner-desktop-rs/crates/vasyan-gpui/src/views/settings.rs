use crate::app::VasyanApp;
use crate::theme::{self, FONT_FAMILY};
use crate::views::badge::StatusDot;
use crate::views::button::GlassButton;
use crate::views::surface::GlassSurface;
use gpui::{AnyElement, Context, div, prelude::*, px};
use vasyan_core::storage;

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let (cache_count, cache_bytes) = storage::audio_cache_stats();
    let cache_mb = cache_bytes as f64 / (1024.0 * 1024.0);

    div()
        .id("settings-scroll")
        .track_scroll(&app.settings_scroll.handle)
        .on_scroll_wheel(cx.listener(|this, ev, _, cx| {
            cx.stop_propagation();
            this.settings_scroll.on_wheel(ev, this.reduced_motion);
            cx.notify();
        }))
        .size_full()
        .overflow_y_scroll()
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
                        .text_xl()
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
                            ),
                    ),
                )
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
                                    cx.listener(|_, _, _, cx| {
                                        storage::clear_audio_cache();
                                        cx.notify();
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
