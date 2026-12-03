use crate::app::VasyanApp;
use crate::theme::{self, FONT_FAMILY};
use gpui::{AnyElement, Context, div, prelude::*, px};
use vasyan_core::storage;

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let (cache_count, cache_bytes) = storage::audio_cache_stats();
    let cache_mb = cache_bytes as f64 / (1024.0 * 1024.0);

    div()
        .id("settings-scroll")
        .track_scroll(&app.settings_scroll.handle)
        .on_scroll_wheel(cx.listener(|this, ev, _, cx| {
            cx.stop_propagation();
            this.settings_scroll.on_wheel(ev, this.reduced_motion);
            this.wake_ticker();
            cx.notify();
        }))
        .size_full()
        .overflow_y_scroll()
        .pr_2()
        .flex()
        .flex_col()
        .gap_5()
        .font_family(FONT_FAMILY)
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
                            "pref-yt",
                            "YouTube (по умолчанию)",
                            app.preferred_platform == "youtube",
                            accent,
                            cx.listener(|this, _, _, cx| {
                                this.set_preferred_platform("youtube".to_string(), cx);
                            }),
                        ))
                        .child(platform_chip(
                            "pref-sc",
                            "SoundCloud",
                            app.preferred_platform == "soundcloud",
                            accent,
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
                        .bg(theme::surface_elevated(0.80))
                        .hover(|s| s.bg(theme::hex_alpha(0xE05252, 0.25)))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme::text_primary())
                        .on_click(cx.listener(|this, _, _, cx| {
                            storage::clear_audio_cache();
                            cx.notify();
                            let _ = this;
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
                            "rm-off",
                            "Плавные анимации",
                            !app.reduced_motion,
                            accent,
                            cx.listener(|this, _, _, cx| {
                                this.set_reduced_motion(false, cx);
                            }),
                        ))
                        .child(platform_chip(
                            "rm-on",
                            "Уменьшение движения",
                            app.reduced_motion,
                            accent,
                            cx.listener(|this, _, _, cx| {
                                this.set_reduced_motion(true, cx);
                            }),
                        )),
                ),
        )
        .into_any_element()
}

fn platform_chip(
    id: &'static str,
    label: &'static str,
    active: bool,
    accent: gpui::Hsla,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_4()
        .h(px(36.0))
        .rounded_xl()
        .bg(if active {
            accent.opacity(0.28)
        } else {
            theme::surface_elevated(0.65)
        })
        .hover(|s| s.bg(accent.opacity(0.22)))
        .active(|s| s.opacity(0.78))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(if active {
            theme::text_primary()
        } else {
            theme::text_secondary()
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
