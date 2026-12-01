use crate::ui::{icons, theme};
use crate::{Message, Tab, VasyanApp};
use iced::widget::{button, container, horizontal_space, row, column, text, vertical_space};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let brand = container(
        row![
            icons::logo_icon(24.0, 18.0, theme::TEXT_PRIMARY),
            text("vasyan")
                .size(20)
                .font(theme::FONT_BOLD)
                .color(theme::TEXT_PRIMARY),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([6, 10]));

    let nav_item = |svg_bytes: &'static [u8], label: &'static str, tab: Tab, badge: Option<usize>| {
        let active = app.active_tab == tab;
        let fg = if active {
            accent
        } else {
            theme::TEXT_SECONDARY
        };
        let mut content = row![
            icons::icon(svg_bytes, 18.0, fg),
            text(label)
                .size(14)
                .font(if active {
                    theme::FONT_SEMIBOLD
                } else {
                    theme::FONT_MEDIUM
                })
                .color(fg),
        ]
        .spacing(11)
        .align_y(Alignment::Center);

        if let Some(count) = badge.filter(|&n| n > 0) {
            content = content.push(horizontal_space());
            content = content.push(
                container(
                    text(count.to_string())
                        .size(11)
                        .font(theme::FONT_MEDIUM)
                        .color(if active { accent } else { theme::TEXT_TERTIARY }),
                )
                .padding(Padding::from([2, 7]))
                .style(|_| theme::panel_style(theme::FILL, theme::RADIUS_PILL)),
            );
        }

        button(content)
            .width(Length::Fill)
            .padding(Padding::from([10, 12]))
            .on_press(Message::SelectTab(tab))
            .style(theme::sidebar_nav_btn(active, accent))
    };

    let settings_btn = nav_item(icons::SETTINGS, "Настройки", Tab::Settings, None);

    let logout_btn = button(
        row![
            icons::icon(icons::LOGOUT, 17.0, theme::TEXT_TERTIARY),
            text("Выйти")
                .size(13)
                .font(theme::FONT_MEDIUM)
                .color(theme::TEXT_TERTIARY),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .on_press(Message::Logout)
    .padding(Padding::from([9, 12]))
    .style(theme::ghost_icon_btn);

    let col = column![
        brand,
        vertical_space().height(6),
        nav_item(icons::HOME, "Главная", Tab::Home, None),
        nav_item(icons::SEARCH, "Поиск", Tab::Search, None),
        nav_item(icons::LIBRARY, "Медиатека", Tab::Library, None),
        nav_item(icons::QUEUE, "Очередь", Tab::Queue, Some(app.queue.len())),
        vertical_space(),
        settings_btn,
        logout_btn,
    ]
    .spacing(4)
    .width(Length::Fill)
    .height(Length::Fill);

    container(col)
        .width(210)
        .height(Length::Fill)
        .padding(14)
        .style(|_| theme::panel_style(theme::SIDEBAR_GLASS, 0.0))
        .into()
}
