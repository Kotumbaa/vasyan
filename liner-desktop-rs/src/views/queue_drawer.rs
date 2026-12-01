use crate::ui::anim::{self, AnimTarget};
use crate::ui::{components, icons, theme};
use crate::{Message, VasyanApp};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let drawer_t = app.anim.queue_drawer_progress();
    let close_hover = app.anim.hover(AnimTarget::DrawerClose);
    let header = row![
        column![
            text("Очередь")
                .size(16)
                .font(theme::FONT_SEMIBOLD)
                .color(theme::with_alpha(theme::TEXT_PRIMARY, drawer_t)),
            text(format!("{} треков", app.queue.len()))
                .size(11)
                .color(theme::with_alpha(theme::TEXT_TERTIARY, drawer_t)),
        ]
        .spacing(2),
        horizontal_space(),
        anim::hover_wrap(
            button(
                container(icons::icon(
                    &icons::WIN_CLOSE,
                    14.0,
                    theme::with_alpha(theme::TEXT_SECONDARY, drawer_t),
                ))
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
                .color(theme::with_alpha(theme::TEXT_TERTIARY, drawer_t)),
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
            let title_col = if is_cur {
                theme::with_alpha(accent, drawer_t)
            } else {
                theme::with_alpha(theme::TEXT_PRIMARY, drawer_t)
            };
            list = list.push(anim::hover_wrap(
                button(
                    row![
                        components::cover_art_opacity(cover, 34.0, theme::RADIUS_TILE, drawer_t),
                        column![
                            text(&track.title)
                                .size(13)
                                .font(theme::FONT_MEDIUM)
                                .wrapping(text::Wrapping::None)
                                .color(title_col),
                            text(track.artist_names())
                                .size(11)
                                .wrapping(text::Wrapping::None)
                                .color(theme::with_alpha(theme::TEXT_SECONDARY, drawer_t)),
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
                .style(theme::track_row_btn(is_cur, hover_t * drawer_t, accent))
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

    let card = container(
        column![header, list_el]
            .spacing(12)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(272)
    .height(Length::Fill)
    .padding(14)
    .style(move |_| {
        theme::panel_style(
            Color::from_rgba(18.0 / 255.0, 21.0 / 255.0, 29.0 / 255.0, 0.84 * drawer_t),
            theme::RADIUS_PANEL,
        )
    });

    container(row![horizontal_space(), card])
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 40.0,
            right: 12.0,
            bottom: 12.0,
            left: 0.0,
        })
        .into()
}
