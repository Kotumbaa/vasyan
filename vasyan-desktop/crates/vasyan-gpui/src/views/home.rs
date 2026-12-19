use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::button::{ButtonSize, ButtonVariant, GlassButton};
use crate::views::components::{self, TrackClickAction};
use crate::views::feedback::{AlertBanner, HeaderSize, SectionHeader, StatusMessage};
use crate::views::media_card::MediaCard;
use crate::views::scroll_area::smooth_scroll_container;
use crate::views::surface::GlassSurface;
use gpui::{
    AnyElement, Context, div, img, linear_color_stop, linear_gradient, prelude::*, px,
};

const VIBES: [(&str, &str); 5] = [
    ("all", "Для меня"),
    ("favorite", "Любимое"),
    ("discover", "Незнакомое"),
    ("energy", "Бодрое"),
    ("calm", "Спокойное"),
];

pub fn render(app: &VasyanApp, viewport_w: f32, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let backdrop = theme::rgb_f32(app.backdrop_rgb, 0.55);
    let two_col_tracks = viewport_w >= 1040.0;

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
                                        .text_size(px(theme::TEXT_TITLE))
                                        .line_height(gpui::relative(theme::LEADING_TIGHT))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme::text_primary())
                                        .child("Моя волна"),
                                )
                                .child(
                                    div()
                                        .font_family(theme::FONT_META)
                                        .text_size(px(theme::TEXT_SECONDARY))
                                        .line_height(gpui::relative(theme::LEADING_NORMAL))
                                        .text_color(theme::text_secondary())
                                        .child("Бесконечный поток под твой вкус и настроение"),
                                ),
                        ),
                )
                .child(
                    GlassButton::new(
                        "start-wave-btn",
                        if app.wave_loading {
                            "Загрузка..."
                        } else if app.is_wave_active && app.is_playing {
                            "Волна играет"
                        } else {
                            "Слушать"
                        },
                    )
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Lg)
                    .when_icon(!app.wave_loading, icons::PLAY)
                    .render(
                        app,
                        cx,
                        cx.listener(|this, _, _, cx| {
                            this.start_wave(cx);
                        }),
                    ),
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
                    GlassButton::new(chip_id, *label)
                        .selected(active)
                        .render(
                            app,
                            cx,
                            cx.listener(move |this, _, _, cx| {
                                this.set_wave_vibe(vibe_id.clone(), cx);
                            }),
                        )
                })),
        );

    let mixes_section = div()
        .w_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(SectionHeader::new("Ваши миксы").size(HeaderSize::Lg).render())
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

                    let overlay = div()
                        .absolute()
                        .inset_0()
                        // Subtle bottom dark scrim for crisp white typography
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(linear_gradient(
                                    180.0,
                                    linear_color_stop(theme::hex_alpha(0x0D0F14, 0.05), 0.20),
                                    linear_color_stop(theme::hex_alpha(0x0D0F14, 0.78), 1.0),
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
                                        .id(gpui::SharedString::from(format!("mix-play-{idx}")))
                                        .w(px(38.0))
                                        .h(px(38.0))
                                        .rounded_full()
                                        .bg(theme::text_primary())
                                        .opacity(0.18 + 0.82 * h)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation();
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.handle_track_click(
                                                TrackClickAction::PlayMix(idx, 0),
                                                cx,
                                            );
                                        }))
                                        .child(icons::icon(icons::PLAY, 15.0, theme::base_bg())),
                                ),
                        );

                    MediaCard::new(card_id, mix.title.clone())
                        .subtitle(artists_line)
                        .cover_full_w(cover, 260.0, 12.0)
                        .overlay(overlay)
                        .render(
                            app,
                            cx,
                            cx.listener(move |this, _, _, cx| {
                                this.open_mix_detail(idx, cx);
                            }),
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

    let popular_inner = div()
        .w_full()
        .p_5()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div().px_1().child(
                SectionHeader::new("Сейчас слушают")
                    .icon(icons::FIRE)
                    .size(HeaderSize::Xl)
                    .render(),
            ),
        )
        .when(app.home_loading && app.popular.is_empty(), |el| {
            el.child(div().px_1().child(StatusMessage::loading("Загрузка рекомендаций...")))
        })
        .when_some(app.home_error.as_ref(), |el, err| {
            el.child(AlertBanner::error(err.clone()))
        })
        .when(!app.popular.is_empty(), |el| el.child(popular_list));

    let popular_section = GlassSurface::liquid(28.0)
        .w_full()
        .no_shadow()
        .render(app, popular_inner);

    smooth_scroll_container("home-scroll", &app.home_scroll, |this| &mut this.home_scroll, cx)
        .size_full()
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
                .pb(px(112.0))
                .child(wave_banner)
                .when(!app.mixes.is_empty(), |el| el.child(mixes_section))
                .child(popular_section),
        )
        .into_any_element()
}
