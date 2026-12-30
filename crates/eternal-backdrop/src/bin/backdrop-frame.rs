use anyhow::{Context, Result};
use eternal_backdrop::{compose_frost, demo_palette, Material};
use image::{ColorType, ImageFormat};
use std::path::PathBuf;

fn main() -> Result<()> {
    let mut material_dir: Option<PathBuf> = None;
    let mut time = 0.0f32;
    let mut width = 480u32;
    let mut height = 64u32;
    let mut out = PathBuf::from("target/backdrop/frame.png");
    let mut seed = 0xE7E2_0001u64;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        let value = args.get(index + 1).cloned().unwrap_or_default();
        match args[index].as_str() {
            "--material" => material_dir = Some(PathBuf::from(value)),
            "--time" => time = value.parse().context("--time")?,
            "--width" => width = value.parse().context("--width")?,
            "--height" => height = value.parse().context("--height")?,
            "--out" => out = PathBuf::from(value),
            "--seed" => seed = value.parse().context("--seed")?,
            other => anyhow::bail!("unknown argument {other}"),
        }
        index += 2;
    }

    let directory = material_dir.context("--material is required")?;
    let material = Material::load(&directory)?;
    let palette = demo_palette(seed);
    let frame = compose_frost(&material, &palette, seed, time, width, height);
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    image::save_buffer_with_format(
        &out,
        &frame,
        width,
        height,
        ColorType::Rgba8,
        ImageFormat::Png,
    )
    .with_context(|| format!("writing {}", out.display()))?;
    println!("{}", out.display());
    Ok(())
}
