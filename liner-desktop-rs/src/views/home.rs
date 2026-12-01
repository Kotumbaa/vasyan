use crate::ui::anim::{self, AnimTarget};
use crate::ui::{components, icons, theme};
use crate::{Message, PlaySource, VasyanApp, WAVE_VIBES};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let mut vibes_row = row![].spacing(8);
    for (i, &(id, label)) in WAVE_VIBES.iter().enumerate() {
        let selected = app.wave_vibe == id;
        let vibe_id = id.to_string();
        let target = AnimTarget::WaveVibe(i);
        let hover_t = app.anim.hover(target);
        vibes_row = vibes_row.push(anim::hover_wrap(
            button(
                text(label)
                    .size(12)
                    .font(if selected {
                        theme::FONT_SEMIBOLD
                    } else {
                        theme::FONT_MEDIUM
                    })
                    .color(if selected {
                        theme::contrast_text_on(accent)
                    } else {
                        anim::lerp_color(theme::TEXT_SECONDARY, theme::TEXT_PRIMARY, hover_t)
                    }),
            )
            .on_press(Message::SelectWaveVibe(vibe_id))
            .padding(Padding::from([6, 13]))
            .style(theme::pill_btn_style(selected, hover_t, accent))
            .into(),
            target,
        ));
    }

    let wave_action_msg = if app.is_wave_active && !app.queue.is_empty() {
        Message::TogglePlayPause
    } else {
        Message::StartMyWave
    };
    let (wave_icon, wave_btn_label) = if app.is_wave_active && app.is_buffering {
        (&icons::WAVE, "Загрузка...")
    } else if app.is_wave_active && app.is_playing {
        (&icons::PAUSE, "Пауза")
    } else if app.is_wave_active {
        (&icons::PLAY, "Продолжить")
    } else {
        (&icons::PLAY, "Запустить")
    };

    let wave_btn_hover = app.anim.hover(AnimTarget::WaveActionBtn);
    let grad_shift = app.anim.gradient_shift();
    let wave_banner = anim::hover_wrap(
        container(
            column![
                row![
                    column![
                        row![
                            icons::icon(&icons::WAVE, 22.0, accent),
                            text("Моя волна")
                                .size(24)
                                .font(theme::FONT_BOLD)
                                .color(theme::TEXT_PRIMARY),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                        text("Бесконечный поток музыки по твоим вкусам и настроению")
                            .size(13)
                            .font(theme::FONT_REGULAR)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(5)
                    .width(Length::Fill),
                    anim::hover_wrap(
                        button(
                            row![
                                icons::icon(wave_icon, 15.0, theme::BTN_PRIMARY_TEXT),
                                text(wave_btn_label)
                                    .size(14)
                                    .font(theme::FONT_SEMIBOLD)
                                    .color(theme::BTN_PRIMARY_TEXT),
                            ]
                            .spacing(7)
                            .align_y(Alignment::Center),
                        )
                        .on_press(wave_action_msg)
                        .padding(Padding::from([10, 20]))
                        .style(theme::primary_pill_btn_anim(wave_btn_hover, accent))
                        .into(),
                        AnimTarget::WaveActionBtn,
                    ),
                ]
                .align_y(Alignment::Center),
                vibes_row,
            ]
            .spacing(14),
        )
        .width(Length::Fill)
        .padding(22)
        .style(move |_| {
            let start_alpha = anim::lerp_f32(0.18, 0.34, grad_shift);
            let end_alpha = anim::lerp_f32(0.46, 0.62, grad_shift);
            let angle = 2.35 + anim::lerp_f32(-0.22, 0.28, grad_shift);
            theme::gradient_panel_style(
                theme::with_alpha(accent, start_alpha),
                theme::with_alpha(theme::AMBIENT_VIOLET, end_alpha),
                angle,
                theme::RADIUS_PANEL,
            )
        })
        .into(),
        AnimTarget::WaveBanner,
    );

    let mut content = column![wave_banner].spacing(22).padding(24);

    // Quick-access 2-column grid (6 tracks -> 3 rows x 2 columns)
    let quick_count = app.popular.len().min(6);
    if quick_count > 0 {
        let current_id = app.current_track().map(|t| t.id.as_str());
        let mut quick_grid = column![].spacing(8);
        for row_idx in (0..quick_count).step_by(2) {
            let mut tile_row = row![].spacing(8);
            for col_idx in 0..2 {
                let idx = row_idx + col_idx;
                if let Some(track) = app.popular.get(idx) {
                    let is_cur = current_id == Some(track.id.as_str());
                    let target = AnimTarget::QuickTile(idx);
                    let hover_t = app.anim.hover(target);
                    let cover = track
                        .cover
                        .as_ref()
                        .and_then(|c| c.url.as_deref())
                        .and_then(|u| app.cover_cache.get(u));
                    let tile = anim::hover_wrap(
                        button(
                            row![
                                components::cover_art(cover, 42.0, theme::RADIUS_CONTROL),
                                column![
                                    text(&track.title)
                                        .size(13)
                                        .font(theme::FONT_MEDIUM)
                                        .color(if is_cur { accent } else { theme::TEXT_PRIMARY }),
                                    text(track.artist_names())
                                        .size(11)
                                        .font(theme::FONT_REGULAR)
                                        .color(theme::TEXT_SECONDARY),
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::FillPortion(1))
                        .padding(Padding::from([7, 10]))
                        .on_press(Message::PlayFrom(PlaySource::Popular, idx))
                        .style(theme::card_btn_style(
                            is_cur,
                            hover_t,
                            accent,
                            theme::RADIUS_ITEM,
                        ))
                        .into(),
                        target,
                    );
                    tile_row = tile_row.push(tile);
                } else {
                    tile_row =
                        tile_row.push(container(horizontal_space()).width(Length::FillPortion(1)));
                }
            }
            quick_grid = quick_grid.push(tile_row);
        }
        content = content.push(quick_grid);
    }

    // Daily mixes ("Твои миксы")
    if !app.mixes.is_empty() {
        content = content.push(components::section_header(&icons::SPARKLES, "Твои миксы"));
        let mut mixes_row = row![].spacing(12);
        for (mix_idx, mix) in app.mixes.iter().enumerate() {
            let target = AnimTarget::MixCard(mix_idx);
            let hover_t = app.anim.hover(target);
            let cover = mix
                .tracks
                .first()
                .and_then(|t| t.cover.as_ref())
                .and_then(|c| c.url.as_deref())
                .and_then(|u| app.cover_cache.get(u));
            let card = anim::hover_wrap(
                button(
                    column![
                        components::cover_art(cover, 136.0, theme::RADIUS_ITEM),
                        text(&mix.title)
                            .size(14)
                            .font(theme::FONT_SEMIBOLD)
                            .color(theme::TEXT_PRIMARY),
                        text(format!("{} треков", mix.tracks.len()))
                            .size(12)
                            .font(theme::FONT_REGULAR)
                            .color(theme::TEXT_TERTIARY),
                    ]
                    .spacing(6),
                )
                .width(160)
                .padding(12)
                .on_press(Message::PlayFrom(PlaySource::Mix(mix_idx), 0))
                .style(theme::card_btn_style(
                    false,
                    hover_t,
                    accent,
                    theme::RADIUS_BIG_ART,
                ))
                .into(),
                target,
            );
            mixes_row = mixes_row.push(card);
        }
        content = content.push(
            scrollable(mixes_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ))
                .style(theme::glass_scrollable_style)
                .width(Length::Fill),
        );
    }

    // Trending ("В тренде") in 2 side-by-side FillSubtle glass panels
    content = content.push(components::section_header(&icons::FIRE, "В тренде"));
    if app.home_loading && app.popular.is_empty() {
        content = content.push(
            text("Загрузка...")
                .size(14)
                .font(theme::FONT_REGULAR)
                .color(theme::TEXT_SECONDARY),
        );
    } else if !app.popular.is_empty() {
        let mid = (app.popular.len() + 1) / 2;
        let mut left_col = column![].spacing(4);
        let mut right_col = column![].spacing(4);
        for (idx, track) in app.popular.iter().enumerate() {
            let row_el = app.render_track_row_el(
                track,
                Message::PlayFrom(PlaySource::Popular, idx),
                accent,
            );
            if idx < mid {
                left_col = left_col.push(row_el);
            } else {
                right_col = right_col.push(row_el);
            }
        }
        let left_panel = container(left_col)
            .width(Length::FillPortion(1))
            .padding(8)
            .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM));
        let right_panel = container(right_col)
            .width(Length::FillPortion(1))
            .padding(8)
            .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM));
        content = content.push(row![left_panel, right_panel].spacing(12).width(Length::Fill));
    }

    scrollable(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::glass_scrollable_style)
        .into()
}
