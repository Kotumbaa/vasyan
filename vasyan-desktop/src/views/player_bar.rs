use crate::models::format_duration;
use crate::ui::anim::{self, AnimTarget};
use crate::ui::{components, icons, theme};
use crate::{Message, RepeatMode, VasyanApp};
use iced::alignment::Horizontal;
use iced::widget::{button, column, container, horizontal_space, row, slider, text};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let current = app.current_track();
    let title = current
        .map(|t| t.title.as_str())
        .unwrap_or("Ничего не играет");
    let artist = current
        .map(|t| t.artist_names())
        .unwrap_or_else(|| "Выберите трек".to_string());

    let repeat_svg = if app.repeat_mode == RepeatMode::One {
        &icons::REPEAT_ONE
    } else {
        &icons::REPEAT
    };
    let repeat_active = app.repeat_mode != RepeatMode::Off;

    let shuffle_hover = app.anim.hover(AnimTarget::PlayerControl(0));
    let shuffle_btn = anim::hover_wrap(
        button(
            container(icons::icon(
                &icons::SHUFFLE,
                16.0,
                if app.is_shuffled {
                    accent
                } else {
                    anim::lerp_color(theme::TEXT_TERTIARY, theme::TEXT_PRIMARY, shuffle_hover)
                },
            ))
            .width(32)
            .height(32)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .on_press(Message::ToggleShuffle)
        .style(theme::ghost_icon_btn_anim(
            shuffle_hover,
            app.is_shuffled,
            accent,
            theme::RADIUS_CONTROL,
        ))
        .into(),
        AnimTarget::PlayerControl(0),
    );

    let prev_hover = app.anim.hover(AnimTarget::PlayerControl(1));
    let prev_btn = anim::hover_wrap(
        button(
            container(icons::icon(&icons::PREV, 18.0, theme::TEXT_PRIMARY))
                .width(34)
                .height(34)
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
    );

    let play_content: Element<'a, Message> = if app.is_buffering {
        text("···")
            .size(15)
            .font(theme::FONT_BOLD)
            .color(theme::BTN_PRIMARY_TEXT)
            .into()
    } else if app.is_playing {
        icons::icon(&icons::PAUSE, 18.0, theme::BTN_PRIMARY_TEXT)
    } else {
        icons::icon(&icons::PLAY, 18.0, theme::BTN_PRIMARY_TEXT)
    };

    let play_hover = app.anim.hover(AnimTarget::PlayerPlayBtn);
    let play_btn = anim::hover_wrap(
        button(
            container(play_content)
                .width(36)
                .height(36)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .padding(0)
        .on_press(Message::TogglePlayPause)
        .style(theme::primary_pill_btn_anim(play_hover, accent))
        .into(),
        AnimTarget::PlayerPlayBtn,
    );

    let next_hover = app.anim.hover(AnimTarget::PlayerControl(2));
    let next_btn = anim::hover_wrap(
        button(
            container(icons::icon(&icons::NEXT, 18.0, theme::TEXT_PRIMARY))
                .width(34)
                .height(34)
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
    );

    let repeat_hover = app.anim.hover(AnimTarget::PlayerControl(3));
    let repeat_btn = anim::hover_wrap(
        button(
            container(icons::icon(
                repeat_svg,
                16.0,
                if repeat_active {
                    accent
                } else {
                    anim::lerp_color(theme::TEXT_TERTIARY, theme::TEXT_PRIMARY, repeat_hover)
                },
            ))
            .width(32)
            .height(32)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .on_press(Message::CycleRepeat)
        .style(theme::ghost_icon_btn_anim(
            repeat_hover,
            repeat_active,
            accent,
            theme::RADIUS_CONTROL,
        ))
        .into(),
        AnimTarget::PlayerControl(3),
    );

    let controls = row![shuffle_btn, prev_btn, play_btn, next_btn, repeat_btn]
        .spacing(8)
        .align_y(Alignment::Center);

    let display_pos = if app.is_seeking {
        app.seek_preview_ms
    } else {
        app.position_ms
    };
    let max_dur = (app.duration_ms.max(1)) as f32;
    let clamped_pos = (display_pos as f32).min(max_dur);

    let progress_row = row![
        text(format_duration(display_pos))
            .size(11)
            .font(theme::FONT_REGULAR)
            .color(theme::TEXT_TERTIARY)
            .align_x(Horizontal::Right)
            .width(38),
        slider(0.0..=max_dur, clamped_pos, Message::SeekPreview)
            .on_release(Message::SeekCommit)
            .step(1000.0_f32)
            .style(theme::accent_slider_style(accent))
            .width(Length::Fill),
        text(format_duration(app.duration_ms))
            .size(11)
            .font(theme::FONT_REGULAR)
            .color(theme::TEXT_TERTIARY)
            .align_x(Horizontal::Left)
            .width(38),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let center_col = column![controls, progress_row]
        .spacing(5)
        .align_x(Alignment::Center)
        .width(Length::FillPortion(3));

    let current_cover = current
        .and_then(|t| t.cover.as_ref())
        .and_then(|c| c.url.as_deref())
        .and_then(|u| app.cover_cache.get(u));

    let track_t = app.anim.track_switch_progress();
    let mut meta_col = column![
        text(title)
            .size(14)
            .font(theme::FONT_MEDIUM)
            .color(theme::with_alpha(theme::TEXT_PRIMARY, track_t)),
    ]
    .spacing(3)
    .width(Length::Fill);

    let artist_row = if let Some(ref src) = app.active_source {
        row![
            text(artist)
                .size(12)
                .font(theme::FONT_REGULAR)
                .color(theme::with_alpha(theme::TEXT_SECONDARY, track_t)),
            container(
                text(src.as_str())
                    .size(10)
                    .font(theme::FONT_SEMIBOLD)
                    .color(accent),
            )
            .padding(Padding::from([1, 6]))
            .style(move |_| theme::panel_style(theme::with_alpha(accent, 0.16), theme::RADIUS_PILL)),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
    } else {
        row![text(artist)
            .size(12)
            .font(theme::FONT_REGULAR)
            .color(theme::TEXT_SECONDARY)]
    };
    meta_col = meta_col.push(artist_row);

    let meta_hover = app.anim.hover(AnimTarget::PlayerTrackMeta);
    let meta_btn = anim::hover_wrap(
        button(
            row![
                components::cover_art_opacity(current_cover, 50.0, theme::RADIUS_CONTROL, track_t),
                meta_col,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([4, 6]))
        .width(Length::Fill)
        .on_press(Message::ToggleNowPlaying)
        .style(theme::ghost_icon_btn_anim(
            meta_hover,
            false,
            accent,
            theme::RADIUS_ITEM,
        ))
        .into(),
        AnimTarget::PlayerTrackMeta,
    );

    let mut track_info = row![meta_btn]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(2));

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
        track_info = track_info.push(anim::hover_wrap(
            button(
                container(icons::icon(heart_svg, 17.0, heart_color))
                    .width(34)
                    .height(34)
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

    let vol_svg = if app.volume <= 0.01 {
        &icons::VOLUME_MUTE
    } else {
        &icons::VOLUME
    };
    let np_hover = app.anim.hover(AnimTarget::PlayerNowPlayingToggle);
    let np_btn = anim::hover_wrap(
        button(
            container(icons::icon(
                &icons::LYRICS,
                16.0,
                if app.show_now_playing {
                    accent
                } else {
                    anim::lerp_color(theme::TEXT_TERTIARY, theme::TEXT_PRIMARY, np_hover)
                },
            ))
            .width(32)
            .height(32)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .on_press(Message::ToggleNowPlaying)
        .style(theme::ghost_icon_btn_anim(
            np_hover,
            app.show_now_playing,
            accent,
            theme::RADIUS_CONTROL,
        ))
        .into(),
        AnimTarget::PlayerNowPlayingToggle,
    );

    let q_hover = app.anim.hover(AnimTarget::PlayerQueueToggle);
    let q_btn = anim::hover_wrap(
        button(
            container(icons::icon(
                &icons::QUEUE,
                16.0,
                if app.show_queue_drawer {
                    accent
                } else {
                    anim::lerp_color(theme::TEXT_TERTIARY, theme::TEXT_PRIMARY, q_hover)
                },
            ))
            .width(32)
            .height(32)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .on_press(Message::ToggleQueueDrawer)
        .style(theme::ghost_icon_btn_anim(
            q_hover,
            app.show_queue_drawer,
            accent,
            theme::RADIUS_CONTROL,
        ))
        .into(),
        AnimTarget::PlayerQueueToggle,
    );

    let mini_hover = app.anim.hover(AnimTarget::PlayerMiniToggle);
    let mini_btn = anim::hover_wrap(
        button(
            container(icons::icon(
                &icons::MINI_PLAYER,
                16.0,
                if app.is_mini_player {
                    accent
                } else {
                    anim::lerp_color(theme::TEXT_TERTIARY, theme::TEXT_PRIMARY, mini_hover)
                },
            ))
            .width(32)
            .height(32)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .on_press(Message::ToggleMiniPlayer)
        .style(theme::ghost_icon_btn_anim(
            mini_hover,
            app.is_mini_player,
            accent,
            theme::RADIUS_CONTROL,
        ))
        .into(),
        AnimTarget::PlayerMiniToggle,
    );

    let right_col = container(
        row![
            horizontal_space(),
            np_btn,
            q_btn,
            mini_btn,
            icons::icon(vol_svg, 17.0, theme::TEXT_SECONDARY),
            slider(0.0..=1.0, app.volume, Message::VolumeChanged)
                .on_release(Message::VolumeCommit)
                .step(0.01_f32)
                .style(theme::accent_slider_style(accent))
                .width(105),
            text(format!("{}%", (app.volume * 100.0).round() as i32))
                .size(11)
                .font(theme::FONT_REGULAR)
                .color(theme::TEXT_TERTIARY)
                .width(34),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::FillPortion(2));

    let main_row = row![track_info, center_col, right_col]
        .spacing(20)
        .align_y(Alignment::Center);

    let mut bar_col = column![];
    if let Some(ref err) = app.player_error {
        let short_err: String = if err.chars().count() > 160 {
            let prefix: String = err.chars().take(157).collect();
            format!("{prefix}...")
        } else {
            err.clone()
        };
        bar_col = bar_col.push(
            text(short_err)
                .size(11)
                .font(theme::FONT_MEDIUM)
                .color(theme::DANGER),
        );
    }
    bar_col = bar_col.push(main_row);

    container(bar_col.spacing(4))
        .width(Length::Fill)
        .padding(Padding::from([10, 20]))
        .style(|_| theme::panel_style(theme::PLAYER_GLASS, 0.0))
        .into()
}
