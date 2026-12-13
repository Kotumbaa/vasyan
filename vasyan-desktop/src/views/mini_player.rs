use crate::models::format_duration;
use crate::ui::anim::{self, AnimTarget};
use crate::ui::{components, icons, theme};
use crate::{Message, VasyanApp};
use iced::alignment::Horizontal;
use iced::widget::{button, column, container, mouse_area, row, slider, text};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let current = app.current_track();
    let title = current
        .map(|t| t.title.as_str())
        .unwrap_or("Ничего не играет");
    let artist = current
        .map(|t| t.artist_names())
        .unwrap_or_else(|| "Выберите трек".to_string());
    let current_cover = current
        .and_then(|t| t.cover.as_ref())
        .and_then(|c| c.url.as_deref())
        .and_then(|u| app.cover_cache.get(u));

    let expand_hover = app.anim.hover(AnimTarget::MiniExpand);
    let close_hover = app.anim.hover(AnimTarget::MiniClose);

    let top_bar = row![
        mouse_area(
            container(
                row![
                    icons::logo_icon(15.0, 11.0, theme::TEXT_TERTIARY),
                    text("vasyan")
                        .size(11)
                        .font(theme::FONT_SEMIBOLD)
                        .color(theme::TEXT_TERTIARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(26)
            .align_y(Alignment::Center),
        )
        .on_press(Message::WindowDrag),
        anim::hover_wrap(
            button(
                container(icons::icon(
                    &icons::EXPAND,
                    13.0,
                    anim::lerp_color(theme::TEXT_SECONDARY, theme::TEXT_PRIMARY, expand_hover),
                ))
                .width(26)
                .height(24)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .padding(0)
            .on_press(Message::ToggleMiniPlayer)
            .style(theme::ghost_icon_btn_anim(
                expand_hover,
                false,
                accent,
                theme::RADIUS_TILE,
            ))
            .into(),
            AnimTarget::MiniExpand,
        ),
        anim::hover_wrap(
            button(
                container(icons::icon(
                    &icons::WIN_CLOSE,
                    13.0,
                    anim::lerp_color(theme::TEXT_SECONDARY, theme::TEXT_PRIMARY, close_hover),
                ))
                .width(26)
                .height(24)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .padding(0)
            .on_press(Message::WindowClose)
            .style(theme::window_ctrl_btn(true))
            .into(),
            AnimTarget::MiniClose,
        ),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    let mut meta_row = row![
        components::cover_art(current_cover, 56.0, theme::RADIUS_CONTROL),
        column![
            text(title)
                .size(14)
                .font(theme::FONT_SEMIBOLD)
                .color(theme::TEXT_PRIMARY),
            text(artist)
                .size(12)
                .font(theme::FONT_REGULAR)
                .color(theme::TEXT_SECONDARY),
        ]
        .spacing(2)
        .width(Length::Fill),
    ]
    .spacing(11)
    .align_y(Alignment::Center);

    if let Some(track) = current {
        let is_liked = app.liked_ids.contains(&track.id);
        let like_hover = app.anim.hover(AnimTarget::PlayerLikeBtn);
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
        meta_row = meta_row.push(anim::hover_wrap(
            button(
                container(icons::icon(heart_svg, 16.0, heart_color))
                    .width(30)
                    .height(30)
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
            AnimTarget::PlayerLikeBtn,
        ));
    }

    let prev_hover = app.anim.hover(AnimTarget::PlayerControl(1));
    let play_hover = app.anim.hover(AnimTarget::PlayerPlayBtn);
    let next_hover = app.anim.hover(AnimTarget::PlayerControl(2));

    let play_icon: Element<'a, Message> = if app.is_buffering {
        text("···")
            .size(13)
            .font(theme::FONT_BOLD)
            .color(theme::BTN_PRIMARY_TEXT)
            .into()
    } else if app.is_playing {
        icons::icon(&icons::PAUSE, 16.0, theme::BTN_PRIMARY_TEXT)
    } else {
        icons::icon(&icons::PLAY, 16.0, theme::BTN_PRIMARY_TEXT)
    };

    let controls = row![
        anim::hover_wrap(
            button(
                container(icons::icon(&icons::PREV, 16.0, theme::TEXT_PRIMARY))
                    .width(28)
                    .height(28)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .on_press(Message::PrevTrack)
            .style(theme::ghost_icon_btn_anim(
                prev_hover,
                false,
                accent,
                theme::RADIUS_CONTROL,
            ))
            .into(),
            AnimTarget::PlayerControl(1),
        ),
        anim::hover_wrap(
            button(
                container(play_icon)
                    .width(32)
                    .height(32)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .on_press(Message::TogglePlayPause)
            .style(theme::primary_pill_btn_anim(play_hover, accent))
            .into(),
            AnimTarget::PlayerPlayBtn,
        ),
        anim::hover_wrap(
            button(
                container(icons::icon(&icons::NEXT, 16.0, theme::TEXT_PRIMARY))
                    .width(28)
                    .height(28)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .on_press(Message::NextTrack)
            .style(theme::ghost_icon_btn_anim(
                next_hover,
                false,
                accent,
                theme::RADIUS_CONTROL,
            ))
            .into(),
            AnimTarget::PlayerControl(2),
        ),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    let display_pos = if app.is_seeking {
        app.seek_preview_ms
    } else {
        app.position_ms
    };
    let max_dur = (app.duration_ms.max(1)) as f32;
    let clamped_pos = (display_pos as f32).min(max_dur);

    let bottom_row = row![
        controls,
        text(format_duration(display_pos))
            .size(11)
            .color(theme::TEXT_TERTIARY)
            .align_x(Horizontal::Right)
            .width(34),
        slider(0.0..=max_dur, clamped_pos, Message::SeekPreview)
            .on_release(Message::SeekCommit)
            .step(1000.0_f32)
            .style(theme::accent_slider_style(accent))
            .width(Length::Fill),
        text(format_duration(app.duration_ms))
            .size(11)
            .color(theme::TEXT_TERTIARY)
            .align_x(Horizontal::Left)
            .width(34),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    container(
        column![top_bar, meta_row, bottom_row]
            .spacing(10)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding::from([8, 14]))
    .style(|_| theme::panel_style(theme::with_alpha(theme::BG_CANVAS, 0.42), 0.0))
    .into()
}
