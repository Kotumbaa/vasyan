use crate::ui::anim::{self, AnimTarget};
use crate::ui::{icons, theme};
use crate::{Message, Tab, VasyanApp};
use iced::widget::{button, column, container, horizontal_space, row, text, vertical_space};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let brand = container(
        row![
            icons::logo_icon(26.0, 26.0, theme::TEXT_PRIMARY),
            text("vasyan")
                .size(20)
                .font(theme::FONT_BOLD)
                .color(theme::TEXT_PRIMARY),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([6, 10]));

    let nav_item = |ic: &'static icons::Icon, label: &'static str, tab: Tab, badge: Option<usize>| {
        let active = app.active_tab == tab;
        let target = AnimTarget::NavTab(tab);
        let hover_t = app.anim.hover(target);
        let fg = if active {
            accent
        } else {
            anim::lerp_color(theme::TEXT_SECONDARY, theme::TEXT_PRIMARY, hover_t)
        };
        let mut content = row![
            icons::icon(ic, 18.0, fg),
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
                        .wrapping(text::Wrapping::None)
                        .color(if active { accent } else { theme::TEXT_TERTIARY }),
                )
                .padding(Padding::from([2, 7]))
                .style(|_| theme::panel_style(theme::FILL, theme::RADIUS_PILL)),
            );
        }

        anim::hover_wrap(
            button(content)
                .width(Length::Fill)
                .padding(Padding::from([9, 10]))
                .on_press(Message::SelectTab(tab))
                .style(theme::sidebar_nav_btn(active, hover_t, accent))
                .into(),
            target,
        )
    };

    let settings_btn = nav_item(&icons::SETTINGS, "Настройки", Tab::Settings, None);

    let logout_hover = app.anim.hover(AnimTarget::LogoutBtn);
    let logout_fg = anim::lerp_color(theme::TEXT_TERTIARY, theme::TEXT_PRIMARY, logout_hover);
    let logout_btn = anim::hover_wrap(
        button(
            row![
                icons::icon(&icons::LOGOUT, 17.0, logout_fg),
                text("Выйти")
                    .size(13)
                    .font(theme::FONT_MEDIUM)
                    .color(logout_fg),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .on_press(Message::Logout)
        .padding(Padding::from([8, 10]))
        .style(theme::ghost_icon_btn_anim(
            logout_hover,
            false,
            accent,
            theme::RADIUS_ITEM,
        ))
        .into(),
        AnimTarget::LogoutBtn,
    );

    let col = column![
        brand,
        vertical_space().height(6),
        nav_item(&icons::HOME, "Главная", Tab::Home, None),
        nav_item(&icons::SEARCH, "Поиск", Tab::Search, None),
        nav_item(&icons::LIBRARY, "Медиатека", Tab::Library, None),
        nav_item(&icons::QUEUE, "Очередь", Tab::Queue, Some(app.queue.len())),
        vertical_space(),
        settings_btn,
        logout_btn,
    ]
    .spacing(4)
    .width(Length::Fill)
    .height(Length::Fill);

    let card = container(col)
        .width(186)
        .height(Length::Fill)
        .padding(12)
        .style(|_| {
            theme::panel_style(
                Color::from_rgba(18.0 / 255.0, 21.0 / 255.0, 29.0 / 255.0, 0.72),
                theme::RADIUS_PANEL,
            )
        });

    container(card)
        .height(Length::Fill)
        .padding(Padding {
            top: 40.0,
            right: 0.0,
            bottom: 12.0,
            left: 12.0,
        })
        .into()
}
