use gpui::{Hsla, RenderImage, Rgba};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use std::sync::Arc;

pub const FONT_FAMILY: &str = "Geist";
pub const FONT_META: &str = "IBM Plex Sans";

// Unified typography scale (logical px — scales cleanly across Windows 100%–200% DPI).
pub const TEXT_HERO: f32 = 26.0;
pub const TEXT_TITLE: f32 = 22.0;
pub const TEXT_SECTION: f32 = 18.0;
pub const TEXT_SUBTITLE: f32 = 15.0;
pub const TEXT_BODY: f32 = 14.0;
pub const TEXT_SECONDARY: f32 = 12.5;
pub const TEXT_CAPTION: f32 = 11.5;

pub const LEADING_TIGHT: f32 = 1.22;
pub const LEADING_NORMAL: f32 = 1.40;

pub const BASE_BG_HEX: u32 = 0x0D0F14;
pub const BASE_BG_RGB: [f32; 3] = [13.0 / 255.0, 15.0 / 255.0, 20.0 / 255.0];

pub const DEFAULT_ACCENT: [f32; 3] = [0.78, 0.78, 0.78];
pub const DEFAULT_BACKDROP: [f32; 3] = [0.11, 0.11, 0.11];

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

/// Leave the macOS window material visible under the ambient gradient.
pub const WINDOW_ALPHA: f32 = if cfg!(target_os = "macos") { 0.78 } else { 1.0 };

pub fn base_bg() -> Hsla {
    hex_alpha(BASE_BG_HEX, 1.0)
}

pub fn text_primary() -> Hsla {
    hex_alpha(0xF6F7FB, 0.96)
}

pub fn text_secondary() -> Hsla {
    // Improved contrast on #0D0F14 glass surfaces (~7.4:1 effective luminance contrast).
    hex_alpha(0xDCE1EC, 0.78)
}

pub fn text_muted() -> Hsla {
    // Readable metadata contrast across 100%–200% Windows DPI (~4.9:1 on #0D0F14).
    hex_alpha(0xB4BCCE, 0.64)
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

/// Tints a grayscale RGBA image toward `accent_rgb` while preserving highlights and alpha.
pub fn tint_grayscale_render_image(
    base_rgba: &[u8],
    width: u32,
    height: u32,
    accent_rgb: [f32; 3],
) -> Option<Arc<RenderImage>> {
    let max_c = accent_rgb[0].max(accent_rgb[1]).max(accent_rgb[2]).max(0.01);
    let norm = [
        (accent_rgb[0] / max_c).clamp(0.0, 1.0),
        (accent_rgb[1] / max_c).clamp(0.0, 1.0),
        (accent_rgb[2] / max_c).clamp(0.0, 1.0),
    ];
    let tint = blend_rgb([1.0, 1.0, 1.0], norm, 0.55);

    let mut out = base_rgba.to_vec();
    for px in out.chunks_exact_mut(4) {
        if px[3] == 0 {
            continue;
        }
        px[0] = ((px[0] as f32) * tint[0]).round().clamp(0.0, 255.0) as u8;
        px[1] = ((px[1] as f32) * tint[1]).round().clamp(0.0, 255.0) as u8;
        px[2] = ((px[2] as f32) * tint[2]).round().clamp(0.0, 255.0) as u8;
    }
    rgba_to_render_image(out, width, height)
}

pub use vasyan_core::models::format_duration;
