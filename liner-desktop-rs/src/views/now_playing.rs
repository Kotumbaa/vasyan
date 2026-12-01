use crate::ui::anim::{self, AnimTarget};
use crate::ui::{components, icons, theme};
use crate::{Message, VasyanApp};
use iced::gradient;
use iced::widget::{
    button, column, container, horizontal_space, image, row, scrollable, stack, text,
    vertical_space,
};
use iced::{Alignment, Background, Color, ContentFit, Element, Gradient, Length, Padding, Radians};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let np_t = app.anim.now_playing_progress();
    let track_t = app.anim.track_switch_progress();
    let vis = (np_t * track_t).clamp(0.0, 1.0);
    let backdrop_col = app.anim.backdrop();
    let art_opacity = app.anim.art_opacity();
    let gradient_shift = app.anim.gradient_shift();
    let ambient = app.active_ambient();

    let wrap_with_backdrop = |fg: Element<'a, Message>| -> Element<'a, Message> {
        let base = container(horizontal_space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| theme::panel_style(theme::with_alpha(theme::BG_CANVAS, np_t), 0.0));

        let scrim = container(horizontal_space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| {
                let top_alpha = anim::lerp_f32(0.56, 0.74, gradient_shift) * np_t;
                let angle = std::f32::consts::PI + anim::lerp_f32(-0.18, 0.18, gradient_shift);
                let grad = gradient::Linear::new(Radians(angle))
                    .add_stop(0.0, theme::with_alpha(backdrop_col, top_alpha))
                    .add_stop(0.50, theme::with_alpha(theme::BG_CANVAS, 0.90 * np_t))
                    .add_stop(1.0, theme::with_alpha(theme::BG_CANVAS, 0.99 * np_t));
                container::Style {
                    background: Some(Background::Gradient(Gradient::Linear(grad))),
                    ..Default::default()
                }
            });

        if let Some(ref blurred) = ambient.blurred_handle {
            let art_layer = container(
                image(blurred.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Cover)
                    .opacity((art_opacity * 1.15 * np_t).clamp(0.0, 0.42)),
            )
            .width(Length::Fill)
            .height(Length::Fill);
            stack![base, art_layer, scrim, fg]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            stack![base, scrim, fg]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }
    };

    let back_hover = app.anim.hover(AnimTarget::NowPlayingBack);
    let header = row![
        anim::hover_wrap(
            button(
                row![
                    icons::icon(
                        &icons::CHEVRON_LEFT,
                        16.0,
                        theme::with_alpha(theme::TEXT_PRIMARY, np_t),
                    ),
                    text("Назад")
                        .size(13)
                        .font(theme::FONT_MEDIUM)
                        .color(theme::with_alpha(theme::TEXT_PRIMARY, np_t)),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleNowPlaying)
            .padding(Padding::from([8, 14]))
            .style(move |_, status| {
                let pressed = matches!(status, button::Status::Pressed);
                let bg_alpha = if pressed {
                    0.18 * np_t
                } else {
                    anim::lerp_f32(0.07, 0.13, back_hover) * np_t
                };
                button::Style {
                    background: Some(Background::Color(theme::with_alpha(Color::WHITE, bg_alpha))),
                    text_color: theme::with_alpha(theme::TEXT_PRIMARY, np_t),
                    border: iced::border::rounded(theme::RADIUS_CONTROL),
                    ..Default::default()
                }
            })
            .into(),
            AnimTarget::NowPlayingBack,
        ),
        text("Сейчас играет")
            .size(18)
            .font(theme::FONT_SEMIBOLD)
            .color(theme::with_alpha(theme::TEXT_PRIMARY, np_t)),
        horizontal_space(),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let Some(track) = app.current_track() else {
        let fg = column![
            container(header).padding(Padding {
                top: 40.0,
                right: 24.0,
                bottom: 12.0,
                left: 214.0,
            }),
            container(
                text("Сейчас ничего не играет")
                    .size(16)
                    .color(theme::with_alpha(theme::TEXT_SECONDARY, np_t)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
        return wrap_with_backdrop(fg);
    };

    let current_cover = track
        .cover
        .as_ref()
        .and_then(|c| c.url.as_deref())
        .and_then(|u| app.cover_cache.get(u));
    let is_liked = app.liked_ids.contains(&track.id);
    let like_hover = app.anim.hover(AnimTarget::NowPlayingLike);
    let heart_svg = if is_liked {
        &icons::HEART_FILL
    } else {
        &icons::HEART_LINE
    };
    let heart_color = if is_liked {
        theme::with_alpha(anim::lerp_color(accent, Color::WHITE, like_hover * 0.20), vis)
    } else {
        theme::with_alpha(
            anim::lerp_color(theme::TEXT_TERTIARY, theme::TEXT_PRIMARY, like_hover),
            vis,
        )
    };

    let mut meta_footer = row![].spacing(10).align_y(Alignment::Center);
    if let Some(ref src) = app.active_source {
        meta_footer = meta_footer.push(
            container(
                text(src.as_str())
                    .size(11)
                    .font(theme::FONT_SEMIBOLD)
                    .color(theme::with_alpha(accent, vis)),
            )
            .padding(Padding::from([3, 9]))
            .style(move |_| {
                theme::panel_style(theme::with_alpha(accent, 0.16 * vis), theme::RADIUS_PILL)
            }),
        );
    }
    meta_footer = meta_footer.push(anim::hover_wrap(
        button(
            container(icons::icon(heart_svg, 18.0, heart_color))
                .width(36)
                .height(36)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .padding(0)
        .on_press(Message::ToggleLike(track.id.clone()))
        .style(theme::ghost_icon_btn_anim(
            like_hover * vis,
            false,
            accent,
            theme::RADIUS_CONTROL,
        ))
        .into(),
        AnimTarget::NowPlayingLike,
    ));

    let left_panel = container(
        column![
            vertical_space(),
            components::cover_art_opacity(current_cover, 320.0, theme::RADIUS_PANEL, vis),
            column![
                text(&track.title)
                    .size(24)
                    .font(theme::FONT_BOLD)
                    .color(theme::with_alpha(theme::TEXT_PRIMARY, vis)),
                text(track.artist_names())
                    .size(15)
                    .font(theme::FONT_REGULAR)
                    .color(theme::with_alpha(theme::TEXT_SECONDARY, vis)),
                meta_footer,
            ]
            .spacing(8)
            .width(320),
            vertical_space(),
        ]
        .spacing(16)
        .align_x(Alignment::Center)
        .width(Length::Fill),
    )
    .width(Length::FillPortion(2))
    .height(Length::Fill);

    let lyrics_body: Element<'a, Message> = if app.lyrics_loading {
        container(
            text("Поиск текста песни...")
                .size(15)
                .color(theme::with_alpha(theme::TEXT_SECONDARY, vis)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    } else if let Some(ref err) = app.lyrics_error {
        container(
            text(err)
                .size(15)
                .color(theme::with_alpha(theme::TEXT_TERTIARY, vis)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    } else if app.lyrics_lines.is_empty() {
        container(
            text("Текст песни недоступен")
                .size(15)
                .color(theme::with_alpha(theme::TEXT_TERTIARY, vis)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    } else {
        let mut list = column![].spacing(10);
        for (idx, line) in app.lyrics_lines.iter().enumerate() {
            if let Some(ms) = line.time_ms {
                let target = AnimTarget::LyricLine(idx);
                let hover_t = app.anim.hover(target);
                let hl = app.anim.lyric_highlight(idx);
                let active_color = anim::lerp_color(accent, Color::WHITE, 0.45);
                let base_dim = theme::with_alpha(Color::WHITE, 0.36);
                let blend = hl.max(hover_t * 0.65);
                let fg = theme::with_alpha(
                    anim::lerp_color(base_dim, active_color, blend),
                    anim::lerp_f32(0.36, 0.98, blend) * vis,
                );
                list = list.push(anim::hover_wrap(
                    button(
                        text(&line.text)
                            .size(19)
                            .font(if hl > 0.5 {
                                theme::FONT_BOLD
                            } else {
                                theme::FONT_MEDIUM
                            })
                            .color(fg),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([5, 10]))
                    .on_press(Message::SeekDirect(ms))
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(theme::with_alpha(
                            Color::WHITE,
                            hover_t * 0.05 * vis,
                        ))),
                        text_color: fg,
                        border: iced::border::rounded(theme::RADIUS_CONTROL),
                        ..Default::default()
                    })
                    .into(),
                    target,
                ));
            } else {
                list = list.push(
                    container(
                        text(&line.text)
                            .size(18)
                            .font(theme::FONT_MEDIUM)
                            .color(theme::with_alpha(Color::WHITE, 0.85 * vis)),
                    )
                    .padding(Padding::from([4, 10])),
                );
            }
        }

        scrollable(list)
            .id(scrollable::Id::new("lyrics_scroll"))
            .style(theme::glass_scrollable_style)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    let right_panel = container(lyrics_body)
        .width(Length::FillPortion(3))
        .height(Length::Fill)
        .padding(Padding::from([8, 12]));

    let fg = column![
        container(header).padding(Padding {
            top: 40.0,
            right: 24.0,
            bottom: 16.0,
            left: 214.0,
        }),
        container(row![left_panel, right_panel].spacing(28).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: 0.0,
                right: 24.0,
                bottom: 24.0,
                left: 214.0,
            }),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    wrap_with_backdrop(fg)
}
