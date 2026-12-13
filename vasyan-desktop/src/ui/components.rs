use crate::models::{format_duration, Track};
use crate::ui::anim::{self, AnimTarget};
use crate::ui::{icons, theme};
use crate::Message;
use iced::gradient;
use iced::widget::{
    button, column, container, horizontal_space, image, mouse_area, row, stack, text,
};
use iced::{
    Alignment, Background, Color, ContentFit, Element, Gradient, Length, Padding, Radians,
};

pub fn atmospheric_backdrop<'a>(
    backdrop_col: Color,
    blurred: Option<&image::Handle>,
    art_opacity: f32,
    gradient_shift: f32,
    tab_progress: f32,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let base_layer = container(horizontal_space())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| theme::panel_style(theme::BG_CANVAS, 0.0));

    let scrim = container(horizontal_space())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| {
            let top_alpha = anim::lerp_f32(0.48, 0.66, gradient_shift)
                * anim::lerp_f32(0.84, 1.0, tab_progress);
            let angle = std::f32::consts::PI + anim::lerp_f32(-0.18, 0.18, gradient_shift);
            let grad = gradient::Linear::new(Radians(angle))
                .add_stop(0.0, theme::with_alpha(backdrop_col, top_alpha))
                .add_stop(0.45, theme::with_alpha(theme::BG_CANVAS, 0.86))
                .add_stop(1.0, theme::with_alpha(theme::BG_CANVAS, 0.98));
            container::Style {
                background: Some(Background::Gradient(Gradient::Linear(grad))),
                ..Default::default()
            }
        });

    if let Some(blurred_handle) = blurred {
        let art_layer = container(
            image(blurred_handle.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Cover)
                .opacity(art_opacity),
        )
        .width(Length::Fill)
        .height(Length::Fill);

        stack![base_layer, art_layer, scrim, content]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        stack![base_layer, scrim, content]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

pub fn titlebar<'a, M: Clone + 'a>(
    show_brand: bool,
    on_drag: M,
    on_min: M,
    on_max: M,
    on_close: M,
) -> Element<'a, M> {
    let left_brand: Element<'a, M> = if show_brand {
        row![
            icons::logo_icon(18.0, 14.0, theme::TEXT_PRIMARY),
            text("vasyan")
                .size(13)
                .font(theme::FONT_SEMIBOLD)
                .color(theme::TEXT_SECONDARY),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    } else {
        horizontal_space().into()
    };

    let drag_zone = mouse_area(
        container(
            row![left_brand, horizontal_space()]
                .align_y(Alignment::Center)
                .padding(Padding::from([0, 14])),
        )
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .on_press(on_drag);

    let ctrl_btn = |ic: &'static icons::Icon, msg: M, is_close: bool| {
        button(
            container(icons::icon(ic, 14.0, theme::TEXT_PRIMARY))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(42)
        .height(34)
        .padding(0)
        .on_press(msg)
        .style(theme::window_ctrl_btn(is_close))
    };

    container(
        row![
            drag_zone,
            ctrl_btn(&icons::WIN_MIN, on_min, false),
            ctrl_btn(&icons::WIN_MAX, on_max, false),
            ctrl_btn(&icons::WIN_CLOSE, on_close, true),
        ]
        .align_y(Alignment::Center)
        .height(34),
    )
    .width(Length::Fill)
    .height(34)
    .style(|_| theme::panel_style(Color::TRANSPARENT, 0.0))
    .into()
}

pub fn cover_art<'a, M: 'a>(
    handle: Option<&image::Handle>,
    size: f32,
    radius: f32,
) -> Element<'a, M> {
    cover_art_opacity(handle, size, radius, 1.0)
}

pub fn cover_art_opacity<'a, M: 'a>(
    handle: Option<&image::Handle>,
    size: f32,
    radius: f32,
    opacity: f32,
) -> Element<'a, M> {
    let op = opacity.clamp(0.0, 1.0);
    if let Some(h) = handle {
        container(
            image(h.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Cover)
                .opacity(op),
        )
        .width(size)
        .height(size)
        .into()
    } else {
        let icon_sz = (size * 0.42).clamp(14.0, 36.0);
        container(icons::icon(
            &icons::MUSIC_NOTE,
            icon_sz,
            theme::with_alpha(theme::TEXT_TERTIARY, op * 0.45),
        ))
        .width(size)
        .height(size)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| theme::panel_style(theme::with_alpha(theme::BG_ELEVATED, op), radius))
        .into()
    }
}

pub fn section_header<'a, M: 'a>(ic: &'static icons::Icon, title: &'a str) -> Element<'a, M> {
    row![
        icons::icon(ic, 18.0, theme::TEXT_TERTIARY),
        text(title)
            .size(18)
            .font(theme::FONT_SEMIBOLD)
            .color(theme::TEXT_PRIMARY),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

pub fn track_row<'a>(
    track: &'a Track,
    cover: Option<&image::Handle>,
    is_playing: bool,
    is_liked: bool,
    accent: Color,
    row_hover: f32,
    like_hover: f32,
    on_play: Message,
    on_like: Message,
    row_target: AnimTarget,
    like_target: AnimTarget,
) -> Element<'a, Message> {
    let title_color = if is_playing {
        accent
    } else {
        anim::lerp_color(theme::TEXT_PRIMARY, Color::WHITE, row_hover)
    };
    let heart_ic = if is_liked {
        &icons::HEART_FILL
    } else {
        &icons::HEART_LINE
    };
    let heart_color = if is_liked {
        anim::lerp_color(accent, Color::WHITE, like_hover * 0.20)
    } else {
        anim::lerp_color(theme::TEXT_TERTIARY, theme::TEXT_PRIMARY, like_hover)
    };

    let main_btn = anim::hover_wrap(
        button(
            row![
                cover_art(cover, 44.0, theme::RADIUS_CONTROL),
                column![
                    text(&track.title)
                        .size(14)
                        .font(theme::FONT_MEDIUM)
                        .color(title_color),
                    text(track.artist_names())
                        .size(12)
                        .font(theme::FONT_REGULAR)
                        .color(theme::TEXT_SECONDARY),
                ]
                .spacing(2)
                .width(Length::Fill),
                text(format_duration(track.duration_ms))
                    .size(12)
                    .font(theme::FONT_REGULAR)
                    .color(theme::TEXT_TERTIARY),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .on_press(on_play)
        .padding(Padding::from([7, 10]))
        .width(Length::Fill)
        .style(theme::track_row_btn(is_playing, row_hover, accent))
        .into(),
        row_target,
    );

    let like_btn = anim::hover_wrap(
        button(
            container(icons::icon(heart_ic, 16.0, heart_color))
                .width(34)
                .height(34)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(on_like)
        .padding(0)
        .style(theme::ghost_icon_btn_anim(
            like_hover,
            false,
            accent,
            theme::RADIUS_CONTROL,
        ))
        .into(),
        like_target,
    );

    row![main_btn, like_btn]
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
}
