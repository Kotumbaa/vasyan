use crate::ui::anim::{self, AnimTarget};
use crate::ui::{components, icons, theme};
use crate::{Message, VasyanApp};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, vertical_space,
};
use iced::{Alignment, Background, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let np_t = app.anim.now_playing_progress();
    let track_t = app.anim.track_switch_progress();
    let vis = (np_t * track_t).clamp(0.0, 1.0);
    let top_pad = 40.0 + (1.0 - np_t) * 44.0;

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
            .style(theme::card_btn_style(
                false,
                back_hover,
                accent,
                theme::RADIUS_CONTROL,
            ))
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
        return container(
            column![
                container(header).padding(Padding {
                    top: top_pad,
                    right: 24.0,
                    bottom: 12.0,
                    left: 204.0,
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
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| theme::panel_style(theme::with_alpha(theme::BG_CANVAS, np_t * 0.72), 0.0))
        .into();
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
        anim::lerp_color(accent, Color::WHITE, like_hover * 0.20)
    } else {
        anim::lerp_color(theme::TEXT_TERTIARY, theme::TEXT_PRIMARY, like_hover)
    };

    let mut meta_footer = row![].spacing(10).align_y(Alignment::Center);
    if let Some(ref src) = app.active_source {
        meta_footer = meta_footer.push(
            container(
                text(src.as_str())
                    .size(11)
                    .font(theme::FONT_SEMIBOLD)
                    .color(accent),
            )
            .padding(Padding::from([3, 9]))
            .style(move |_| {
                theme::panel_style(theme::with_alpha(accent, 0.16), theme::RADIUS_PILL)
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
            like_hover,
            false,
            accent,
            theme::RADIUS_CONTROL,
        ))
        .into(),
        AnimTarget::NowPlayingLike,
    ));

    let cover_size = anim::lerp_f32(250.0, 320.0, vis);
    let left_panel = container(
        column![
            vertical_space(),
            components::cover_art(current_cover, cover_size, theme::RADIUS_PANEL),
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
        container(text(err).size(15).color(theme::with_alpha(theme::TEXT_TERTIARY, vis)))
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
        let active_idx = app
            .lyrics_lines
            .iter()
            .rposition(|l| l.time_ms.map_or(false, |t| t <= app.position_ms + 250));

        let mut list = column![].spacing(10);
        for (idx, line) in app.lyrics_lines.iter().enumerate() {
            let is_active = active_idx == Some(idx);
            if let Some(ms) = line.time_ms {
                let target = AnimTarget::LyricLine(idx);
                let hover_t = app.anim.hover(target);
                let hl = app.anim.lyric_highlight(idx);
                let active_color = anim::lerp_color(accent, Color::WHITE, 0.35);
                let base_dim = theme::with_alpha(Color::WHITE, 0.40);
                let blend = hl.max(hover_t * 0.70);
                let fg = theme::with_alpha(
                    anim::lerp_color(base_dim, active_color, blend),
                    anim::lerp_f32(0.40, 0.98, blend) * vis,
                );
                let line_size = anim::lerp_f32(17.0, 22.0, hl);
                list = list.push(anim::hover_wrap(
                    button(
                        text(&line.text)
                            .size(line_size)
                            .font(if is_active || hl > 0.5 {
                                theme::FONT_BOLD
                            } else {
                                theme::FONT_MEDIUM
                            })
                            .color(fg),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([4, 8]))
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
                            .size(17)
                            .font(theme::FONT_MEDIUM)
                            .color(theme::with_alpha(Color::WHITE, 0.85 * vis)),
                    )
                    .padding(Padding::from([4, 8])),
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

    container(
        column![
            container(header).padding(Padding {
                top: top_pad,
                right: 24.0,
                bottom: 16.0,
                left: 204.0,
            }),
            container(row![left_panel, right_panel].spacing(28).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 0.0,
                    right: 24.0,
                    bottom: 24.0,
                    left: 204.0,
                }),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| theme::panel_style(theme::with_alpha(theme::BG_CANVAS, np_t * 0.72), 0.0))
    .into()
}
