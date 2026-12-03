use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components::{self, TrackClickAction};
use gpui::{
    AnyElement, Context, ObjectFit, SharedString, div, img, linear_color_stop, linear_gradient,
    prelude::*, px,
};

const VIBES: [(&str, &str); 5] = [
    ("all", "Для меня"),
    ("favorite", "Любимое"),
    ("discover", "Незнакомое"),
    ("energetic", "Бодрое"),
    ("calm", "Спокойное"),
];

pub fn render(app: &VasyanApp, viewport_w: f32, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let backdrop = theme::rgb_f32(app.backdrop_rgb, 0.55);
    let two_col_tracks = viewport_w >= 1040.0;

    let wave_btn_hk = motion::hover_key("start-wave-btn");
    let wave_btn_h = app.hover_val(wave_btn_hk);

    let wave_banner = div()
        .w_full()
        .p_5()
        .rounded_2xl()
        .bg(linear_gradient(
            125.0,
            linear_color_stop(accent.opacity(0.24), 0.0),
            linear_color_stop(backdrop.opacity(0.65), 1.0),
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
                        .items_center()
                        .gap_3p5()
                        .child(
                            div()
                                .w(px(44.0))
                                .h(px(44.0))
                                .rounded_xl()
                                .bg(theme::hex_alpha(0xFFFFFF, 0.10))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icons::icon(icons::WAVE, 22.0, theme::text_primary())),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme::text_primary())
                                        .child("Моя волна"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::text_secondary())
                                        .child("Бесконечный поток под твой вкус и настроение"),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("start-wave-btn")
                        .px_5()
                        .h(px(40.0))
                        .rounded_full()
                        .bg(theme::text_primary().opacity(1.0 - 0.10 * wave_btn_h))
                        .text_color(theme::base_bg())
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .active(|s| s.opacity(0.78))
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(wave_btn_hk, *hovered, window, cx);
                        }))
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
                            "Слушать"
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
                    let chip_id = format!("vibe-{id}");
                    let hk = motion::hover_key(&chip_id);
                    let h = app.hover_val(hk);
                    let bg = if active {
                        accent.opacity(0.42 + 0.12 * h)
                    } else {
                        theme::hex_alpha(0xFFFFFF, 0.08 + 0.08 * h)
                    };
                    div()
                        .id(SharedString::from(chip_id))
                        .px_3p5()
                        .py_1p5()
                        .rounded_full()
                        .bg(bg)
                        .active(|s| s.opacity(0.78))
                        .cursor_pointer()
                        .text_xs()
                        .font_weight(if active {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(if active || h > 0.4 {
                            theme::text_primary()
                        } else {
                            theme::text_secondary()
                        })
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(hk, *hovered, window, cx);
                        }))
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
                .text_xl()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme::text_primary())
                .child("Ваши миксы"),
        )
        .child(
            div()
                .w_full()
                .grid()
                .grid_cols(4)
                .gap_4()
                .children(app.mixes.iter().take(4).enumerate().map(|(idx, mix)| {
                    let cover = mix.tracks.first().and_then(|t| app.cover_for_track(t));
                    let artists_line = {
                        let mut seen = Vec::new();
                        for t in &mix.tracks {
                            for a in &t.artists {
                                if !seen.iter().any(|s: &String| s == &a.name) {
                                    seen.push(a.name.clone());
                                }
                                if seen.len() >= 3 {
                                    break;
                                }
                            }
                            if seen.len() >= 3 {
                                break;
                            }
                        }
                        if seen.is_empty() {
                            format!("{} треков", mix.tracks.len())
                        } else {
                            seen.join(", ")
                        }
                    };
                    let card_id = format!("mix-card-{idx}");
                    let hk = motion::hover_key(&card_id);
                    let h = app.hover_val(hk);
                    let mix_num = idx + 1;

                    div()
                        .id(SharedString::from(card_id))
                        .p_2p5()
                        .rounded_2xl()
                        .bg(theme::hex_alpha(0xFFFFFF, 0.03 + 0.06 * h))
                        .active(|s| s.opacity(0.84))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_2p5()
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(hk, *hovered, window, cx);
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.handle_track_click(TrackClickAction::PlayMix(idx, 0), cx);
                        }))
                        // Large full-bleed square mix cover with gradient + "МИКС N" + hover Play
                        .child(
                            div()
                                .w_full()
                                .h(px(210.0))
                                .rounded_xl()
                                .overflow_hidden()
                                .relative()
                                .bg(theme::surface_elevated(0.85))
                                .child(match cover {
                                    Some(render_img) => img(render_img)
                                        .size_full()
                                        .object_fit(ObjectFit::Cover)
                                        .into_any_element(),
                                    None => div()
                                        .size_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(icons::icon(
                                            icons::MUSIC_NOTE,
                                            44.0,
                                            theme::text_muted(),
                                        ))
                                        .into_any_element(),
                                })
                                // Subtle bottom dark scrim for crisp white typography
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .bg(linear_gradient(
                                            180.0,
                                            linear_color_stop(
                                                theme::hex_alpha(0x0D0F14, 0.05),
                                                0.20,
                                            ),
                                            linear_color_stop(
                                                theme::hex_alpha(0x0D0F14, 0.78),
                                                1.0,
                                            ),
                                        )),
                                )
                                // Top-left brand badge
                                .when_some(app.logo_image.clone(), |el, logo| {
                                    el.child(
                                        div()
                                            .absolute()
                                            .top_2p5()
                                            .left_2p5()
                                            .child(img(logo).w(px(22.0)).h(px(22.0)).rounded_md()),
                                    )
                                })
                                // Bottom overlay: "МИКС N" + smooth hover Play circle
                                .child(
                                    div()
                                        .absolute()
                                        .left_3()
                                        .right_3()
                                        .bottom_3()
                                        .flex()
                                        .items_end()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .items_baseline()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .text_xl()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(theme::text_primary())
                                                        .child("МИКС"),
                                                )
                                                .child(
                                                    div()
                                                        .text_2xl()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(accent)
                                                        .child(format!("{mix_num}")),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .w(px(38.0))
                                                .h(px(38.0))
                                                .rounded_full()
                                                .bg(theme::text_primary())
                                                .opacity(0.18 + 0.82 * h)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(icons::icon(
                                                    icons::PLAY,
                                                    15.0,
                                                    theme::base_bg(),
                                                )),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .px_0p5()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme::text_primary())
                                        .line_clamp(1)
                                        .child(mix.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::text_muted())
                                        .line_clamp(1)
                                        .child(artists_line),
                                ),
                        )
                })),
        );

    let popular_list: AnyElement = if two_col_tracks {
        div()
            .w_full()
            .grid()
            .grid_cols(2)
            .gap_x_4()
            .gap_y_1()
            .children(app.popular.iter().enumerate().map(|(idx, track)| {
                components::render_track_row(
                    app,
                    track,
                    format!("pop-{idx}"),
                    TrackClickAction::PlayPopular(idx),
                    accent,
                    cx,
                )
            }))
            .into_any_element()
    } else {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .children(app.popular.iter().enumerate().map(|(idx, track)| {
                components::render_track_row(
                    app,
                    track,
                    format!("pop-{idx}"),
                    TrackClickAction::PlayPopular(idx),
                    accent,
                    cx,
                )
            }))
            .into_any_element()
    };

    let popular_section = div()
        .w_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icons::icon(icons::FIRE, 18.0, theme::text_primary()))
                .child(
                    div()
                        .text_xl()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::text_primary())
                        .child("Сейчас слушают"),
                ),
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
        .when(!app.popular.is_empty(), |el| el.child(popular_list));

    div()
        .id("home-scroll")
        .track_scroll(&app.home_scroll.handle)
        .on_scroll_wheel(cx.listener(|this, ev, window, cx| {
            cx.stop_propagation();
            this.home_scroll.on_wheel(ev, this.reduced_motion);
            window.request_animation_frame();
            cx.notify();
        }))
        .size_full()
        .overflow_y_scroll()
        .pr_2()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .w_full()
                .max_w(px(1220.0))
                .mx_auto()
                .flex()
                .flex_col()
                .gap_6()
                .pb_4()
                .child(wave_banner)
                .when(!app.mixes.is_empty(), |el| el.child(mixes_section))
                .child(popular_section),
        )
        .into_any_element()
}
