//! Backdrop materials: baked structure, runtime palette field, runtime light.
//!
//! The first material is frost. The structure is baked into a seamless RG8
//! keyframe atlas; the base field and the light are evaluated at runtime. This
//! crate is the desktop reference implementation and the offline baker. It does
//! not depend on Slint, the sync host, or a GPU.

use anyhow::{Context, Result};
use image::{ColorType, ImageFormat};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};

/// The eight drifting centres shared with the desktop lava field.
pub const CENTRES: [(f32, f32, f32, f32, f32, f32, f32); 8] = [
    (0.15, 0.16, 0.34, 0.30, 0.47, 0.35, 0.1),
    (0.22, 0.78, 0.32, 0.28, 0.39, 0.52, 1.2),
    (0.82, 0.72, 0.30, 0.32, 0.31, 0.44, 2.4),
    (0.57, 0.40, 0.36, 0.32, 0.55, 0.37, 3.7),
    (0.90, 0.13, 0.30, 0.33, 0.36, 0.48, 5.0),
    (0.36, 0.56, 0.30, 0.32, 0.44, 0.29, 4.1),
    (0.72, 0.24, 0.32, 0.28, 0.51, 0.33, 5.6),
    (0.45, 0.86, 0.30, 0.30, 0.34, 0.46, 6.2),
];

pub type Palette = [[f32; 3]; 8];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MaterialManifest {
    pub id: String,
    pub version: u32,
    pub kind: String,
    pub quality: String,
    pub frame_count: u32,
    pub loop_seconds: f32,
    pub columns: u32,
    pub rows: u32,
    pub frame_width: u32,
    pub frame_height: u32,
    pub variant_count: u32,
    pub atlas_file: String,
    /// Content hash of the atlas. A version change or a new bake changes it.
    pub seam_hash: String,
}

pub struct Material {
    pub manifest: MaterialManifest,
    atlas: Vec<u8>,
    atlas_width: u32,
    atlas_height: u32,
}

impl Material {
    pub fn load(directory: &Path) -> Result<Self> {
        let manifest: MaterialManifest = serde_json::from_slice(
            &std::fs::read(directory.join("manifest.json")).context("reading manifest.json")?,
        )
        .context("parsing manifest.json")?;
        let atlas_path = directory.join(&manifest.atlas_file);
        let image = image::open(&atlas_path)
            .with_context(|| format!("reading {}", atlas_path.display()))?
            .to_luma_alpha8();
        let (atlas_width, atlas_height) = image.dimensions();
        expected_atlas_size(&manifest, atlas_width, atlas_height)?;
        Ok(Self {
            manifest,
            atlas: image.into_raw(),
            atlas_width,
            atlas_height,
        })
    }

    pub fn save(&self, directory: &Path) -> Result<()> {
        std::fs::create_dir_all(directory)?;
        let atlas_path = directory.join(&self.manifest.atlas_file);
        image::save_buffer_with_format(
            &atlas_path,
            &self.atlas,
            self.atlas_width,
            self.atlas_height,
            ColorType::La8,
            ImageFormat::Png,
        )
        .with_context(|| format!("writing {}", atlas_path.display()))?;
        std::fs::write(
            directory.join("manifest.json"),
            serde_json::to_vec_pretty(&self.manifest)?,
        )?;
        Ok(())
    }

    fn frame_offset(&self, frame: usize) -> usize {
        let frame_width = self.manifest.frame_width as usize;
        let frame_height = self.manifest.frame_height as usize;
        let columns = self.manifest.columns as usize;
        let column = frame % columns;
        let row = frame / columns;
        (row * frame_height * self.atlas_width as usize + column * frame_width) * 2
    }

    /// Bilinear sample of one keyframe at normalized coordinates.
    fn sample_frame(&self, frame: usize, u: f32, v: f32) -> (f32, f32) {
        let frame_width = self.manifest.frame_width as usize;
        let frame_height = self.manifest.frame_height as usize;
        let x =
            (u.clamp(0.0, 1.0) * (frame_width as f32 - 1.0)).clamp(0.0, frame_width as f32 - 1.0);
        let y =
            (v.clamp(0.0, 1.0) * (frame_height as f32 - 1.0)).clamp(0.0, frame_height as f32 - 1.0);
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(frame_width - 1);
        let y1 = (y0 + 1).min(frame_height - 1);
        let tx = x - x0 as f32;
        let ty = y - y0 as f32;
        let base = self.frame_offset(frame);
        let stride = self.atlas_width as usize * 2;
        let read = |px: usize, py: usize| -> (f32, f32) {
            let index = base + py * stride + px * 2;
            (
                self.atlas[index] as f32 / 255.0,
                self.atlas[index + 1] as f32 / 255.0,
            )
        };
        let (a, b) = read(x0, y0);
        let (c, d) = read(x1, y0);
        let (e, f) = read(x0, y1);
        let (g, h) = read(x1, y1);
        let top = (a + (c - a) * tx, b + (d - b) * tx);
        let bottom = (e + (g - e) * tx, f + (h - f) * tx);
        (
            top.0 + (bottom.0 - top.0) * ty,
            top.1 + (bottom.1 - top.1) * ty,
        )
    }

    /// Sample the structure at a loop phase, wrapping between keyframes.
    pub fn sample_structure(&self, u: f32, v: f32, phase: f32) -> (f32, f32) {
        let frames = self.manifest.frame_count.max(1) as usize;
        let phase = phase.rem_euclid(1.0);
        let scaled = phase * frames as f32;
        let first = (scaled.floor() as usize) % frames;
        let second = (first + 1) % frames;
        let t = scaled - scaled.floor();
        let (a, b) = self.sample_frame(first, u, v);
        let (c, d) = self.sample_frame(second, u, v);
        (a + (c - a) * t, b + (d - b) * t)
    }
}

fn expected_atlas_size(manifest: &MaterialManifest, width: u32, height: u32) -> Result<()> {
    let expected_width = manifest.columns * manifest.frame_width;
    let expected_height = manifest.rows * manifest.frame_height;
    anyhow::ensure!(
        width == expected_width && height == expected_height,
        "atlas is {width}x{height}, manifest expects {expected_width}x{expected_height}"
    );
    anyhow::ensure!(
        manifest.columns * manifest.rows >= manifest.frame_count,
        "atlas grid is too small for {} frames",
        manifest.frame_count
    );
    Ok(())
}

/// Bake a seamless frost structure atlas.
///
/// Every time-dependent term is a function of `2*pi*phase`, so the structure at
/// phase 1 equals phase 0. Frames are baked at `0 .. frames-1`; the runtime
/// wraps the last frame into the first.
pub fn bake_frost(
    seed: u64,
    frame_count: u32,
    frame_width: u32,
    frame_height: u32,
    loop_seconds: f32,
    columns: u32,
) -> Result<Material> {
    anyhow::ensure!(frame_count > 0, "frame_count must be positive");
    anyhow::ensure!(columns > 0, "columns must be positive");
    let rows = frame_count.div_ceil(columns);
    let atlas_width = columns * frame_width;
    let atlas_height = rows * frame_height;
    let mut atlas = vec![0u8; atlas_width as usize * atlas_height as usize * 2];

    // Supersample 2x2 and downsample. The fine crack lines survive the
    // upscale without the dotted look that a direct low-resolution bake gives.
    const SUPERSAMPLE: u32 = 2;
    for frame in 0..frame_count {
        let phase = frame as f32 / frame_count as f32;
        let offset = frame_offset_for(frame, columns, frame_width, frame_height, atlas_width);
        for y in 0..frame_height {
            for x in 0..frame_width {
                let mut crack = 0.0f32;
                let mut frost = 0.0f32;
                for sy in 0..SUPERSAMPLE {
                    for sx in 0..SUPERSAMPLE {
                        let u = (x as f32 + (sx as f32 + 0.5) / SUPERSAMPLE as f32)
                            / frame_width as f32;
                        let v = (y as f32 + (sy as f32 + 0.5) / SUPERSAMPLE as f32)
                            / frame_height as f32;
                        let sample = frost_pixel(u, v, phase, seed);
                        crack += sample.0;
                        frost += sample.1;
                    }
                }
                let count = (SUPERSAMPLE * SUPERSAMPLE) as f32;
                let index = offset + (y as usize * atlas_width as usize + x as usize) * 2;
                atlas[index] = ((crack / count) * 255.0).round() as u8;
                atlas[index + 1] = ((frost / count) * 255.0).round() as u8;
            }
        }
    }

    let manifest = MaterialManifest {
        id: "frost".to_owned(),
        version: 1,
        kind: "frost".to_owned(),
        quality: quality_for(frame_width, frame_height),
        frame_count,
        loop_seconds,
        columns,
        rows,
        frame_width,
        frame_height,
        variant_count: 1,
        atlas_file: "atlas.png".to_owned(),
        seam_hash: format!("{:016x}", fnv1a(&atlas)),
    };
    Ok(Material {
        manifest,
        atlas,
        atlas_width,
        atlas_height,
    })
}

fn frame_offset_for(
    frame: u32,
    columns: u32,
    frame_width: u32,
    frame_height: u32,
    atlas_width: u32,
) -> usize {
    let column = frame % columns;
    let row = frame / columns;
    (row * frame_height * atlas_width + column * frame_width) as usize * 2
}

fn frost_pixel(u: f32, v: f32, phase: f32, seed: u64) -> (f32, f32) {
    let aspect = 16.0f32 / 9.0;
    let metric_x = aspect.sqrt();
    let metric_y = 1.0 / metric_x;

    // Warp the cell lookup so the plates are organic rather than straight
    // polygons. The warp is baked, so it costs nothing at runtime.
    let warp_x = value_noise(u * 5.5 + 2.1, v * 5.5 - 1.3, seed ^ 0x77aa) - 0.5;
    let warp_y = value_noise(u * 5.5 - 3.7, v * 5.5 + 4.9, seed ^ 0x33cc) - 0.5;
    let wu = (u + warp_x * 0.045).clamp(0.0, 1.0);
    let wv = (v + warp_y * 0.045).clamp(0.0, 1.0);

    // Large plates: faint depth only. They must not dominate as glass.
    let (plate_first, plate_second, _, plate_cell) =
        nearest_two(wu, wv, 4.6, seed, metric_x, metric_y);
    let plate_gap = (plate_second - plate_first).max(0.0);
    let plate = 1.0 - smoothstep(0.0, 0.075, plate_gap);
    let plate_phase = hash01(seed ^ cell_key(plate_cell)) * TAU;
    let plate_visibility = 0.35 + 0.65 * (0.5 + 0.5 * (TAU * phase + plate_phase).sin());

    // Fine cells: the visible fracture network. Many small cells read as frost
    // rather than stained glass.
    let (fine_first, fine_second, fine_point, fine_cell) =
        nearest_two(wu, wv, 21.0, seed ^ 0x5a5a, metric_x, metric_y);
    let fine_gap = (fine_second - fine_first).max(0.0);
    let fine_line = 1.0 - smoothstep(0.0, 0.055, fine_gap);
    let fine_phase = hash01(seed ^ cell_key(fine_cell) ^ 0x91e1) * TAU;
    let fine_visibility = 0.5 + 0.5 * (TAU * phase + fine_phase).sin();

    // Dendritic ferns: a ridged fBm patch network, thresholded into fine
    // branches. This is the frost structure, not a cell boundary.
    let fern = fbm(wu * 11.0 + 1.3, wv * 11.0 - 2.7, seed ^ 0x6d2b, 4);
    let fern_ridge = 1.0 - (fern * 2.0 - 1.0).abs();
    let fern = fern_ridge.powi(7);
    let patch = smoothstep(
        0.30,
        0.70,
        value_noise(u * 3.7 - 1.1, v * 3.7 + 2.9, seed ^ 0x4c1d),
    );
    let dendrite = fern * (0.25 + 0.75 * patch);

    // Fine haze and grain across the whole plate.
    let haze = value_noise(u * 23.0 + 1.7, v * 23.0 + 4.1, seed ^ 0x51ed) * 0.55
        + value_noise(u * 57.0 - 2.3, v * 57.0 + 6.9, seed ^ 0x9e37) * 0.30
        + value_noise(u * 111.0 + 5.1, v * 111.0 - 3.7, seed ^ 0x2B7E) * 0.15;
    let grain = value_noise(u * 157.0 + 8.3, v * 157.0 - 5.1, seed ^ 0xA53C);

    // Erode the fine line with a noise gate so it is not a continuous polygon.
    let line_gate = smoothstep(
        0.24,
        0.70,
        value_noise(fine_point.0 * 37.0, fine_point.1 * 37.0, seed ^ 0x1234),
    );
    let fine_crack = fine_line * (0.20 + 0.55 * fine_visibility) * (0.35 + 0.65 * line_gate);
    let plate_crack = plate * 0.16 * plate_visibility;
    let crack = (fine_crack + plate_crack + dendrite * 0.22).clamp(0.0, 1.0);

    let frost = (haze * 0.55 + dendrite * 0.95 + fine_line * 0.12 + plate * 0.12 + grain * 0.10)
        .clamp(0.0, 1.0);
    (crack, frost)
}

fn fbm(x: f32, y: f32, seed: u64, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amplitude = 0.5;
    let mut frequency = 1.0;
    let mut norm = 0.0;
    for octave in 0..octaves {
        sum += amplitude
            * value_noise(
                x * frequency,
                y * frequency,
                seed ^ (octave as u64).wrapping_mul(0x9e37_79b9),
            );
        norm += amplitude;
        amplitude *= 0.5;
        frequency *= 2.0;
    }
    if norm > 0.0 {
        sum / norm
    } else {
        0.0
    }
}

fn nearest_two(
    u: f32,
    v: f32,
    scale: f32,
    seed: u64,
    metric_x: f32,
    metric_y: f32,
) -> (f32, f32, (f32, f32), (i32, i32)) {
    let px = u * scale;
    let py = v * scale;
    let base_x = px.floor() as i32;
    let base_y = py.floor() as i32;
    let local_x = px - base_x as f32;
    let local_y = py - base_y as f32;
    let mut first = f32::MAX;
    let mut second = f32::MAX;
    let mut nearest_point = (0.0, 0.0);
    let mut nearest_cell = (0, 0);
    for oy in -1..=1 {
        for ox in -1..=1 {
            let cell = (base_x + ox, base_y + oy);
            let (hx, hy) = hash2(cell, seed);
            let point_x = ox as f32 + hx - local_x;
            let point_y = oy as f32 + hy - local_y;
            let dx = point_x * metric_x;
            let dy = point_y * metric_y;
            let d = (dx * dx + dy * dy).sqrt();
            if d < first {
                second = first;
                first = d;
                nearest_point = ((base_x + ox) as f32 + hx, (base_y + oy) as f32 + hy);
                nearest_cell = cell;
            } else if d < second {
                second = d;
            }
        }
    }
    (first, second, nearest_point, nearest_cell)
}

fn cell_key(cell: (i32, i32)) -> u64 {
    (cell.0 as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (cell.1 as i64 as u64).wrapping_mul(0x85eb_ca6b)
}

fn hash2(cell: (i32, i32), seed: u64) -> (f32, f32) {
    let key = cell_key(cell) ^ seed;
    (hash01(key), hash01(key ^ 0x9e37_79b9_7f4a_7c15))
}

fn hash01(mut value: u64) -> f32 {
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^= value >> 31;
    (value >> 40) as f32 / (1u64 << 24) as f32
}

fn value_noise(x: f32, y: f32, seed: u64) -> f32 {
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let hash = |xi: i32, yi: i32| hash01(cell_key((xi, yi)) ^ seed);
    let sx = smoothstep(0.0, 1.0, fx);
    let sy = smoothstep(0.0, 1.0, fy);
    let top = hash(x0 as i32, y0 as i32) * (1.0 - sx) + hash(x0 as i32 + 1, y0 as i32) * sx;
    let bottom =
        hash(x0 as i32, y0 as i32 + 1) * (1.0 - sx) + hash(x0 as i32 + 1, y0 as i32 + 1) * sx;
    top * (1.0 - sy) + bottom * sy
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    if edge1 <= edge0 {
        return if value < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn quality_for(width: u32, _height: u32) -> String {
    if width <= 384 {
        "low".to_owned()
    } else if width <= 512 {
        "standard".to_owned()
    } else {
        "high".to_owned()
    }
}

/// Compose one frost frame at the desktop reference sizes.
///
/// The base field is continuous in time. The structure loops over
/// `manifest.loop_seconds`, wrapping seamlessly. The palette and temperature
/// are the only inputs that change on a track change.
pub fn compose_frost(
    material: &Material,
    palette: &Palette,
    seed: u64,
    time: f32,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let mut out = vec![0u8; width as usize * height as usize * 4];
    let aspect = if height > 0 {
        (width as f32 / height as f32).clamp(0.3, 3.5)
    } else {
        1.0
    };
    let metric = aspect.sqrt();
    let metric_x = metric;
    let metric_y = 1.0 / metric;
    let phase = (time / material.manifest.loop_seconds.max(0.001)).rem_euclid(1.0);
    let seed_phase = hash01(seed ^ 0xC0FF_EE00) * TAU;

    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let base = base_field(u, v, time, palette, metric_x, metric_y);
            let cool = temperature(base, -0.85);
            let grey = 0.2126 * cool[0] + 0.7152 * cool[1] + 0.0722 * cool[2];
            let base = mix3([grey, grey, grey], cool, 0.55);
            let (crack, frost) = material.sample_structure(u, v, phase);
            let wave = 0.55 + 0.45 * (TAU * (phase * 2.0 + u * 0.35) + seed_phase).sin();
            let ice = (crack * 0.55 + frost * 0.55).clamp(0.0, 1.0);
            let tint = [
                0.70 + palette[3][0] * 0.08,
                0.82 + palette[3][1] * 0.08,
                0.90 + palette[3][2] * 0.08,
            ];
            let edge = ((u - 0.5).abs().max((v - 0.5).abs()) * 2.0).powi(3);
            let mix = (0.18 + ice * (0.45 + 0.30 * wave) + edge * 0.16).clamp(0.0, 0.92);
            let mut color = [
                base[0] + (tint[0] - base[0]) * mix,
                base[1] + (tint[1] - base[1]) * mix,
                base[2] + (tint[2] - base[2]) * mix,
            ];
            let glint = glint_at(u, v, phase, seed);
            let haze = frost * 0.24;
            let ice_white = [0.90, 0.95, 1.0];
            color = mix3(color, ice_white, frost * 0.10);
            color[0] = (color[0] + glint + haze).clamp(0.0, 1.0);
            color[1] = (color[1] + glint + haze).clamp(0.0, 1.0);
            color[2] = (color[2] + glint + haze).clamp(0.0, 1.0);
            let index = ((y * width + x) * 4) as usize;
            out[index] = (color[0] * 255.0).round() as u8;
            out[index + 1] = (color[1] * 255.0).round() as u8;
            out[index + 2] = (color[2] * 255.0).round() as u8;
            out[index + 3] = 255;
        }
    }
    out
}

fn base_field(
    u: f32,
    v: f32,
    time: f32,
    palette: &Palette,
    metric_x: f32,
    metric_y: f32,
) -> [f32; 3] {
    base_field_with_sharpness(u, v, time, palette, metric_x, metric_y, 7.5)
}

fn base_field_with_sharpness(
    u: f32,
    v: f32,
    time: f32,
    palette: &Palette,
    metric_x: f32,
    metric_y: f32,
    sharpness: f32,
) -> [f32; 3] {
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
        let weight = (-sharpness * (dx * dx + dy * dy)).exp();
        let color = palette[index % 8];
        sum[0] += weight * color[0];
        sum[1] += weight * color[1];
        sum[2] += weight * color[2];
        total += weight;
    }
    let inverse = if total > 1e-6 { 1.0 / total } else { 0.0 };
    [
        (sum[0] * inverse).clamp(0.0, 1.0),
        (sum[1] * inverse).clamp(0.0, 1.0),
        (sum[2] * inverse).clamp(0.0, 1.0),
    ]
}

fn temperature(color: [f32; 3], amount: f32) -> [f32; 3] {
    let cold = [color[0] * 0.82, color[1] * 0.96, color[2] * 1.18];
    let warm = [color[0] * 1.18, color[1] * 1.02, color[2] * 0.82];
    let graded = if amount < 0.0 {
        mix3(color, cold, -amount)
    } else {
        mix3(color, warm, amount)
    };
    let grey = 0.2126 * graded[0] + 0.7152 * graded[1] + 0.0722 * graded[2];
    mix3([grey, grey, grey], graded, 1.0 - 0.18 * amount.abs())
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn glint_at(u: f32, v: f32, phase: f32, seed: u64) -> f32 {
    let gx = (u * 150.0).floor();
    let gy = (v * 96.0).floor();
    let cell = hash01(seed ^ cell_key((gx as i32, gy as i32)));
    let twinkle = 0.5 + 0.5 * (TAU * (phase * 3.0 + cell)).sin();
    let gate = smoothstep(0.986, 0.999, cell);
    gate * twinkle.powi(8) * 0.35
}

/// Compose one lava frame. `detail` enables the sharper falloff and the
/// high-frequency filament layer; the legacy path is the current look.
pub fn compose_lava(
    palette: &Palette,
    seed: u64,
    time: f32,
    width: u32,
    height: u32,
    detail: bool,
) -> Vec<u8> {
    let mut out = vec![0u8; width as usize * height as usize * 4];
    let aspect = if height > 0 {
        (width as f32 / height as f32).clamp(0.3, 3.5)
    } else {
        1.0
    };
    let metric = aspect.sqrt();
    let metric_x = metric;
    let metric_y = 1.0 / metric;
    let sharpness = if detail { 9.4 } else { 7.5 };

    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let mut color =
                base_field_with_sharpness(u, v, time, palette, metric_x, metric_y, sharpness);
            if detail {
                let flow_x = (v * 6.2 + time * 0.68).sin() + 0.5 * (u * 7.1 - time * 0.43).cos();
                let flow_y = (u * 5.4 - time * 0.57).cos() + 0.5 * (v * 8.0 + time * 0.39).sin();
                let px = u + 0.12 * flow_x;
                let py = v + 0.12 * flow_y;

                let broad = fbm(px * 6.8 + 2.3, py * 6.8 - 1.7, seed ^ 0x6d2b, 3);
                let fine = fbm(px * 18.0 + 4.1, py * 18.0 - 3.3, seed ^ 0x51ed, 2);
                let ridge = 1.0 - (broad * 2.0 - 1.0).abs();
                let luma = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2];
                let presence = 0.55 + 0.45 * smoothstep(0.18, 0.72, luma);
                let detail = ((ridge - 0.5) * 0.11 + (fine - 0.5) * 0.055) * presence;
                for channel in &mut color {
                    *channel = ((*channel - 0.5) * 1.05 + 0.5).clamp(0.0, 1.0) * (1.0 + detail);
                    *channel = channel.clamp(0.0, 1.0);
                }
            }
            let index = ((y * width + x) * 4) as usize;
            out[index] = (color[0] * 255.0).round() as u8;
            out[index + 1] = (color[1] * 255.0).round() as u8;
            out[index + 2] = (color[2] * 255.0).round() as u8;
            out[index + 3] = 255;
        }
    }
    out
}

/// A deterministic demo palette for the CLI, not a product palette.
pub fn demo_palette(seed: u64) -> Palette {
    let mut palette = [[0.0f32; 3]; 8];
    for (index, slot) in palette.iter_mut().enumerate() {
        let h = hash01(seed ^ (index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        *slot = [
            0.16 + 0.55 * h,
            0.20 + 0.50 * hash01(seed ^ 0x1234 ^ index as u64),
            0.28 + 0.55 * hash01(seed ^ 0x5678 ^ index as u64),
        ];
    }
    palette
}

pub fn package_dir(root: &Path, manifest: &MaterialManifest) -> PathBuf {
    root.join(format!("{}-{}", manifest.id, manifest.quality))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> Material {
        bake_frost(42, 8, 96, 54, 20.0, 4).unwrap()
    }

    #[test]
    fn bake_is_deterministic() {
        let a = small();
        let b = small();
        assert_eq!(a.manifest.seam_hash, b.manifest.seam_hash);
        assert_eq!(a.atlas, b.atlas);
    }

    #[test]
    fn atlas_shape_matches_manifest() {
        let material = small();
        assert_eq!(material.atlas_width, 4 * 96);
        assert_eq!(material.atlas_height, 2 * 54);
        assert_eq!(material.manifest.frame_count, 8);
    }

    #[test]
    fn loop_wraps_without_a_jump() {
        let material = small();
        let mut adjacent = 0.0;
        let mut count = 0.0;
        for frame in 0..material.manifest.frame_count as usize {
            let next = (frame + 1) % material.manifest.frame_count as usize;
            let mut delta = 0.0;
            for y in 0..material.manifest.frame_height {
                for x in 0..material.manifest.frame_width {
                    let u = (x as f32 + 0.5) / material.manifest.frame_width as f32;
                    let v = (y as f32 + 0.5) / material.manifest.frame_height as f32;
                    let a = material.sample_frame(frame, u, v);
                    let b = material.sample_frame(next, u, v);
                    delta += (a.0 - b.0).abs() + (a.1 - b.1).abs();
                }
            }
            delta /= (material.manifest.frame_width * material.manifest.frame_height) as f32;
            adjacent += delta;
            count += 1.0;
        }
        let average = adjacent / count;
        let wrap = {
            let last = material.manifest.frame_count as usize - 1;
            let mut delta = 0.0;
            for y in 0..material.manifest.frame_height {
                for x in 0..material.manifest.frame_width {
                    let u = (x as f32 + 0.5) / material.manifest.frame_width as f32;
                    let v = (y as f32 + 0.5) / material.manifest.frame_height as f32;
                    let a = material.sample_frame(last, u, v);
                    let b = material.sample_frame(0, u, v);
                    delta += (a.0 - b.0).abs() + (a.1 - b.1).abs();
                }
            }
            delta / (material.manifest.frame_width * material.manifest.frame_height) as f32
        };
        assert!(
            wrap <= average * 1.8 + 0.002,
            "wrap delta {wrap} vs average {average}"
        );
    }

    #[test]
    fn compose_is_opaque_and_sized() {
        let material = small();
        let palette = demo_palette(7);
        let frame = compose_frost(&material, &palette, 7, 3.0, 120, 64);
        assert_eq!(frame.len(), 120 * 64 * 4);
        assert!(frame.chunks_exact(4).all(|p| p[3] == 255));
    }

    #[test]
    fn lava_detail_adds_structure_without_changing_size() {
        let palette = demo_palette(9);
        let legacy = compose_lava(&palette, 9, 3.0, 80, 48, false);
        let detailed = compose_lava(&palette, 9, 3.0, 80, 48, true);
        assert_eq!(legacy.len(), detailed.len());
        assert_eq!(legacy.len(), 80 * 48 * 4);
        assert_ne!(legacy, detailed);
        assert!(detailed.chunks_exact(4).all(|p| p[3] == 255));
    }

    #[test]
    fn palette_changes_colour_not_structure() {
        let material = small();
        let a = demo_palette(1);
        let b = demo_palette(2);
        let first = compose_frost(&material, &a, 3, 2.0, 64, 36);
        let second = compose_frost(&material, &b, 3, 2.0, 64, 36);
        assert_ne!(first, second);
        let s1 = material.sample_structure(0.4, 0.6, 0.25);
        let s2 = material.sample_structure(0.4, 0.6, 0.25);
        assert_eq!(s1, s2);
    }
}
