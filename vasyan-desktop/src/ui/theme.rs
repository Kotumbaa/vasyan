use crate::ui::anim::{lerp_color, lerp_f32};
use iced::border;
use iced::font::{Family, Weight};
use iced::gradient;
use iced::widget::{button, container, scrollable, slider, text_input};
use iced::{Background, Border, Color, Font, Gradient, Radians, Theme};

pub const SF_PRO_REGULAR_BYTES: &[u8] = include_bytes!("../../assets/fonts/sf_pro_regular.ttf");
pub const SF_PRO_MEDIUM_BYTES: &[u8] = include_bytes!("../../assets/fonts/sf_pro_medium.ttf");
pub const SF_PRO_SEMIBOLD_BYTES: &[u8] = include_bytes!("../../assets/fonts/sf_pro_semibold.ttf");
pub const SF_PRO_BOLD_BYTES: &[u8] = include_bytes!("../../assets/fonts/sf_pro_bold.ttf");

const SF_PRO_FAMILY: Family = Family::Name("SF Pro");

pub const FONT_REGULAR: Font = Font {
    family: SF_PRO_FAMILY,
    weight: Weight::Normal,
    ..Font::DEFAULT
};

pub const FONT_MEDIUM: Font = Font {
    family: SF_PRO_FAMILY,
    weight: Weight::Medium,
    ..Font::DEFAULT
};

pub const FONT_SEMIBOLD: Font = Font {
    family: SF_PRO_FAMILY,
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

pub const FONT_BOLD: Font = Font {
    family: SF_PRO_FAMILY,
    weight: Weight::Bold,
    ..Font::DEFAULT
};

// Android VasyanColors tokens (Atmospheric Monochrome Glass)
pub const BG_CANVAS: Color = Color::from_rgb(13.0 / 255.0, 15.0 / 255.0, 20.0 / 255.0);
pub const BG_ELEVATED: Color = Color::from_rgb(20.0 / 255.0, 23.0 / 255.0, 31.0 / 255.0);
#[allow(dead_code)]
pub const BG_PANEL: Color = Color::from_rgb(24.0 / 255.0, 28.0 / 255.0, 38.0 / 255.0);
pub const AMBIENT_BLUE: Color = Color::from_rgb(29.0 / 255.0, 39.0 / 255.0, 59.0 / 255.0);
pub const AMBIENT_VIOLET: Color = Color::from_rgb(35.0 / 255.0, 29.0 / 255.0, 54.0 / 255.0);

pub const SURFACE_GLASS: Color = Color::from_rgba(16.0 / 255.0, 18.0 / 255.0, 24.0 / 255.0, 0.92);
#[allow(dead_code)]
pub const SIDEBAR_GLASS: Color = Color::from_rgba(13.0 / 255.0, 15.0 / 255.0, 20.0 / 255.0, 0.68);
pub const PLAYER_GLASS: Color = Color::from_rgba(16.0 / 255.0, 18.0 / 255.0, 24.0 / 255.0, 0.88);
#[allow(dead_code)]
pub const TITLEBAR_GLASS: Color = Color::from_rgba(13.0 / 255.0, 15.0 / 255.0, 20.0 / 255.0, 0.25);

pub const FILL_SUBTLE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.05);
pub const FILL: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.07);
pub const FILL_HOVER: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.11);
pub const FILL_STRONG: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.15);

pub const TEXT_PRIMARY: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.95);
pub const TEXT_SECONDARY: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.60);
pub const TEXT_TERTIARY: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.45);

pub const BTN_PRIMARY_BG: Color = Color::WHITE;
pub const BTN_PRIMARY_TEXT: Color = BG_CANVAS;

pub const LIKED_VIOLET_START: Color = Color::from_rgb(90.0 / 255.0, 66.0 / 255.0, 212.0 / 255.0);
pub const LIKED_VIOLET_END: Color = Color::from_rgb(36.0 / 255.0, 24.0 / 255.0, 72.0 / 255.0);
pub const DANGER: Color = Color::from_rgb(0.937, 0.267, 0.267);

// Android VasyanShapes radius scale (px)
#[allow(dead_code)]
pub const RADIUS_TILE: f32 = 6.0;
pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_ITEM: f32 = 12.0;
pub const RADIUS_BIG_ART: f32 = 16.0;
pub const RADIUS_PANEL: f32 = 20.0;
pub const RADIUS_PILL: f32 = 999.0;

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color {
        a: a.clamp(0.0, 1.0),
        ..c
    }
}

pub fn contrast_text_on(bg: Color) -> Color {
    let lum = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if lum > 0.45 {
        BTN_PRIMARY_TEXT
    } else {
        TEXT_PRIMARY
    }
}

pub fn panel_style(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: border::rounded(radius),
        ..Default::default()
    }
}

pub fn gradient_panel_style(start: Color, end: Color, angle_rad: f32, radius: f32) -> container::Style {
    let grad = gradient::Linear::new(Radians(angle_rad))
        .add_stop(0.0, start)
        .add_stop(1.0, end);
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(grad))),
        border: border::rounded(radius),
        ..Default::default()
    }
}

pub fn sidebar_nav_btn(
    active: bool,
    hover_t: f32,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let pressed = matches!(status, button::Status::Pressed);
        let bg = if active {
            let a = if pressed { 0.28 } else { lerp_f32(0.18, 0.25, hover_t) };
            with_alpha(accent, a)
        } else {
            let a = if pressed { 0.12 } else { lerp_f32(0.0, 0.08, hover_t) };
            with_alpha(Color::WHITE, a)
        };
        let fg = if active {
            accent
        } else {
            lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hover_t)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: border::rounded(RADIUS_ITEM),
            ..Default::default()
        }
    }
}

pub fn track_row_btn(
    is_playing: bool,
    hover_t: f32,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let pressed = matches!(status, button::Status::Pressed);
        let bg = if is_playing {
            let a = if pressed { 0.28 } else { lerp_f32(0.15, 0.24, hover_t) };
            with_alpha(accent, a)
        } else if pressed {
            FILL_STRONG
        } else {
            let hover_target = lerp_color(FILL_HOVER, with_alpha(accent, 0.14), 0.25);
            lerp_color(Color::TRANSPARENT, hover_target, hover_t)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
            border: border::rounded(RADIUS_ITEM),
            ..Default::default()
        }
    }
}

pub fn card_btn_style(
    is_active: bool,
    hover_t: f32,
    accent: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let pressed = matches!(status, button::Status::Pressed);
        let bg = if is_active {
            let a = if pressed { 0.28 } else { lerp_f32(0.18, 0.26, hover_t) };
            with_alpha(accent, a)
        } else if pressed {
            FILL_STRONG
        } else {
            let hover_target = lerp_color(FILL_HOVER, with_alpha(accent, 0.18), 0.30);
            lerp_color(FILL, hover_target, hover_t)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
            border: border::rounded(radius),
            ..Default::default()
        }
    }
}

pub fn pill_btn_style(
    selected: bool,
    hover_t: f32,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let pressed = matches!(status, button::Status::Pressed);
        let bg = if selected {
            if pressed {
                with_alpha(accent, 0.82)
            } else {
                lerp_color(accent, Color::WHITE, hover_t * 0.18)
            }
        } else if pressed {
            FILL_STRONG
        } else {
            let hover_target = lerp_color(FILL_HOVER, with_alpha(accent, 0.22), 0.35);
            lerp_color(FILL, hover_target, hover_t)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if selected {
                contrast_text_on(accent)
            } else {
                lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hover_t)
            },
            border: border::rounded(RADIUS_PILL),
            ..Default::default()
        }
    }
}

pub fn primary_pill_btn(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.88),
        button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.78),
        _ => BTN_PRIMARY_BG,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: BTN_PRIMARY_TEXT,
        border: border::rounded(RADIUS_PILL),
        ..Default::default()
    }
}

pub fn primary_pill_btn_anim(
    hover_t: f32,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let pressed = matches!(status, button::Status::Pressed);
        let hover_tint = lerp_color(accent, Color::WHITE, 0.68);
        let bg = if pressed {
            Color::from_rgba(1.0, 1.0, 1.0, 0.78)
        } else {
            lerp_color(BTN_PRIMARY_BG, hover_tint, hover_t)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: BTN_PRIMARY_TEXT,
            border: border::rounded(RADIUS_PILL),
            ..Default::default()
        }
    }
}

pub fn ghost_icon_btn_anim(
    hover_t: f32,
    active: bool,
    accent: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let pressed = matches!(status, button::Status::Pressed);
        let base_a = if active { 0.10 } else { 0.0 };
        let target_a = if pressed {
            0.22
        } else if active {
            0.20
        } else {
            0.12
        };
        let col = if active { accent } else { Color::WHITE };
        let bg = with_alpha(col, lerp_f32(base_a, target_a, hover_t));
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
            border: border::rounded(radius),
            ..Default::default()
        }
    }
}

pub fn window_ctrl_btn(is_close: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => {
                if is_close {
                    Color::from_rgba(0.90, 0.22, 0.25, 0.85)
                } else {
                    FILL_HOVER
                }
            }
            button::Status::Pressed => {
                if is_close {
                    Color::from_rgba(0.80, 0.18, 0.22, 0.95)
                } else {
                    FILL_STRONG
                }
            }
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
            border: Border::default(),
            ..Default::default()
        }
    }
}

pub fn accent_slider_style(accent: Color) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, status| {
        let hovered = matches!(status, slider::Status::Hovered | slider::Status::Dragged);
        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    Background::Color(accent),
                    Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16)),
                ),
                width: if hovered { 5.0 } else { 4.0 },
                border: border::rounded(RADIUS_PILL),
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle {
                    radius: if hovered { 6.5 } else { 5.0 },
                },
                background: Background::Color(BTN_PRIMARY_BG),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
        }
    }
}

pub fn glass_input_style(accent: Color) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let bg = match status {
            text_input::Status::Focused => FILL_STRONG,
            text_input::Status::Hovered => FILL_HOVER,
            _ => FILL,
        };
        text_input::Style {
            background: Background::Color(bg),
            border: border::rounded(RADIUS_ITEM),
            icon: TEXT_SECONDARY,
            placeholder: TEXT_TERTIARY,
            value: TEXT_PRIMARY,
            selection: with_alpha(accent, 0.35),
        }
    }
}

pub fn glass_scrollable_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered {
            is_vertical_scrollbar_hovered: true,
            ..
        }
        | scrollable::Status::Dragged {
            is_vertical_scrollbar_dragged: true,
            ..
        }
        | scrollable::Status::Hovered {
            is_horizontal_scrollbar_hovered: true,
            ..
        }
        | scrollable::Status::Dragged {
            is_horizontal_scrollbar_dragged: true,
            ..
        } => Color::from_rgba(1.0, 1.0, 1.0, 0.32),
        _ => Color::from_rgba(1.0, 1.0, 1.0, 0.14),
    };
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            color: scroller_color,
            border: border::rounded(RADIUS_PILL),
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
    }
}
