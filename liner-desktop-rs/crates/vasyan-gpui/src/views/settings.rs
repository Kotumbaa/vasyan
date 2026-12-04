use crate::app::VasyanApp;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use gpui::{AnyElement, Context, div, prelude::*, px};
use vasyan_core::storage;

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let (cache_count, cache_bytes) = storage::audio_cache_stats();
    let cache_mb = cache_bytes as f64 / (1024.0 * 1024.0);
    let clear_hk = motion::hover_key("clear-cache-btn");
    let clear_h = app.hover_val(clear_hk);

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
                    div()
                        .p_5()
                        .rounded_2xl()
                        .bg(theme::surface_glass(0.68))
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
                                .child(platform_chip(
                                    app,
                                    "pref-yt",
                                    "YouTube (по умолчанию)",
                                    app.preferred_platform == "youtube",
                                    accent,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.set_preferred_platform("youtube".to_string(), cx);
                                    }),
                                ))
                                .child(platform_chip(
                                    app,
                                    "pref-sc",
                                    "SoundCloud",
                                    app.preferred_platform == "soundcloud",
                                    accent,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.set_preferred_platform("soundcloud".to_string(), cx);
                                    }),
                                )),
                        ),
                )
                .child(
                    div()
                        .p_5()
                        .rounded_2xl()
                        .bg(theme::surface_glass(0.68))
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
                            div()
                                .id("clear-cache-btn")
                                .px_4()
                                .h(px(36.0))
                                .rounded_xl()
                                .bg(if clear_h > 0.01 {
                                    theme::hex_alpha(0xE05252, 0.28 * clear_h)
                                } else {
                                    theme::surface_elevated(0.80)
                                })
                                .active(|s| s.opacity(0.75))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme::text_primary())
                                .on_hover(cx.listener(move |this, hovered, window, cx| {
                                    this.set_hover(clear_hk, *hovered, window, cx);
                                }))
                                .on_click(cx.listener(|_, _, _, cx| {
                                    storage::clear_audio_cache();
                                    cx.notify();
                                }))
                                .child("Очистить кэш"),
                        ),
                )
                .child(
                    div()
                        .p_5()
                        .rounded_2xl()
                        .bg(theme::surface_glass(0.68))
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
                                .child(platform_chip(
                                    app,
                                    "rm-off",
                                    "Плавные анимации",
                                    !app.reduced_motion,
                                    accent,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.set_reduced_motion(false, cx);
                                    }),
                                ))
                                .child(platform_chip(
                                    app,
                                    "rm-on",
                                    "Уменьшение движения",
                                    app.reduced_motion,
                                    accent,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.set_reduced_motion(true, cx);
                                    }),
                                )),
                        ),
                )
                .child(
                    div()
                        .p_5()
                        .rounded_2xl()
                        .bg(theme::surface_glass(0.68))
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
                                        .child(
                                            div()
                                                .w(px(7.0))
                                                .h(px(7.0))
                                                .rounded_full()
                                                .bg(theme::hex_alpha(0x4ADE80, 1.0)),
                                        )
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
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn platform_chip(
    app: &VasyanApp,
    id: &'static str,
    label: &'static str,
    active: bool,
    accent: gpui::Hsla,
    cx: &Context<VasyanApp>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let hk = motion::hover_key(id);
    let h = app.hover_val(hk);
    let bg = if active {
        accent.opacity(0.28 + 0.10 * h)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.06 + 0.08 * h)
    };
    div()
        .id(id)
        .px_4()
        .h(px(36.0))
        .rounded_xl()
        .bg(bg)
        .active(|s| s.opacity(0.78))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(if active || h > 0.4 {
            theme::text_primary()
        } else {
            theme::text_secondary()
        })
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
