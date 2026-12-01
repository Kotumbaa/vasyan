use crate::ui::anim::{self, AnimTarget};
use crate::ui::{components, icons, theme};
use crate::{Message, PlaySource, VasyanApp};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    if let Some((ref pl_id, ref pl_title)) = app.selected_playlist {
        let hero_cover = app
            .playlists
            .iter()
            .find(|p| &p.id == pl_id)
            .and_then(|p| p.cover_urls.first())
            .and_then(|u| app.cover_cache.get(u));

        let back_hover = app.anim.hover(AnimTarget::PlaylistBack);
        let play_all_hover = app.anim.hover(AnimTarget::PlaylistPlayAll);

        let header = row![
            anim::hover_wrap(
                button(
                    row![
                        icons::icon(&icons::CHEVRON_LEFT, 16.0, theme::TEXT_PRIMARY),
                        text("Назад")
                            .size(13)
                            .font(theme::FONT_MEDIUM)
                            .color(theme::TEXT_PRIMARY),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::ClosePlaylist)
                .padding(Padding::from([8, 14]))
                .style(theme::card_btn_style(
                    false,
                    back_hover,
                    accent,
                    theme::RADIUS_CONTROL,
                ))
                .into(),
                AnimTarget::PlaylistBack,
            ),
            components::cover_art(hero_cover, 54.0, theme::RADIUS_CONTROL),
            column![
                text(pl_title)
                    .size(22)
                    .font(theme::FONT_BOLD)
                    .color(theme::TEXT_PRIMARY),
                text(format!("{} треков", app.playlist_tracks.len()))
                    .size(12)
                    .font(theme::FONT_REGULAR)
                    .color(theme::TEXT_SECONDARY),
            ]
            .spacing(2),
            horizontal_space(),
            anim::hover_wrap(
                button(
                    row![
                        icons::icon(&icons::PLAY, 14.0, theme::BTN_PRIMARY_TEXT),
                        text("Слушать всё")
                            .size(13)
                            .font(theme::FONT_SEMIBOLD)
                            .color(theme::BTN_PRIMARY_TEXT),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::PlayFrom(PlaySource::Playlist, 0))
                .padding(Padding::from([10, 18]))
                .style(theme::primary_pill_btn_anim(play_all_hover, accent))
                .into(),
                AnimTarget::PlaylistPlayAll,
            ),
        ]
        .spacing(14)
        .align_y(Alignment::Center);

        let mut content = column![header].spacing(16).padding(Padding {
            top: 40.0,
            right: 24.0,
            bottom: 24.0,
            left: 214.0,
        });
        if app.playlist_loading {
            content = content.push(
                text("Загрузка треков...")
                    .size(14)
                    .color(theme::TEXT_SECONDARY),
            );
        } else if app.playlist_tracks.is_empty() {
            content = content.push(
                text("В плейлисте пока нет треков")
                    .size(14)
                    .color(theme::TEXT_SECONDARY),
            );
        } else {
            let mut list = column![].spacing(4);
            for (idx, track) in app.playlist_tracks.iter().enumerate() {
                list = list.push(app.render_track_row_el(
                    track,
                    Message::PlayFrom(PlaySource::Playlist, idx),
                    accent,
                ));
            }
            content = content.push(
                container(list)
                    .width(Length::Fill)
                    .padding(8)
                    .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM)),
            );
        }

        return scrollable(content)
            .style(theme::glass_scrollable_style)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }

    let mut content = column![
        text("Медиатека")
            .size(24)
            .font(theme::FONT_BOLD)
            .color(theme::TEXT_PRIMARY),
    ]
    .spacing(16)
    .padding(Padding {
        top: 40.0,
        right: 24.0,
        bottom: 24.0,
        left: 214.0,
    });

    // Featured "Мне нравится" hero tile + user playlists grid
    let liked_hero_hover = app.anim.hover(AnimTarget::LikedHero);
    let liked_hero_btn = anim::hover_wrap(
        button(
            row![
                container(icons::icon(&icons::HEART_FILL, 20.0, theme::TEXT_PRIMARY))
                    .width(44)
                    .height(44)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(move |_| {
                        theme::gradient_panel_style(
                            theme::LIKED_VIOLET_START,
                            theme::LIKED_VIOLET_END,
                            2.3 + liked_hero_hover * 0.35,
                            theme::RADIUS_CONTROL,
                        )
                    }),
                column![
                    text("Мне нравится")
                        .size(15)
                        .font(theme::FONT_SEMIBOLD)
                        .color(theme::TEXT_PRIMARY),
                    text(format!("{} любимых треков", app.liked_tracks.len()))
                        .size(12)
                        .font(theme::FONT_REGULAR)
                        .color(theme::TEXT_SECONDARY),
                ]
                .spacing(2)
                .width(Length::Fill),
                icons::icon(&icons::PLAY, 18.0, accent),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(12)
        .on_press(Message::PlayFrom(PlaySource::Liked, 0))
        .style(theme::card_btn_style(
            false,
            liked_hero_hover,
            accent,
            theme::RADIUS_ITEM,
        ))
        .into(),
        AnimTarget::LikedHero,
    );

    content = content.push(liked_hero_btn);

    if !app.playlists.is_empty() {
        content = content.push(components::section_header(
            &icons::LIBRARY,
            "Плейлисты",
        ));
        for (row_idx, chunk) in app.playlists.chunks(3).enumerate() {
            let mut pl_row = row![].spacing(10);
            for (col_idx, pl) in chunk.iter().enumerate() {
                let pl_idx = row_idx * 3 + col_idx;
                let target = AnimTarget::PlaylistCard(pl_idx);
                let hover_t = app.anim.hover(target);
                let cover = pl
                    .cover_urls
                    .first()
                    .and_then(|u| app.cover_cache.get(u));
                let card = anim::hover_wrap(
                    button(
                        row![
                            components::cover_art(cover, 44.0, theme::RADIUS_CONTROL),
                            column![
                                text(&pl.title)
                                    .size(14)
                                    .font(theme::FONT_MEDIUM)
                                    .color(theme::TEXT_PRIMARY),
                                text(format!("{} треков", pl.track_count))
                                    .size(12)
                                    .font(theme::FONT_REGULAR)
                                    .color(theme::TEXT_TERTIARY),
                            ]
                            .spacing(3)
                            .width(Length::Fill),
                            icons::icon(&icons::PLAY, 14.0, theme::with_alpha(accent, hover_t)),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::FillPortion(1))
                    .padding(12)
                    .on_press(Message::OpenPlaylist(pl.id.clone(), pl.title.clone()))
                    .style(theme::card_btn_style(
                        false,
                        hover_t,
                        accent,
                        theme::RADIUS_ITEM,
                    ))
                    .into(),
                    target,
                );
                pl_row = pl_row.push(card);
            }
            for _ in chunk.len()..3 {
                pl_row = pl_row.push(container(horizontal_space()).width(Length::FillPortion(1)));
            }
            content = content.push(pl_row);
        }
    }

    content = content.push(components::section_header(
        &icons::HEART_LINE,
        "Любимые треки",
    ));

    if app.library_loading && app.liked_tracks.is_empty() {
        content = content.push(text("Загрузка...").size(14).color(theme::TEXT_SECONDARY));
    } else if app.liked_tracks.is_empty() {
        content = content.push(
            text("Пока нет понравившихся треков")
                .size(14)
                .color(theme::TEXT_TERTIARY),
        );
    } else {
        let mut list = column![].spacing(4);
        for (idx, track) in app.liked_tracks.iter().enumerate() {
            list = list.push(app.render_track_row_el(
                track,
                Message::PlayFrom(PlaySource::Liked, idx),
                accent,
            ));
        }
        content = content.push(
            container(list)
                .width(Length::Fill)
                .padding(8)
                .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM)),
        );
    }

    scrollable(content)
        .style(theme::glass_scrollable_style)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
