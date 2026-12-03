use gpui::{Hsla, RenderImage, Rgba};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use std::sync::Arc;

pub const FONT_FAMILY: &str = "SF Pro Display";

pub const BASE_BG_HEX: u32 = 0x0D0F14;
pub const BASE_BG_RGB: [f32; 3] = [13.0 / 255.0, 15.0 / 255.0, 20.0 / 255.0];

pub const DEFAULT_ACCENT: [f32; 3] = [0.76, 0.78, 0.84];
pub const DEFAULT_BACKDROP: [f32; 3] = [0.10, 0.12, 0.17];

pub fn rgb_f32(rgb: [f32; 3], a: f32) -> Hsla {
    Rgba {
        r: rgb[0].clamp(0.0, 1.0),
        g: rgb[1].clamp(0.0, 1.0),
        b: rgb[2].clamp(0.0, 1.0),
        a: a.clamp(0.0, 1.0),
    }
    .into()
}

pub fn hex_alpha(hex: u32, a: f32) -> Hsla {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    rgb_f32([r, g, b], a)
}

pub fn base_bg() -> Hsla {
    hex_alpha(BASE_BG_HEX, 1.0)
}

pub fn text_primary() -> Hsla {
    hex_alpha(0xF5F6FA, 0.96)
}

pub fn text_secondary() -> Hsla {
    hex_alpha(0xC8CDD9, 0.68)
}

pub fn text_muted() -> Hsla {
    hex_alpha(0x9AA2B4, 0.50)
}

pub fn surface_glass(alpha: f32) -> Hsla {
    hex_alpha(0x161922, alpha)
}

pub fn surface_elevated(alpha: f32) -> Hsla {
    hex_alpha(0x232734, alpha)
}

pub fn blend_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Converts raw RGBA bytes into GPUI's BGRA `RenderImage`.
pub fn rgba_to_render_image(mut rgba: Vec<u8>, width: u32, height: u32) -> Option<Arc<RenderImage>> {
    if rgba.len() != (width as usize) * (height as usize) * 4 {
        return None;
    }
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let buf = RgbaImage::from_raw(width, height, rgba)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(buf)])))
}

pub fn format_duration(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}
