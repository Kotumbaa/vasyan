use gpui::RenderImage;
use image::{Frame, RgbaImage};
use smallvec::smallvec;

const CANVAS: u32 = 260;
const SIDE: f32 = 200.0;

/// Rotate a cached square cover clockwise. Keep BGRA channel order throughout.
pub(super) fn tilt(source: &RenderImage, degrees: f32) -> Option<RenderImage> {
    let bytes = source.as_bytes(0)?;
    let size = source.size(0);
    let n = usize::from(size.width);
    if n == 0 || size.width != size.height || !(-18.0..=18.0).contains(&degrees) {
        return None;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let scale = n as f32 / SIDE;
    let half = SIDE * 0.5;
    let center = (CANVAS as f32 - 1.0) * 0.5;
    let mut image = RgbaImage::new(CANVAS, CANVAS);
    for (x, y, out) in image.enumerate_pixels_mut() {
        let dx = x as f32 - center;
        let dy = y as f32 - center;
        let u = cos * dx + sin * dy;
        let v = cos * dy - sin * dx;
        let coverage = (half + 0.5 - u.abs().max(v.abs())).clamp(0.0, 1.0);
        let mut color = [0.0; 3];
        let mut alpha = 0.0;
        if coverage > 0.0 {
            // Weight by alpha before interpolating so transparent corners don't bleed.
            let sx = ((u + half) * scale - 0.5).clamp(0.0, (n - 1) as f32);
            let sy = ((v + half) * scale - 0.5).clamp(0.0, (n - 1) as f32);
            let x0 = sx as usize;
            let y0 = sy as usize;
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;
            for (row, wy) in [(y0, 1.0 - fy), ((y0 + 1).min(n - 1), fy)] {
                for (col, wx) in [(x0, 1.0 - fx), ((x0 + 1).min(n - 1), fx)] {
                    let i = (row * n + col) * 4;
                    let weight = bytes[i + 3] as f32 * wx * wy * coverage;
                    alpha += weight;
                    for c in 0..3 {
                        color[c] += bytes[i + c] as f32 * weight;
                    }
                }
            }
        }

        // A soft shadow three pixels below the rounded cover separates the sleeves.
        // Match the source's corner radius (36 px on a 320 px cover).
        if alpha < 255.0 {
            let radius = SIDE * (36.0 / 320.0);
            let qx = ((u - 3.0 * sin).abs() - (half - radius)).max(0.0);
            let qy = ((v - 3.0 * cos).abs() - (half - radius)).max(0.0);
            let distance = (qx * qx + qy * qy).sqrt() - radius;
            let fade = (0.65 - distance / 10.0).clamp(0.0, 1.0);
            alpha += (255.0 - alpha) * 0.28 * fade * fade;
        }
        if alpha >= 0.5 {
            for c in 0..3 {
                out[c] = (color[c] / alpha).round() as u8;
            }
            out[3] = alpha.round() as u8;
        }
    }
    Some(RenderImage::new(smallvec![Frame::new(image)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeve_keeps_padding_color_and_clockwise_orientation() {
        let source = RgbaImage::from_fn(200, 200, |_, y| {
            image::Rgba(if y < 100 {
                [11, 33, 99, 255]
            } else {
                [99, 33, 11, 255]
            })
        });
        let source = RenderImage::new(smallvec![Frame::new(source)]);
        let result = tilt(&source, 18.0).unwrap();
        let bytes = result.as_bytes(0).unwrap();
        assert_eq!(bytes.len(), 260 * 260 * 4);
        assert_eq!(bytes[3], 0);
        let left = (130 * 260 + 80) * 4;
        let right = (130 * 260 + 180) * 4;
        assert_eq!(&bytes[left..left + 4], &[99, 33, 11, 255]);
        assert_eq!(&bytes[right..right + 4], &[11, 33, 99, 255]);
        assert!(bytes.chunks_exact(4).any(|p| (1..255).contains(&p[3])));
    }
}
