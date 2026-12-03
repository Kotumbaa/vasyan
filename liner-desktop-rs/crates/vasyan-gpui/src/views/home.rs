use crate::app::VasyanApp;
use crate::icons;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components::{self, TrackClickAction};
use gpui::{AnyElement, Context, SharedString, div, linear_color_stop, linear_gradient, prelude::*, px};

const VIBES: [(&str, &str); 5] = [
    ("all", "Для меня"),
    ("favorite", "Любимое"),
    ("discover", "Незнакомое"),
    ("energetic", "Бодрое"),
    ("calm", "Спокойное"),
];

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let backdrop = theme::rgb_f32(app.backdrop_rgb, 0.55);

    let wave_banner = div()
        .w_full()
        .p_5()
        .rounded_2xl()
        .bg(linear_gradient(
            125.0,
            linear_color_stop(accent.opacity(0.28), 0.0),
            linear_color_stop(backdrop, 1.0),
        ))
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xl()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("Моя волна"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme::text_secondary())
                                .child("Бесконечный поток музыки по вашим вкусам и настроению"),
                        ),
                )
                .child(
                    div()
                        .id("start-wave-btn")
                        .px_5()
                        .h(px(40.0))
                        .rounded_full()
                        .bg(theme::text_primary())
                        .text_color(theme::base_bg())
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.90))
                        .active(|s| s.opacity(0.80))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.start_wave(cx);
                        }))
                        .when(!app.wave_loading, |el| {
                            el.child(icons::icon(icons::PLAY, 14.0, theme::base_bg()))
                        })
                        .child(if app.wave_loading {
                            "Загрузка..."
                        } else if app.is_wave_active && app.is_playing {
                            "Волна играет"
                        } else {
                            "Запустить"
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(VIBES.iter().map(|(id, label)| {
                    let active = app.wave_vibe == *id;
                    let vibe_id = (*id).to_string();
                    div()
                        .id(SharedString::from(format!("vibe-{id}")))
                        .px_3()
                        .py_1p5()
                        .rounded_full()
                        .bg(if active {
                            accent.opacity(0.32)
                        } else {
                            theme::surface_glass(0.55)
                        })
                        .hover(|s| s.bg(accent.opacity(0.24)))
                        .cursor_pointer()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(if active {
                            theme::text_primary()
                        } else {
                            theme::text_secondary()
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_wave_vibe(vibe_id.clone(), cx);
                        }))
                        .child(*label)
                })),
        );

    let mixes_section = div()
        .w_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_base()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::text_primary())
                .child("Миксы дня"),
        )
        .child(
            div()
                .w_full()
                .grid()
                .grid_cols(4)
                .gap_3()
                .children(app.mixes.iter().take(4).enumerate().map(|(idx, mix)| {
                    let cover = mix
                        .tracks
                        .first()
                        .and_then(|t| app.cover_for_track(t));
                    let cover_fade_key = mix
                        .tracks
                        .first()
                        .and_then(|t| app.cover_fade_key(t, &format!("mix-{idx}")));
                    let count = mix.tracks.len();
                    let mix_group = SharedString::from(format!("mix-group-{idx}"));
                    div()
                        .id(SharedString::from(format!("mix-card-{idx}")))
                        .group(mix_group.clone())
                        .p_3()
                        .rounded_2xl()
                        .bg(theme::surface_glass(0.65))
                        .hover(|s| s.bg(theme::surface_elevated(0.75)))
                        .active(|s| s.opacity(0.84))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_2p5()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.handle_track_click(TrackClickAction::PlayMix(idx, 0), cx);
                        }))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(components::render_cover_animated(
                                    cover,
                                    72.0,
                                    12.0,
                                    cover_fade_key,
                                ))
                                .child(
                                    div()
                                        .w(px(34.0))
                                        .h(px(34.0))
                                        .rounded_full()
                                        .bg(accent.opacity(0.22))
                                        .group_hover(mix_group, move |s| {
                                            s.bg(accent.opacity(0.85))
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(icons::icon(icons::PLAY, 14.0, theme::text_primary())),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::text_primary())
                                .line_clamp(2)
                                .child(mix.title.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child(format!("{count} треков")),
                        )
                })),
        );

    let popular_section = div()
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_base()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::text_primary())
                .child("В тренде"),
        )
        .when(app.home_loading && app.popular.is_empty(), |el| {
            el.child(
                div()
                    .py_6()
                    .text_sm()
                    .text_color(theme::text_secondary())
                    .child("Загрузка рекомендаций..."),
            )
        })
        .when_some(app.home_error.as_ref(), |el, err| {
            el.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded_xl()
                    .bg(theme::hex_alpha(0xE05252, 0.16))
                    .text_xs()
                    .text_color(theme::hex_alpha(0xFF9A9A, 1.0))
                    .child(err.clone()),
            )
        })
        .children(app.popular.iter().enumerate().map(|(idx, track)| {
            components::render_track_row(
                app,
                track,
                format!("pop-{idx}"),
                TrackClickAction::PlayPopular(idx),
                accent,
                cx,
            )
        }));

    div()
        .id("home-scroll")
        .track_scroll(&app.home_scroll.handle)
        .on_scroll_wheel(cx.listener(|this, ev, _, cx| {
            cx.stop_propagation();
            this.home_scroll.on_wheel(ev, this.reduced_motion);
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
        .child(wave_banner)
        .when(!app.mixes.is_empty(), |el| el.child(mixes_section))
        .child(popular_section)
        .into_any_element()
}
