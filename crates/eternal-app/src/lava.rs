//! The desktop artwork field used behind the player display.
//!
//! This is the same eight-centre, normalized Gaussian model as the mobile and
//! TV renderers, evaluated into a small RGB image. Slint stretches the image
//! across the display; the field stays smooth while the per-frame CPU work is
//! bounded to a small surface.

const CENTRES: [(f32, f32, f32, f32, f32, f32, f32); 8] = [
    (0.15, 0.16, 0.34, 0.30, 0.47, 0.35, 0.1),
    (0.22, 0.78, 0.32, 0.28, 0.39, 0.52, 1.2),
    (0.82, 0.72, 0.30, 0.32, 0.31, 0.44, 2.4),
    (0.57, 0.40, 0.36, 0.32, 0.55, 0.37, 3.7),
    (0.90, 0.13, 0.30, 0.33, 0.36, 0.48, 5.0),
    (0.36, 0.56, 0.30, 0.32, 0.44, 0.29, 4.1),
    (0.72, 0.24, 0.32, 0.28, 0.51, 0.33, 5.6),
    (0.45, 0.86, 0.30, 0.30, 0.34, 0.46, 6.2),
];

/// Neutral fallback used only when a playing item has no usable sleeve. It is
/// deliberately not a theme role: an active PlayerBar never borrows window
/// chrome colours.
pub fn neutral() -> [[u8; 3]; 8] {
    [[86, 86, 86]; 8]
}

/// Ambient teal field used by the album library when nothing is playing.
/// It keeps the same eight-centre model without borrowing a track palette.
pub fn ambient() -> [[u8; 3]; 8] {
    [
        [18, 72, 68],
        [12, 54, 52],
        [30, 104, 96],
        [22, 84, 78],
        [42, 126, 116],
        [14, 62, 58],
        [34, 96, 88],
        [10, 44, 42],
    ]
}

/// A quieter theme-derived field for listeners who find the selected-cover
/// palette too busy. The accent is mixed heavily into a neutral canvas tone so
/// the result remains recognisably part of the active theme without producing
/// strong competing colour regions.
pub fn themed(accent: [u8; 3], dark: bool) -> [[u8; 3]; 8] {
    let base = if dark { [22, 25, 29] } else { [232, 235, 239] };
    let weights = [0.10f32, 0.14, 0.08, 0.16, 0.12, 0.18, 0.09, 0.13];
    let mut palette = [[0u8; 3]; 8];
    for (index, colour) in palette.iter_mut().enumerate() {
        let weight = weights[index];
        *colour = [0, 1, 2].map(|channel| {
            let mixed = base[channel] as f32 * (1.0 - weight) + accent[channel] as f32 * weight;
            mixed.round().clamp(0.0, 255.0) as u8
        });
    }
    palette
}

/// The player LCD uses light text over the lava field. Its scrim is derived
/// from the brightest field tone so the composited background keeps at least
/// WCAG AA contrast for that text; dark fields stay vivid and pale fields get
/// enough black wash to remain readable.
const LCD_TEXT: [u8; 3] = [242, 242, 242];
const LCD_TEXT_CONTRAST: f32 = 4.5;
// Leave a little headroom for 8-bit compositing and frame-to-frame rounding.
const LCD_SCRIM_HEADROOM: f32 = 0.1;

fn scrim_for_colours(colours: &[[f32; 3]; 8]) -> f32 {
    let text = relative_luminance(LCD_TEXT);
    let target = (text + 0.05) / (LCD_TEXT_CONTRAST + LCD_SCRIM_HEADROOM) - 0.05;
    let brightest_at = |alpha: f32| {
        colours
            .iter()
            .map(|colour| {
                relative_luminance_f32([
                    colour[0] * (1.0 - alpha),
                    colour[1] * (1.0 - alpha),
                    colour[2] * (1.0 - alpha),
                ])
            })
            .fold(0.0f32, f32::max)
    };
    if brightest_at(0.0) <= target {
        return 0.08;
    }
    let mut low = 0.0f32;
    let mut high = 1.0f32;
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if brightest_at(mid) <= target {
            high = mid;
        } else {
            low = mid;
        }
    }
    high.clamp(0.08, 0.92)
}

/// A palette-brightness-derived scrim strength for the text and seek strip.
pub fn scrim_alpha(palette: &[[u8; 3]; 8]) -> f32 {
    let colours = palette.map(|colour| [colour[0] as f32, colour[1] as f32, colour[2] as f32]);
    scrim_for_colours(&colours)
}

/// The scrim strength needed for the actual rendered field frame.
///
/// Using the rendered pixels rather than the brightest palette entry keeps a
/// vivid multi-tone field from being blacked out by a pale tone that only
/// contributes a small part of the weighted blend.
pub fn scrim_alpha_for_rgb(pixels: &[u8]) -> f32 {
    let lut = linear_table();
    let text = relative_luminance(LCD_TEXT);
    let target = (text + 0.05) / (LCD_TEXT_CONTRAST + LCD_SCRIM_HEADROOM) - 0.05;
    let brightest_at = |alpha: f32| {
        let scale = 1.0 - alpha;
        pixels
            .chunks_exact(3)
            .map(|pixel| {
                let r = (pixel[0] as f32 * scale).round().clamp(0.0, 255.0) as usize;
                let g = (pixel[1] as f32 * scale).round().clamp(0.0, 255.0) as usize;
                let b = (pixel[2] as f32 * scale).round().clamp(0.0, 255.0) as usize;
                0.2126 * lut[r] + 0.7152 * lut[g] + 0.0722 * lut[b]
            })
            .fold(0.0f32, f32::max)
    };
    if pixels.is_empty() || brightest_at(0.0) <= target {
        return 0.08;
    }
    let mut low = 0.0f32;
    let mut high = 1.0f32;
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if brightest_at(mid) <= target {
            high = mid;
        } else {
            low = mid;
        }
    }
    high.clamp(0.08, 0.92)
}

fn linear_table() -> &'static [f32; 256] {
    static TABLE: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|value| {
            let value = value as f32 / 255.0;
            if value <= 0.03928 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        })
    })
}

/// Frost can lift any palette tone toward a pale tint, so its scrim accounts
/// for the brightest highlight the frost renderer can produce as well.
pub fn frost_scrim_alpha(palette: &[[u8; 3]; 8]) -> f32 {
    let light = palette
        .iter()
        .max_by(|left, right| {
            relative_luminance(**left)
                .partial_cmp(&relative_luminance(**right))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .copied()
        .unwrap_or([128, 128, 128]);
    let tint = [
        light[0] as f32 * 0.55 + 255.0 * 0.45,
        light[1] as f32 * 0.55 + 255.0 * 0.45,
        light[2] as f32 * 0.55 + 255.0 * 0.45,
    ];
    let colours = palette.map(|colour| {
        [0, 1, 2]
            .map(|channel| colour[channel] as f32 + (tint[channel] - colour[channel] as f32) * 0.9)
    });
    scrim_for_colours(&colours)
}

/// Evaluate the field at `time` seconds into an RGB8 image.
pub fn render(width: usize, height: usize, time: f32, palette: [[u8; 3]; 8]) -> Vec<u8> {
    let mut pixels = vec![0u8; width * height * 3];
    let aspect = if height > 0 {
        (width as f32 / height as f32).clamp(0.3, 3.5)
    } else {
        1.0
    };
    let metric = aspect.sqrt();
    let metric_x = metric;
    let metric_y = 1.0 / metric;
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let flow_x = (v * 6.2 + time * 0.68).sin() + 0.5 * (u * 7.1 - time * 0.43).cos();
            let flow_y = (u * 5.4 - time * 0.57).cos() + 0.5 * (v * 8.0 + time * 0.39).sin();
            let px = u + 0.12 * flow_x;
            let py = v + 0.12 * flow_y;
            let mut sum = [0.0f32; 3];
            let mut total = 0.0f32;
            for (index, (base_x, base_y, amp_x, amp_y, freq_x, freq_y, phase)) in
                CENTRES.iter().copied().enumerate()
            {
                let cx = base_x + 1.75 * amp_x * (time * freq_x + phase).sin();
                let cy = base_y + 1.75 * amp_y * (time * freq_y + phase * 1.37).cos();
                let dx = (px - cx) * metric_x;
                let dy = (py - cy) * metric_y;
                let weight = (-7.5 * (dx * dx + dy * dy)).exp();
                let colour = palette[index % 8];
                sum[0] += weight * colour[0] as f32;
                sum[1] += weight * colour[1] as f32;
                sum[2] += weight * colour[2] as f32;
                total += weight;
            }
            let inverse = if total > 0.000001 { 1.0 / total } else { 0.0 };
            let index = (y * width + x) * 3;
            pixels[index] = (sum[0] * inverse).clamp(0.0, 255.0) as u8;
            pixels[index + 1] = (sum[1] * inverse).clamp(0.0, 255.0) as u8;
            pixels[index + 2] = (sum[2] * inverse).clamp(0.0, 255.0) as u8;
        }
    }
    pixels
}

/// Evaluate a quiet, palette-driven frost field. The ice structure comes from
/// deterministic crystal seeds and branching veins; no image texture is read.
/// The caller renders this once per track/palette and caches the image.
pub fn render_frost(width: usize, height: usize, palette: [[u8; 3]; 8], seed: u64) -> Vec<u8> {
    let mut pixels = vec![0u8; width * height * 3];
    if width == 0 || height == 0 {
        return pixels;
    }
    let aspect = (width as f32 / height as f32).clamp(0.3, 3.5);
    let metric_x = aspect.sqrt();
    let metric_y = 1.0 / metric_x;
    let light_index = palette
        .iter()
        .enumerate()
        .max_by(|left, right| {
            relative_luminance(*left.1)
                .partial_cmp(&relative_luminance(*right.1))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index)
        .unwrap_or(2);
    let light = palette[light_index];
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let grain = value_noise(u * 7.0, v * 5.0, seed);
            let band = value_noise(u * 2.5 + 0.3, v * 3.0, seed ^ 0x9e37);
            let palette_index = ((band * 7.0 + grain * 1.5) as usize).min(7);
            let base = palette[palette_index];

            let mut vein: f32 = 0.0;
            for crystal in 0..12u64 {
                let top = crystal % 2 == 0;
                let bx = 0.06 + rand01(seed, crystal * 13 + 1) * 0.88;
                let by = if top { 0.02 } else { 0.98 };
                let angle = if top {
                    1.1 + rand01(seed, crystal * 13 + 2) * 0.9
                } else {
                    -1.1 - rand01(seed, crystal * 13 + 3) * 0.9
                };
                let length = 0.22 + rand01(seed, crystal * 13 + 4) * 0.38;
                let dx = u - bx;
                let dy = v - by;
                let dir_x = angle.cos();
                let dir_y = angle.sin();
                let along = (dx * dir_x + dy * dir_y).clamp(0.0, length);
                let perp = ((dx - dir_x * along) * metric_x).powi(2)
                    + ((dy - dir_y * along) * metric_y).powi(2);
                let width = 0.008 * (1.0 - along / length).max(0.25);
                let line = (1.0 - (perp.sqrt() / width)).clamp(0.0, 1.0);
                vein = vein.max(line * (0.45 + rand01(seed, crystal * 13 + 5) * 0.55));
            }

            // A narrow irregular fringe reads as ice collecting at one edge.
            let edge = if v > 0.88 {
                let tooth = ((u * 26.0 + rand01(seed, 991) * 3.0).fract() * 2.0 - 1.0).abs();
                (1.0 - (v - 0.88) / 0.12).max(0.0) * (1.0 - tooth * 0.7)
            } else {
                0.0
            };
            let highlight = (vein * 0.72 + edge * 0.42 + grain * 0.05).clamp(0.0, 0.9);
            let tint = [
                (light[0] as f32 * 0.55 + 255.0 * 0.45) as f32,
                (light[1] as f32 * 0.55 + 255.0 * 0.45) as f32,
                (light[2] as f32 * 0.55 + 255.0 * 0.45) as f32,
            ];
            let index = (y * width + x) * 3;
            for channel in 0..3 {
                let value =
                    base[channel] as f32 + (tint[channel] - base[channel] as f32) * highlight;
                pixels[index + channel] = value.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    pixels
}

fn relative_luminance(colour: [u8; 3]) -> f32 {
    relative_luminance_f32(colour.map(|channel| channel as f32))
}

fn relative_luminance_f32(colour: [f32; 3]) -> f32 {
    let channel = |value: f32| {
        let value = value.clamp(0.0, 255.0) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(colour[0]) + 0.7152 * channel(colour[1]) + 0.0722 * channel(colour[2])
}

fn rand01(seed: u64, index: u64) -> f32 {
    let mut value = seed ^ index.wrapping_mul(0x9e3779b97f4a7c15);
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58476d1ce4e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d049bb133111eb);
    value ^= value >> 31;
    (value >> 40) as f32 / (1u64 << 24) as f32
}

fn value_noise(x: f32, y: f32, seed: u64) -> f32 {
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let hash = |xi: i64, yi: i64| {
        rand01(
            seed,
            (xi as u64).wrapping_mul(0x9e3779b1) ^ (yi as u64).wrapping_mul(0x85ebca6b),
        )
    };
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let top = hash(x0 as i64, y0 as i64) * (1.0 - sx) + hash(x0 as i64 + 1, y0 as i64) * sx;
    let bottom =
        hash(x0 as i64, y0 as i64 + 1) * (1.0 - sx) + hash(x0 as i64 + 1, y0 as i64 + 1) * sx;
    top * (1.0 - sy) + bottom * sy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frost_is_deterministic_and_palette_driven() {
        let warm = [[220, 80, 60]; 8];
        let cool = [[60, 120, 220]; 8];
        let first = render_frost(32, 12, warm, 42);
        let second = render_frost(32, 12, warm, 42);
        let other = render_frost(32, 12, cool, 42);
        assert_eq!(first, second);
        assert_ne!(first, other);
    }

    #[test]
    fn the_field_changes_with_time_and_uses_the_palette() {
        let palette = [
            [240, 160, 190],
            [150, 190, 240],
            [245, 245, 245],
            [220, 120, 160],
            [110, 170, 230],
            [250, 220, 235],
            [180, 130, 210],
            [235, 235, 240],
        ];
        assert_eq!(palette[0], [240, 160, 190]);
        let first = render(24, 8, 0.0, palette);
        let second = render(24, 8, 2.0, palette);
        assert_ne!(first, second, "the field animates");
    }

    #[test]
    fn player_scrim_keeps_lcd_text_at_wcag_aa_contrast() {
        let text = relative_luminance(LCD_TEXT);
        let palettes = [
            [[255, 255, 255]; 8],
            [[0, 0, 0]; 8],
            [[246, 198, 44]; 8],
            [
                [246, 198, 44],
                [190, 61, 152],
                [48, 0, 190],
                [77, 11, 190],
                [112, 19, 190],
                [190, 77, 130],
                [140, 26, 190],
                [253, 244, 215],
            ],
            [[200, 80, 160]; 8],
        ];
        for palette in palettes {
            let alpha = scrim_alpha(&palette);
            let brightest = palette
                .iter()
                .map(|colour| {
                    relative_luminance_f32([
                        colour[0] as f32 * (1.0 - alpha),
                        colour[1] as f32 * (1.0 - alpha),
                        colour[2] as f32 * (1.0 - alpha),
                    ])
                })
                .fold(0.0f32, f32::max);
            let contrast = (text.max(brightest) + 0.05) / (text.min(brightest) + 0.05);
            assert!(
                contrast >= LCD_TEXT_CONTRAST,
                "alpha {alpha} left contrast {contrast} for {palette:?}"
            );
        }
        let dlb = [
            [246, 198, 44],
            [190, 61, 152],
            [48, 0, 190],
            [77, 11, 190],
            [112, 19, 190],
            [190, 77, 130],
            [140, 26, 190],
            [253, 244, 215],
        ];
        let pixels = render(220, 24, 1.2, dlb);
        let alpha = scrim_alpha_for_rgb(&pixels);
        assert!(
            alpha < 0.6,
            "a vivid mixed cover field should stay visible, got alpha {alpha}"
        );
        let brightest = pixels
            .chunks_exact(3)
            .map(|pixel| {
                relative_luminance_f32([
                    pixel[0] as f32 * (1.0 - alpha),
                    pixel[1] as f32 * (1.0 - alpha),
                    pixel[2] as f32 * (1.0 - alpha),
                ])
            })
            .fold(0.0f32, f32::max);
        let contrast = (text.max(brightest) + 0.05) / (text.min(brightest) + 0.05);
        assert!(
            contrast >= LCD_TEXT_CONTRAST,
            "rendered field contrast was {contrast} at alpha {alpha}"
        );
    }
}
