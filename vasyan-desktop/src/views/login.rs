use crate::ui::{icons, theme};
use crate::{Message, VasyanApp};
use iced::widget::{button, column, container, row, text, text_input};
use iced::{Alignment, Color, Element, Length};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let brand = row![
        icons::logo_icon(36.0, 36.0, theme::TEXT_PRIMARY),
        text("vasyan")
            .size(28)
            .font(theme::FONT_BOLD)
            .color(theme::TEXT_PRIMARY),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut card = column![
        brand,
        text("Войдите в свой аккаунт")
            .size(13)
            .font(theme::FONT_REGULAR)
            .color(theme::TEXT_SECONDARY),
        text_input("Email", &app.email)
            .on_input(Message::EmailChanged)
            .on_submit(Message::SubmitLogin)
            .padding(12)
            .style(theme::glass_input_style(accent)),
        text_input("Пароль", &app.password)
            .secure(true)
            .on_input(Message::PasswordChanged)
            .on_submit(Message::SubmitLogin)
            .padding(12)
            .style(theme::glass_input_style(accent)),
    ]
    .spacing(12)
    .width(340);

    if let Some(ref err) = app.login_error {
        card = card.push(text(err).size(12).color(theme::DANGER));
    }

    let btn_label = if app.login_loading {
        "Вход..."
    } else {
        "Войти"
    };
    card = card.push(
        button(
            container(
                text(btn_label)
                    .size(14)
                    .font(theme::FONT_SEMIBOLD)
                    .color(theme::BTN_PRIMARY_TEXT),
            )
            .width(Length::Fill)
            .align_x(Alignment::Center),
        )
        .on_press(Message::SubmitLogin)
        .padding(12)
        .style(theme::primary_pill_btn),
    );

    let panel = container(card)
        .padding(32)
        .style(|_| theme::panel_style(theme::SURFACE_GLASS, theme::RADIUS_PANEL));

    container(panel)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}
