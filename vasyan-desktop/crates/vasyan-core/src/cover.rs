use image::imageops::FilterType;
use image::{GenericImageView, RgbaImage};

pub const SAMPLE_SIZE: u32 = 48;
pub const COVER_SIZE: u32 = 320;
const BLUR_RADIUS: i32 = 8;

#[derive(Debug, Clone)]
pub struct ProcessedCoverData {
    pub rounded_rgba: Vec<u8>,
    pub blurred_rgba: Vec<u8>,
    pub accent_rgb: [f32; 3],
    pub backdrop_rgb: [f32; 3],
}

pub fn build_rounded_rgba(bytes: &[u8], size: u32, radius_ratio: f32) -> Option<Vec<u8>> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let mut rgba = decoded
        .resize_exact(size, size, FilterType::Triangle)
        .to_rgba8();
    apply_rounded_corners(&mut rgba, size as f32 * radius_ratio);
    Some(rgba.into_raw())
}

pub fn process_cover_bytes(bytes: &[u8]) -> Option<ProcessedCoverData> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let (w, h) = decoded.dimensions();
    if w == 0 || h == 0 {
        return None;
    }

    let side = w.min(h);
    let x0 = (w - side) / 2;
    let y0 = (h - side) / 2;
    let cropped = decoded.crop_imm(x0, y0, side, side);

    let mut cover_rgba = cropped
        .resize_exact(COVER_SIZE, COVER_SIZE, FilterType::CatmullRom)
        .to_rgba8();
    apply_rounded_corners(&mut cover_rgba, 36.0);

    let small_rgba = cropped
        .resize_exact(SAMPLE_SIZE, SAMPLE_SIZE, FilterType::Triangle)
        .to_rgba8();
    let (accent_rgb, backdrop_rgb) = extract_ambient_colors(&small_rgba);
    let blurred_rgba = fast_box_blur(&small_rgba, BLUR_RADIUS);

    Some(ProcessedCoverData {
        rounded_rgba: cover_rgba.into_raw(),
        blurred_rgba: blurred_rgba.into_raw(),
        accent_rgb,
        backdrop_rgb,
    })
}

pub fn apply_rounded_corners(img: &mut RgbaImage, radius: f32) {
    let w = img.width() as f32;
    let h = img.height() as f32;
    let half_w = w * 0.5;
    let half_h = h * 0.5;

    for y in 0..img.height() {
        for x in 0..img.width() {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let qx = (px - half_w).abs() - (half_w - radius);
            let qy = (py - half_h).abs() - (half_h - radius);
            let outside = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - radius;
            let cov = (0.5 - outside).clamp(0.0, 1.0);
            if cov < 1.0 {
                let p = img.get_pixel_mut(x, y);
                p[3] = ((p[3] as f32) * cov).round() as u8;
            }
        }
    }
}

/// Relative luminance (WCAG 2.1) for linear-ish sRGB `[0.0..=1.0]` channels.
pub fn relative_luminance(rgb: [f32; 3]) -> f32 {
    fn channel(c: f32) -> f32 {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

/// Binary-searches HSL lightness so that `hsl_to_rgb(h, s, l)` stays within `[min_lum, max_lum]`.
fn clamp_hsl_luminance(h: f32, s: f32, initial_l: f32, min_lum: f32, max_lum: f32) -> [f32; 3] {
    let rgb = hsl_to_rgb(h, s, initial_l);
    let lum = relative_luminance(rgb);
    if (min_lum..=max_lum).contains(&lum) {
        return rgb;
    }
    let target = lum.clamp(min_lum, max_lum);
    let (mut lo, mut hi) = if lum < target {
        (initial_l, 1.0_f32)
    } else {
        (0.0_f32, initial_l)
    };
    for _ in 0..16 {
        let mid = (lo + hi) * 0.5;
        let mid_lum = relative_luminance(hsl_to_rgb(h, s, mid));
        if mid_lum < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hsl_to_rgb(h, s, (lo + hi) * 0.5)
}

fn extract_ambient_colors(img: &RgbaImage) -> ([f32; 3], [f32; 3]) {
    let raw = img.as_raw();
    let pixel_count = (img.width() * img.height()) as usize;

    let mut total_weight = 0.0_f64;
    let mut chromatic_count = 0_usize;
    let mut weighted_r = 0.0_f64;
    let mut weighted_g = 0.0_f64;
    let mut weighted_b = 0.0_f64;
    let mut total_r = 0_u64;
    let mut total_g = 0_u64;
    let mut total_b = 0_u64;

    for chunk in raw.chunks_exact(4) {
        let r = chunk[0];
        let g = chunk[1];
        let b = chunk[2];
        total_r += r as u64;
        total_g += g as u64;
        total_b += b as u64;

        let (_, s, l) = rgb_to_hsl(r, g, b);
        if s > 0.15 && (0.12..0.88).contains(&l) {
            chromatic_count += 1;
            let lightness_weight = 1.0 - (l - 0.5).abs() * 2.0;
            let w = (s as f64).powi(2) * (lightness_weight.max(0.1) as f64);
            total_weight += w;
            weighted_r += (r as f64) * w;
            weighted_g += (g as f64) * w;
            weighted_b += (b as f64) * w;
        }
    }

    let (avg_r, avg_g, avg_b) = if pixel_count > 0 {
        (
            (total_r / pixel_count as u64) as u8,
            (total_g / pixel_count as u64) as u8,
            (total_b / pixel_count as u64) as u8,
        )
    } else {
        (168, 180, 210)
    };

    let chromatic_ratio = if pixel_count > 0 {
        chromatic_count as f32 / pixel_count as f32
    } else {
        0.0
    };

    // Monochrome / white / greyscale covers with <5% chromatic pixels stay clean neutral slate
    // instead of amplifying faint warm JPEG artifacts or tiny details into a yellow tint.
    if chromatic_ratio < 0.05 || total_weight <= 0.0 {
        let (_, _, avg_l) = rgb_to_hsl(avg_r, avg_g, avg_b);
        let backdrop_l = (0.16 + avg_l * 0.09).clamp(0.16, 0.25);
        return (
            clamp_hsl_luminance(220.0 / 360.0, 0.06, 0.84, 0.38, 0.78),
            clamp_hsl_luminance(220.0 / 360.0, 0.05, backdrop_l, 0.015, 0.060),
        );
    }

    let base_r = (weighted_r / total_weight).round() as u8;
    let base_g = (weighted_g / total_weight).round() as u8;
    let base_b = (weighted_b / total_weight).round() as u8;

    let coverage = ((chromatic_ratio - 0.05) / 0.15).clamp(0.0, 1.0);
    let (h, s, _) = rgb_to_hsl(base_r, base_g, base_b);
    let accent_s = (0.06 + (s.clamp(0.35, 0.85) - 0.06) * coverage).clamp(0.06, 0.85);
    let backdrop_s = (0.05 + (s.clamp(0.25, 0.55) - 0.05) * coverage).clamp(0.05, 0.55);
    let accent = clamp_hsl_luminance(h, accent_s, 0.70, 0.38, 0.78);
    let backdrop = clamp_hsl_luminance(h, backdrop_s, 0.22, 0.015, 0.060);
    (accent, backdrop)
}

fn fast_box_blur(src: &RgbaImage, radius: i32) -> RgbaImage {
    let w = src.width() as i32;
    let h = src.height() as i32;
    let len = (w * h * 4) as usize;
    let mut dst = src.as_raw().clone();
    let mut tmp = vec![0_u8; len];
    let window = radius * 2 + 1;

    for _ in 0..3 {
        for y in 0..h {
            let mut r_sum = 0_i32;
            let mut g_sum = 0_i32;
            let mut b_sum = 0_i32;
            for dx in -radius..=radius {
                let x = dx.clamp(0, w - 1);
                let idx = ((y * w + x) * 4) as usize;
                r_sum += dst[idx] as i32;
                g_sum += dst[idx + 1] as i32;
                b_sum += dst[idx + 2] as i32;
            }
            for x in 0..w {
                let out_idx = ((y * w + x) * 4) as usize;
                tmp[out_idx] = (r_sum / window) as u8;
                tmp[out_idx + 1] = (g_sum / window) as u8;
                tmp[out_idx + 2] = (b_sum / window) as u8;
                tmp[out_idx + 3] = 255;

                let x_out = (x - radius).clamp(0, w - 1);
                let x_in = (x + radius + 1).clamp(0, w - 1);
                let o_i = ((y * w + x_out) * 4) as usize;
                let i_i = ((y * w + x_in) * 4) as usize;
                r_sum += dst[i_i] as i32 - dst[o_i] as i32;
                g_sum += dst[i_i + 1] as i32 - dst[o_i + 1] as i32;
                b_sum += dst[i_i + 2] as i32 - dst[o_i + 2] as i32;
            }
        }
        for x in 0..w {
            let mut r_sum = 0_i32;
            let mut g_sum = 0_i32;
            let mut b_sum = 0_i32;
            for dy in -radius..=radius {
                let y = dy.clamp(0, h - 1);
                let idx = ((y * w + x) * 4) as usize;
                r_sum += tmp[idx] as i32;
                g_sum += tmp[idx + 1] as i32;
                b_sum += tmp[idx + 2] as i32;
            }
            for y in 0..h {
                let out_idx = ((y * w + x) * 4) as usize;
                dst[out_idx] = (r_sum / window) as u8;
                dst[out_idx + 1] = (g_sum / window) as u8;
                dst[out_idx + 2] = (b_sum / window) as u8;
                dst[out_idx + 3] = 255;

                let y_out = (y - radius).clamp(0, h - 1);
                let y_in = (y + radius + 1).clamp(0, h - 1);
                let o_i = ((y_out * w + x) * 4) as usize;
                let i_i = ((y_in * w + x) * 4) as usize;
                r_sum += tmp[i_i] as i32 - tmp[o_i] as i32;
                g_sum += tmp[i_i + 1] as i32 - tmp[o_i + 1] as i32;
                b_sum += tmp[i_i + 2] as i32 - tmp[o_i + 2] as i32;
            }
        }
    }

    RgbaImage::from_raw(src.width(), src.height(), dst).expect("valid dimensions")
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf.max(bf));
    let min = rf.min(gf.min(bf));
    let l = (max + min) * 0.5;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - rf).abs() < f32::EPSILON {
        (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < f32::EPSILON {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h /= 6.0;
    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s <= f32::EPSILON {
        return [l, l, l];
    }
    fn hue2rgb(p: f32, q: f32, t_raw: f32) -> f32 {
        let mut t = t_raw;
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    [
        hue2rgb(p, q, h + 1.0 / 3.0).clamp(0.0, 1.0),
        hue2rgb(p, q, h).clamp(0.0, 1.0),
        hue2rgb(p, q, h - 1.0 / 3.0).clamp(0.0, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_cover(r: u8, g: u8, b: u8) -> RgbaImage {
        RgbaImage::from_pixel(16, 16, image::Rgba([r, g, b, 255]))
    }

    #[test]
    fn ambient_luminance_stays_readable_on_extreme_covers() {
        for (name, rgb) in [
            ("white", (255, 255, 255)),
            ("black", (0, 0, 0)),
            ("bright_yellow", (255, 238, 40)),
            ("cyan", (0, 240, 255)),
            ("deep_blue", (16, 32, 160)),
        ] {
            let (accent, backdrop) = extract_ambient_colors(&solid_cover(rgb.0, rgb.1, rgb.2));
            let acc_lum = relative_luminance(accent);
            let bg_lum = relative_luminance(backdrop);
            assert!(
                (0.37..=0.79).contains(&acc_lum),
                "{name}: accent luminance {acc_lum:.3} out of readable range ({accent:?})"
            );
            assert!(
                (0.014..=0.062).contains(&bg_lum),
                "{name}: backdrop luminance {bg_lum:.3} out of readable range ({backdrop:?})"
            );
            assert!(
                backdrop[0] > 0.0 || backdrop[1] > 0.0 || backdrop[2] > 0.0,
                "{name}: backdrop must never be pure #000000"
            );
        }
    }
}
