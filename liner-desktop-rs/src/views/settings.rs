use crate::ui::anim::{self, AnimTarget};
use crate::ui::{icons, theme};
use crate::{Message, VasyanApp};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Padding};

pub fn view<'a>(app: &'a VasyanApp, accent: Color) -> Element<'a, Message> {
    let platforms = [
        ("youtube", "YouTube"),
        ("auto", "Авто"),
        ("soundcloud", "SoundCloud"),
    ];
    let mut platform_row = row![].spacing(8);
    for (i, (id, label)) in platforms.iter().enumerate() {
        let selected = app.preferred_platform == *id;
        let target = AnimTarget::SettingsPlatform(i);
        let hover_t = app.anim.hover(target);
        platform_row = platform_row.push(anim::hover_wrap(
            button(
                text(*label)
                    .size(13)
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
            .on_press(Message::SetPreferredPlatform((*id).to_string()))
            .padding(Padding::from([9, 16]))
            .style(theme::pill_btn_style(selected, hover_t, accent))
            .into(),
            target,
        ));
    }

    let source_card = container(
        column![
            text("Приоритет источника")
                .size(16)
                .font(theme::FONT_SEMIBOLD)
                .color(theme::TEXT_PRIMARY),
            text("YouTube (128–256 kbps AAC) напрямую или запасной SoundCloud через воркер")
                .size(12)
                .color(theme::TEXT_SECONDARY),
            platform_row,
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(18)
    .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM));

    let (cache_count, cache_bytes) = app.cache_stats;
    let cache_mb = (cache_bytes as f64) / (1024.0 * 1024.0);
    let cache_card = container(
        row![
            column![
                text("Локальный кэш аудио")
                    .size(16)
                    .font(theme::FONT_SEMIBOLD)
                    .color(theme::TEXT_PRIMARY),
                text(format!(
                    "{cache_count} треков · {cache_mb:.1} МБ / {} МБ",
                    app.cache_max_mb
                ))
                .size(12)
                .color(theme::TEXT_SECONDARY),
            ]
            .spacing(4),
            horizontal_space(),
            anim::hover_wrap(
                button(
                    row![
                        icons::icon(&icons::TRASH, 15.0, theme::TEXT_PRIMARY),
                        text("Очистить кэш")
                            .size(13)
                            .font(theme::FONT_MEDIUM)
                            .color(theme::TEXT_PRIMARY),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::ClearAudioCache)
                .padding(Padding::from([9, 16]))
                .style(theme::card_btn_style(
                    false,
                    app.anim.hover(AnimTarget::SettingsClearCache),
                    accent,
                    theme::RADIUS_CONTROL,
                ))
                .into(),
                AnimTarget::SettingsClearCache,
            ),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(18)
    .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM));

    let hotkeys_card = container(
        column![
            text("Горячие клавиши")
                .size(16)
                .font(theme::FONT_SEMIBOLD)
                .color(theme::TEXT_PRIMARY),
            text("Space — пауза / воспроизведение (вне поля поиска)")
                .size(13)
                .color(theme::TEXT_SECONDARY),
            text("← / → — перемотка на ±5 сек")
                .size(13)
                .color(theme::TEXT_SECONDARY),
            text("Ctrl + ← / Ctrl + → — предыдущий / следующий трек")
                .size(13)
                .color(theme::TEXT_SECONDARY),
        ]
        .spacing(6),
    )
    .width(Length::Fill)
    .padding(18)
    .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM));

    let toggle_label = if app.show_debug_logs {
        "Скрыть лог"
    } else {
        "Показать лог"
    };
    let mut debug_col = column![
        row![
            row![
                icons::icon(&icons::TERMINAL, 18.0, theme::TEXT_TERTIARY),
                column![
                    text("Дебаг-лог")
                        .size(16)
                        .font(theme::FONT_SEMIBOLD)
                        .color(theme::TEXT_PRIMARY),
                    text("Журнал сетевых запросов, декодера и кэша")
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                ]
                .spacing(2),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            horizontal_space(),
            button(
                text(toggle_label)
                    .size(13)
                    .font(theme::FONT_MEDIUM)
                    .color(if app.show_debug_logs {
                        theme::contrast_text_on(accent)
                    } else {
                        theme::TEXT_PRIMARY
                    }),
            )
            .on_press(Message::ToggleDebugLogs)
            .padding(Padding::from([8, 16]))
            .style(theme::pill_btn_style(app.show_debug_logs, 0.0, accent)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12);

    if app.show_debug_logs {
        let log_actions = row![
            horizontal_space(),
            button(
                row![
                    icons::icon(&icons::REFRESH, 14.0, theme::TEXT_PRIMARY),
                    text("Обновить").size(12).color(theme::TEXT_PRIMARY),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .on_press(Message::RefreshLogs)
            .padding(Padding::from([6, 12]))
            .style(theme::card_btn_style(false, 0.0, accent, theme::RADIUS_CONTROL)),
            button(
                row![
                    icons::icon(&icons::TRASH, 14.0, theme::TEXT_SECONDARY),
                    text("Очистить").size(12).color(theme::TEXT_SECONDARY),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ClearLogs)
            .padding(Padding::from([6, 12]))
            .style(theme::card_btn_style(false, 0.0, accent, theme::RADIUS_CONTROL)),
        ]
        .spacing(8);

        let mut lines = column![].spacing(4);
        if app.debug_logs.is_empty() {
            lines = lines.push(text("Логи пока пусты").size(12).color(theme::TEXT_TERTIARY));
        } else {
            for line in app.debug_logs.iter().rev() {
                lines = lines.push(text(line).size(11).color(theme::TEXT_PRIMARY));
            }
        }

        let log_box = scrollable(
            container(lines)
                .width(Length::Fill)
                .padding(12)
                .style(|_| theme::panel_style(theme::BG_CANVAS, theme::RADIUS_CONTROL)),
        )
        .height(260)
        .width(Length::Fill)
        .style(theme::glass_scrollable_style);

        debug_col = debug_col.push(log_actions).push(log_box);
    }

    let debug_card = container(debug_col)
        .width(Length::Fill)
        .padding(18)
        .style(|_| theme::panel_style(theme::FILL_SUBTLE, theme::RADIUS_ITEM));

    scrollable(
        column![
            text("Настройки")
                .size(24)
                .font(theme::FONT_BOLD)
                .color(theme::TEXT_PRIMARY),
            source_card,
            cache_card,
            hotkeys_card,
            debug_card,
        ]
        .spacing(14)
        .padding(Padding {
            top: 40.0,
            right: 24.0,
            bottom: 24.0,
            left: 214.0,
        }),
    )
    .style(theme::glass_scrollable_style)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
