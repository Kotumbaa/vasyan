use crate::ui::anim::{self, AnimTarget};
use crate::ui::{icons, theme};
use crate::{Message, PlaySource, VasyanApp};
use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let submit_hover = app.anim.hover(AnimTarget::SearchSubmit);
    let bar = row![
        container(icons::icon(&icons::SEARCH, 18.0, theme::TEXT_TERTIARY))
            .padding(Padding::from([0, 4])),
        text_input("Поиск треков и артистов...", &app.search_query)
            .on_input(Message::SearchQueryChanged)
            .on_submit(Message::SubmitSearch)
            .padding(12)
            .style(theme::glass_input_style(accent))
            .width(Length::Fill),
        anim::hover_wrap(
            button(
                text("Найти")
                    .size(14)
                    .font(theme::FONT_SEMIBOLD)
                    .color(theme::BTN_PRIMARY_TEXT),
            )
            .on_press(Message::SubmitSearch)
            .padding(Padding::from([12, 22]))
            .style(theme::primary_pill_btn_anim(submit_hover, accent))
            .into(),
            AnimTarget::SearchSubmit,
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = if app.search_loading {
        container(
            text("Поиск...")
                .size(14)
                .font(theme::FONT_REGULAR)
                .color(theme::TEXT_SECONDARY),
        )
        .padding(16)
        .into()
    } else if app.search_results.is_empty() {
        container(
            text("Введите название трека или имя артиста")
                .size(14)
                .font(theme::FONT_REGULAR)
                .color(theme::TEXT_TERTIARY),
        )
        .padding(16)
        .into()
    } else {
        let mut list = column![].spacing(4);
        for (idx, track) in app.search_results.iter().enumerate() {
            list = list.push(app.render_track_row_el(
                track,
                Message::PlayFrom(PlaySource::Search, idx),
                accent,
            ));
        }
        container(list)
            .width(Length::Fill)
            .padding(8)
            .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM))
            .into()
    };

    column![
        container(bar).padding(Padding {
            top: 40.0,
            right: 24.0,
            bottom: 12.0,
            left: 214.0,
        }),
        scrollable(
            container(body).padding(Padding {
                top: 0.0,
                right: 24.0,
                bottom: 24.0,
                left: 214.0,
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
