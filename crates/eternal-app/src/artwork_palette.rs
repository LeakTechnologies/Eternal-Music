//! Desktop artwork palette extraction for the global transport accent.
//!
//! Mobile/TV use their platform palette providers. Desktop follows the same
//! contract without transplanting those libraries: select a saturated artwork
//! colour, lift it toward white for use behind a control, then choose the ink
//! with the higher contrast. The UI keeps the theme accent when this returns
//! no useful colour.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArtworkAccent {
    pub accent: (u8, u8, u8),
    pub ink: (u8, u8, u8),
    /// Eight artwork tones for the active PlayerBar field. This deliberately
    /// carries the sleeve's range (including its pale and saturated colours)
    /// instead of collapsing it to the transport accent plus one neutral.
    pub palette: [[u8; 3]; 8],
}

pub fn from_cover(path: &Path) -> Option<ArtworkAccent> {
    let image = image::open(path).ok()?.thumbnail(64, 64).to_rgb8();
    let mut bins = std::collections::HashMap::<(u8, u8, u8), (u64, u64, u64, u64)>::new();
    let mut all_bins = std::collections::HashMap::<(u8, u8, u8), (u64, u64, u64, u64)>::new();
    let mut all = (0u64, 0u64, 0u64, 0u64);
    for pixel in image.pixels() {
        let (r, g, b) = (pixel[0] as u64, pixel[1] as u64, pixel[2] as u64);
        all.0 += r;
        all.1 += g;
        all.2 += b;
        all.3 += 1;
        let key = (
            (pixel[0] / 16) * 16,
            (pixel[1] / 16) * 16,
            (pixel[2] / 16) * 16,
        );
        let entry = all_bins.entry(key).or_insert((0, 0, 0, 0));
        entry.0 += r;
        entry.1 += g;
        entry.2 += b;
        entry.3 += 1;

        let max = r.max(g).max(b) as f32 / 255.0;
        let min = r.min(g).min(b) as f32 / 255.0;
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        let luminance = relative_luminance(pixel[0], pixel[1], pixel[2]);
        if saturation < 0.12 || !(0.04..=0.96).contains(&luminance) {
            continue;
        }
        let entry = bins.entry(key).or_insert((0, 0, 0, 0));
        entry.0 += r;
        entry.1 += g;
        entry.2 += b;
        entry.3 += 1;
    }

    let mut best = None;
    for (_, (r, g, b, count)) in bins {
        if count == 0 {
            continue;
        }
        let (r, g, b) = ((r / count) as u8, (g / count) as u8, (b / count) as u8);
        let max = r.max(g).max(b) as f32 / 255.0;
        let min = r.min(g).min(b) as f32 / 255.0;
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        let luminance = relative_luminance(r, g, b);
        let score =
            saturation * (1.0 - (luminance - 0.55).abs() * 1.6) + (count as f32).sqrt() * 0.002;
        if best.is_none_or(|(best_score, _, _, _)| score > best_score) {
            best = Some((score, r, g, b));
        }
    }

    let (r, g, b) = best.map(|(_, r, g, b)| (r, g, b)).or_else(|| {
        (all.3 > 0).then(|| {
            (
                (all.0 / all.3) as u8,
                (all.1 / all.3) as u8,
                (all.2 / all.3) as u8,
            )
        })
    })?;
    let accent = blend_toward_white((r, g, b), 0.55);
    let ink = if contrast_ratio(accent, (0, 0, 0)) >= contrast_ratio(accent, (255, 255, 255)) {
        (0, 0, 0)
    } else {
        (255, 255, 255)
    };

    let mut candidates: Vec<([u8; 3], u64)> = all_bins
        .values()
        .filter_map(|&(r, g, b, count)| {
            (count > 0).then(|| {
                (
                    [(r / count) as u8, (g / count) as u8, (b / count) as u8],
                    count,
                )
            })
        })
        .collect();
    candidates.sort_by(|left, right| {
        let score = |(colour, count): &([u8; 3], u64)| {
            ((*count as f32).sqrt()) * (0.45 + saturation(*colour) * 1.4)
        };
        score(right).total_cmp(&score(left))
    });

    let mut palette = Vec::<[u8; 3]>::with_capacity(8);
    push_colour(&mut palette, [r, g, b]);
    for (colour, _) in candidates.iter().take(24) {
        // Reserve the final slot for a pale tone; the field should keep colour
        // rather than becoming an average of eight near-whites.
        if palette.len() == 7 {
            break;
        }
        // Keep the sleeve's hue through its dominant dark coloured regions,
        // not just its brightest accent. Near-black noise and neutral shadows
        // stay out; `field_colour` lifts the retained hues without washing
        // them to grey.
        if saturation(*colour) < 0.12 || colour[0].max(colour[1]).max(colour[2]) < 24 {
            continue;
        }
        push_colour(&mut palette, *colour);
    }
    // Ensure a pale tone even when the cover's white is too desaturated to be
    // selected by the dominant-colour pass.
    if !palette
        .iter()
        .any(|colour| relative_luminance(colour[0], colour[1], colour[2]) > 0.72)
    {
        let light = blend_toward_white((r, g, b), 0.78);
        push_colour(&mut palette, [light.0, light.1, light.2]);
    }
    if palette.len() < 8 {
        let seed = palette.clone();
        while palette.len() < 8 {
            palette.push(seed[palette.len() % seed.len()]);
        }
    }
    let mut result = [[0u8; 3]; 8];
    result.copy_from_slice(&palette);
    Some(ArtworkAccent {
        accent,
        ink,
        palette: result,
    })
}

fn push_colour(palette: &mut Vec<[u8; 3]>, colour: [u8; 3]) {
    let colour = field_colour(colour);
    if palette
        .iter()
        .all(|existing| colour_distance(*existing, colour) >= 34)
    {
        palette.push(colour);
    }
}

fn saturation(colour: [u8; 3]) -> f32 {
    let max = colour[0].max(colour[1]).max(colour[2]) as f32 / 255.0;
    let min = colour[0].min(colour[1]).min(colour[2]) as f32 / 255.0;
    if max > 0.0 {
        (max - min) / max
    } else {
        0.0
    }
}

fn field_colour(colour: [u8; 3]) -> [u8; 3] {
    let luminance = relative_luminance(colour[0], colour[1], colour[2]);
    let peak = colour[0].max(colour[1]).max(colour[2]);
    if luminance < 0.18 && peak > 0 {
        // Lift dark cover tones by scaling their channels together. Blending
        // toward white desaturates purple/blue/red covers into grey-lilac and
        // is why a vivid cover could collapse to a pale yellow wash.
        let scale = 190.0 / peak as f32;
        return colour.map(|channel| (channel as f32 * scale).round().clamp(0.0, 255.0) as u8);
    }
    let softened = blend_toward_white((colour[0], colour[1], colour[2]), 0.12);
    [softened.0, softened.1, softened.2]
}

fn colour_distance(left: [u8; 3], right: [u8; 3]) -> i32 {
    (left[0] as i32 - right[0] as i32).abs()
        + (left[1] as i32 - right[1] as i32).abs()
        + (left[2] as i32 - right[2] as i32).abs()
}

fn blend_toward_white((r, g, b): (u8, u8, u8), amount: f32) -> (u8, u8, u8) {
    let mix = |value: u8| {
        (value as f32 + (255.0 - value as f32) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (mix(r), mix(g), mix(b))
}

fn relative_luminance(r: u8, g: u8, b: u8) -> f32 {
    let channel = |value: u8| {
        let value = value as f32 / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

fn contrast_ratio(left: (u8, u8, u8), right: (u8, u8, u8)) -> f32 {
    let l1 = relative_luminance(left.0, left.1, left.2);
    let l2 = relative_luminance(right.0, right.1, right.2);
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn a_missing_cover_returns_no_accent() {
        assert!(from_cover(Path::new("this file does not exist.png")).is_none());
    }

    #[test]
    fn a_colourful_cover_keeps_multiple_artwork_tones_for_the_field() {
        let path =
            std::env::temp_dir().join(format!("eternal-palette-field-{}.png", std::process::id()));
        let mut image = RgbaImage::new(16, 16);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = match (x / 8, y / 8) {
                (0, 0) => Rgba([238, 128, 184, 255]),
                (1, 0) => Rgba([96, 166, 232, 255]),
                (0, 1) => Rgba([248, 244, 246, 255]),
                _ => Rgba([42, 36, 52, 255]),
            };
        }
        image.save(&path).unwrap();
        let accent = from_cover(&path).expect("a colourful cover has a palette");
        assert!(
            accent
                .palette
                .iter()
                .filter(|colour| **colour != accent.palette[0])
                .count()
                >= 2,
            "the field keeps several artwork tones"
        );
        assert!(
            accent
                .palette
                .iter()
                .any(|colour| { relative_luminance(colour[0], colour[1], colour[2]) > 0.55 }),
            "the field keeps a pale artwork tone"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_dark_coloured_cover_keeps_its_hue_in_the_field() {
        let path =
            std::env::temp_dir().join(format!("eternal-palette-dark-{}.png", std::process::id()));
        let mut image = RgbaImage::new(16, 16);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = if y < 2 && x > 4 && x < 12 {
                Rgba([246, 198, 44, 255])
            } else {
                match (x / 8, y / 8) {
                    (0, 0) => Rgba([42, 8, 96, 255]),
                    (1, 0) => Rgba([24, 4, 52, 255]),
                    (0, 1) => Rgba([120, 12, 72, 255]),
                    _ => Rgba([18, 2, 34, 255]),
                }
            };
        }
        image.save(&path).unwrap();
        let accent = from_cover(&path).expect("a dark purple cover has a palette");
        assert!(
            accent.palette.iter().any(|colour| {
                colour[2] > colour[0] && colour[2] > colour[1] && saturation(*colour) > 0.35
            }),
            "the field preserves the cover's dominant purple/blue hue: {:?}",
            accent.palette
        );
        assert!(
            accent
                .palette
                .iter()
                .filter(|colour| saturation(**colour) > 0.3)
                .count()
                >= 3,
            "the field keeps several saturated cover tones: {:?}",
            accent.palette
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_colourful_cover_produces_a_readable_pill_pair() {
        let path =
            std::env::temp_dir().join(format!("eternal-palette-test-{}.png", std::process::id()));
        let mut image = RgbaImage::new(8, 8);
        for pixel in image.pixels_mut() {
            *pixel = Rgba([20, 180, 90, 255]);
        }
        image.save(&path).unwrap();
        let accent = from_cover(&path).expect("a colourful cover has an accent");
        assert!(accent.accent.1 > accent.accent.0);
        assert!(accent.accent.1 > accent.accent.2);
        assert!(contrast_ratio(accent.accent, accent.ink) >= 4.5);
        let _ = std::fs::remove_file(path);
    }
}
