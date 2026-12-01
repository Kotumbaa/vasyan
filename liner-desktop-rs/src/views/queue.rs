use crate::ui::{components, icons, theme};
use crate::{Message, VasyanApp};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let header = row![
        column![
            text("Очередь воспроизведения")
                .size(24)
                .font(theme::FONT_BOLD)
                .color(theme::TEXT_PRIMARY),
            text(format!("{} треков", app.queue.len()))
                .size(12)
                .font(theme::FONT_REGULAR)
                .color(theme::TEXT_SECONDARY),
        ]
        .spacing(2),
        horizontal_space(),
        button(
            row![
                icons::icon(&icons::TRASH, 15.0, theme::TEXT_SECONDARY),
                text("Очистить")
                    .size(13)
                    .font(theme::FONT_MEDIUM)
                    .color(theme::TEXT_SECONDARY),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ClearQueue)
        .padding(Padding::from([8, 14]))
        .style(theme::card_btn_style(false, accent, theme::RADIUS_CONTROL)),
    ]
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = if app.queue.is_empty() {
        container(
            text("Очередь пуста — запустите любой трек или «Мою волну»")
                .size(14)
                .color(theme::TEXT_SECONDARY),
        )
        .padding(16)
        .into()
    } else {
        let mut list = column![].spacing(4);
        for (idx, track) in app.queue.iter().enumerate() {
            let is_cur = app.current_index == Some(idx);
            let is_liked = app.liked_ids.contains(&track.id);
            let cover = track
                .cover
                .as_ref()
                .and_then(|c| c.url.as_deref())
                .and_then(|u| app.cover_cache.get(u));
            list = list.push(components::track_row(
                track,
                cover,
                is_cur,
                is_liked,
                accent,
                Message::JumpToQueueIndex(idx),
                Message::ToggleLike(track.clone()),
            ));
        }
        container(list)
            .width(Length::Fill)
            .padding(8)
            .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM))
            .into()
    };

    column![
        container(header).padding(Padding {
            top: 22.0,
            right: 24.0,
            bottom: 12.0,
            left: 24.0,
        }),
        scrollable(
            container(body).padding(Padding {
                top: 0.0,
                right: 24.0,
                bottom: 24.0,
                left: 24.0,
            }),
        )
        .style(theme::glass_scrollable_style)
        .width(Length::Fill)
        .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
