use crate::ui::anim::{self, AnimTarget};
use crate::ui::{components, icons, theme};
use crate::{Message, VasyanApp};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let close_hover = app.anim.hover(AnimTarget::DrawerClose);
    let header = row![
        column![
            text("Очередь")
                .size(16)
                .font(theme::FONT_SEMIBOLD)
                .color(theme::TEXT_PRIMARY),
            text(format!("{} треков", app.queue.len()))
                .size(11)
                .color(theme::TEXT_TERTIARY),
        ]
        .spacing(2),
        horizontal_space(),
        anim::hover_wrap(
            button(
                container(icons::icon(&icons::WIN_CLOSE, 14.0, theme::TEXT_SECONDARY))
                    .width(28)
                    .height(28)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .on_press(Message::ToggleQueueDrawer)
            .style(theme::ghost_icon_btn_anim(
                close_hover,
                false,
                accent,
                theme::RADIUS_CONTROL,
            ))
            .into(),
            AnimTarget::DrawerClose,
        ),
    ]
    .align_y(Alignment::Center);

    let list_el: Element<'a, Message> = if app.queue.is_empty() {
        container(
            text("Очередь пуста")
                .size(13)
                .color(theme::TEXT_TERTIARY),
        )
        .padding(12)
        .into()
    } else {
        let mut list = column![].spacing(4);
        for (idx, track) in app.queue.iter().enumerate() {
            let is_cur = app.current_index == Some(idx);
            let target = AnimTarget::DrawerRow(idx);
            let hover_t = app.anim.hover(target);
            let cover = track
                .cover
                .as_ref()
                .and_then(|c| c.url.as_deref())
                .and_then(|u| app.cover_cache.get(u));
            list = list.push(anim::hover_wrap(
                button(
                    row![
                        components::cover_art(cover, 34.0, theme::RADIUS_TILE),
                        column![
                            text(&track.title)
                                .size(13)
                                .font(theme::FONT_MEDIUM)
                                .color(if is_cur { accent } else { theme::TEXT_PRIMARY }),
                            text(track.artist_names())
                                .size(11)
                                .color(theme::TEXT_SECONDARY),
                        ]
                        .spacing(1)
                        .width(Length::Fill),
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([6, 8]))
                .on_press(Message::JumpToQueueIndex(idx))
                .style(theme::track_row_btn(is_cur, hover_t, accent))
                .into(),
                target,
            ));
        }
        scrollable(list)
            .style(theme::glass_scrollable_style)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    container(
        column![header, list_el]
            .spacing(12)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(272)
    .height(Length::Fill)
    .padding(Padding {
        top: 40.0,
        right: 12.0,
        bottom: 12.0,
        left: 12.0,
    })
    .style(|_| theme::panel_style(theme::SIDEBAR_GLASS, 0.0))
    .into()
}
