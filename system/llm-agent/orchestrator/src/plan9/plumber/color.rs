//! Design color parser (HEX, RGB, HSL, OKLCH) and WCAG 2.1 contrast analysis.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorAnalysis {
    pub hex: String,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub hsl: String,
    pub luminance: f32,
    pub best_contrast_hex: String,
    pub contrast_on_dark: f32,
    pub contrast_on_light: f32,
}

/// Parses `#RGB`, `#RRGGBB`, `#RRGGBBAA`, `rgb(r,g,b)`, `hsl(h,s%,l%)`, or `oklch(L C H)`.
pub fn parse_color(input: &str) -> Option<ColorAnalysis> {
    let s = input.trim();
    let (r, g, b) = if let Some(hex) = s.strip_prefix('#') {
        if !hex.is_ascii() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                (r, g, b)
            }
            6 | 8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                (r, g, b)
            }
            _ => return None,
        }
    } else if let Some(inner) = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("RGB("))
        .and_then(|r| r.strip_suffix(')'))
    {
        let nums: Vec<u8> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<u8>().ok())
            .collect();
        if nums.len() != 3 {
            return None;
        }
        (nums[0], nums[1], nums[2])
    } else if let Some(inner) = s
        .strip_prefix("hsl(")
        .or_else(|| s.strip_prefix("HSL("))
        .and_then(|r| r.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() != 3 {
            return None;
        }
        let h = parts[0]
            .trim()
            .trim_end_matches("deg")
            .parse::<f32>()
            .ok()?;
        let sat = parts[1].trim().trim_end_matches('%').parse::<f32>().ok()? / 100.0;
        let lit = parts[2].trim().trim_end_matches('%').parse::<f32>().ok()? / 100.0;
        hsl_to_rgb(h, sat.clamp(0.0, 1.0), lit.clamp(0.0, 1.0))
    } else {
        let inner = s
            .strip_prefix("oklch(")
            .or_else(|| s.strip_prefix("OKLCH("))
            .and_then(|r| r.strip_suffix(')'))?;
        let parts: Vec<&str> = inner.split_whitespace().collect();
        if parts.len() < 3 {
            return None;
        }
        let l_raw = parts[0].trim();
        let l = if let Some(pct) = l_raw.strip_suffix('%') {
            pct.parse::<f32>().ok()? / 100.0
        } else {
            l_raw.parse::<f32>().ok()?
        };
        let c = parts[1].trim().parse::<f32>().ok()?;
        let h_deg = parts[2]
            .trim()
            .trim_end_matches("deg")
            .parse::<f32>()
            .ok()?;
        oklch_to_rgb(l.clamp(0.0, 1.0), c.max(0.0), h_deg)
    };

    let (h, s_pct, l_pct) = rgb_to_hsl(r, g, b);
    let lum = relative_luminance(r, g, b);
    let contrast_on_dark = (lum + 0.05) / 0.05;
    let contrast_on_light = 1.05 / (lum + 0.05);
    let best_contrast_hex = if contrast_on_dark >= contrast_on_light {
        "#FFFFFF".to_string()
    } else {
        "#000000".to_string()
    };

    Some(ColorAnalysis {
        hex: format!("#{:02X}{:02X}{:02X}", r, g, b),
        r,
        g,
        b,
        hsl: format!("hsl({}, {}%, {}%)", h.round() as i32, s_pct, l_pct),
        luminance: (lum * 1000.0).round() / 1000.0,
        best_contrast_hex,
        contrast_on_dark: (contrast_on_dark * 100.0).round() / 100.0,
        contrast_on_light: (contrast_on_light * 100.0).round() / 100.0,
    })
}

fn srgb_channel_to_linear(c: u8) -> f32 {
    let v = c as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(v: f32) -> u8 {
    let clamped = v.clamp(0.0, 1.0);
    let s = if clamped <= 0.0031308 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn relative_luminance(r: u8, g: u8, b: u8) -> f32 {
    0.2126 * srgb_channel_to_linear(r)
        + 0.7152 * srgb_channel_to_linear(g)
        + 0.0722 * srgb_channel_to_linear(b)
}

fn hsl_to_rgb(h_deg: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = ((h_deg % 360.0) + 360.0) % 360.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

fn oklch_to_rgb(l: f32, c: f32, h_deg: f32) -> (u8, u8, u8) {
    let h_rad = h_deg.to_radians();
    let a = c * h_rad.cos();
    let b = c * h_rad.sin();
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let l3 = l_ * l_ * l_;
    let m3 = m_ * m_ * m_;
    let s3 = s_ * s_ * s_;
    let r_lin = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3;
    let g_lin = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3;
    let b_lin = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    (
        linear_to_srgb_u8(r_lin),
        linear_to_srgb_u8(g_lin),
        linear_to_srgb_u8(b_lin),
    )
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, u8, u8) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-6 {
        return (0.0, 0, (l * 100.0).round() as u8);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - rf).abs() < 1e-6 {
        (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < 1e-6 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h *= 60.0;
    (h, (s * 100.0).round() as u8, (l * 100.0).round() as u8)
}
