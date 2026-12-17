//! PNG pixeldiff comparator (R2, inspired by rokartur/rscode) and WCAG 2.1 contrast checker.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

/// Summary of comparing two PNG screenshots pixel-by-pixel.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PixelDiffResult {
    pub dimensions_match: bool,
    pub width_a: u32,
    pub height_a: u32,
    pub width_b: u32,
    pub height_b: u32,
    pub total_pixels: u64,
    pub diff_pixels: u64,
    pub diff_percent: f64,
}

fn decode_rgba(png_bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().context("decode PNG header")?;
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut buf).context("decode PNG frame")?;
    buf.truncate(info.buffer_size());

    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in buf.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in &buf {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in buf.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Indexed => anyhow::bail!("unexpected indexed PNG after EXPAND"),
    };

    Ok((info.width, info.height, rgba))
}

/// Compare two PNG images with a per-channel tolerance (`max_channel_delta`, typically 2–4).
pub fn diff_png_bytes(a: &[u8], b: &[u8], max_channel_delta: u8) -> Result<PixelDiffResult> {
    let (wa, ha, rgba_a) = decode_rgba(a)?;
    let (wb, hb, rgba_b) = decode_rgba(b)?;
    let total = u64::from(wa) * u64::from(ha);

    if wa != wb || ha != hb {
        return Ok(PixelDiffResult {
            dimensions_match: false,
            width_a: wa,
            height_a: ha,
            width_b: wb,
            height_b: hb,
            total_pixels: total,
            diff_pixels: total,
            diff_percent: 100.0,
        });
    }

    let mut diff_pixels = 0u64;
    for (pa, pb) in rgba_a.chunks_exact(4).zip(rgba_b.chunks_exact(4)) {
        let changed = (0..4).any(|i| pa[i].abs_diff(pb[i]) > max_channel_delta);
        if changed {
            diff_pixels += 1;
        }
    }

    let diff_percent = if total == 0 {
        0.0
    } else {
        (diff_pixels as f64 / total as f64) * 100.0
    };

    Ok(PixelDiffResult {
        dimensions_match: true,
        width_a: wa,
        height_a: ha,
        width_b: wb,
        height_b: hb,
        total_pixels: total,
        diff_pixels,
        diff_percent,
    })
}

/// Parse `#AARRGGBB` or `#RRGGBB` hex color into `(r, g, b)`.
pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let clean = hex.trim().trim_start_matches('#');
    match clean.len() {
        6 => {
            let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
            let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
            let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
            Some((r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&clean[2..4], 16).ok()?;
            let g = u8::from_str_radix(&clean[4..6], 16).ok()?;
            let b = u8::from_str_radix(&clean[6..8], 16).ok()?;
            Some((r, g, b))
        }
        _ => None,
    }
}

fn channel_luminance(c: u8) -> f64 {
    let s = f64::from(c) / 255.0;
    if s <= 0.03928 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Compute WCAG 2.1 contrast ratio (1.0 .. 21.0) between two `#AARRGGBB` / `#RRGGBB` colors.
pub fn contrast_ratio(fg_hex: &str, bg_hex: &str) -> Option<f64> {
    let (r1, g1, b1) = parse_hex_rgb(fg_hex)?;
    let (r2, g2, b2) = parse_hex_rgb(bg_hex)?;
    let l1 = 0.2126 * channel_luminance(r1) + 0.7152 * channel_luminance(g1) + 0.0722 * channel_luminance(b1);
    let l2 = 0.2126 * channel_luminance(r2) + 0.7152 * channel_luminance(g2) + 0.0722 * channel_luminance(b2);
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    Some((lighter + 0.05) / (darker + 0.05))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_solid_png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let mut data = Vec::with_capacity((width * height * 4) as usize);
            for _ in 0..(width * height) {
                data.extend_from_slice(&rgba);
            }
            writer.write_image_data(&data).unwrap();
        }
        out
    }

    #[test]
    fn identical_pngs_have_zero_diff() {
        let a = make_solid_png(4, 4, [255, 107, 0, 255]);
        let b = make_solid_png(4, 4, [255, 107, 0, 255]);
        let res = diff_png_bytes(&a, &b, 2).unwrap();
        assert!(res.dimensions_match);
        assert_eq!(res.diff_pixels, 0);
        assert_eq!(res.diff_percent, 0.0);
    }

    #[test]
    fn different_pngs_report_100_percent_diff() {
        let a = make_solid_png(2, 2, [255, 255, 255, 255]);
        let b = make_solid_png(2, 2, [17, 24, 39, 255]);
        let res = diff_png_bytes(&a, &b, 2).unwrap();
        assert_eq!(res.diff_pixels, 4);
        assert_eq!(res.diff_percent, 100.0);
    }

    #[test]
    fn wcag_contrast_catches_white_on_white_and_passes_charcoal_on_white() {
        let bad = contrast_ratio("#FFE2E8F0", "#FFFFFFFF").unwrap();
        assert!(bad < 2.0, "light gray on white must fail WCAG AA: {bad}");
        let good = contrast_ratio("#FF111827", "#FFFFFFFF").unwrap();
        assert!(good >= 15.0, "charcoal on white must pass WCAG AAA: {good}");
    }
}
