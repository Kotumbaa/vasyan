use crate::ui::theme;
use iced::widget::image as iced_image;
use iced::Color;
use vasyan_core::cover::{self, COVER_SIZE, SAMPLE_SIZE};

#[derive(Debug, Clone)]
pub struct CoverAmbient {
    pub accent_color: Color,
    pub backdrop_color: Color,
    pub blurred_handle: Option<iced_image::Handle>,
}

#[derive(Debug, Clone)]
pub struct ProcessedCover {
    pub rounded_handle: iced_image::Handle,
    pub ambient: CoverAmbient,
}

pub fn default_ambient() -> CoverAmbient {
    CoverAmbient {
        accent_color: theme::TEXT_PRIMARY,
        backdrop_color: theme::AMBIENT_BLUE,
        blurred_handle: None,
    }
}

pub fn process_cover_bytes(bytes: &[u8]) -> Option<ProcessedCover> {
    let data = cover::process_cover_bytes(bytes)?;
    let rounded_handle = iced_image::Handle::from_rgba(COVER_SIZE, COVER_SIZE, data.rounded_rgba);
    let blurred_handle = Some(iced_image::Handle::from_rgba(
        SAMPLE_SIZE,
        SAMPLE_SIZE,
        data.blurred_rgba,
    ));
    let [ar, ag, ab] = data.accent_rgb;
    let [br, bg, bb] = data.backdrop_rgb;

    Some(ProcessedCover {
        rounded_handle,
        ambient: CoverAmbient {
            accent_color: Color::from_rgb(ar, ag, ab),
            backdrop_color: Color::from_rgb(br, bg, bb),
            blurred_handle,
        },
    })
}
