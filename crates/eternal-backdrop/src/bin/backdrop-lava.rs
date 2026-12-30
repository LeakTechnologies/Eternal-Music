use anyhow::{Context, Result};
use eternal_backdrop::{compose_lava, demo_palette};
use image::{ColorType, ImageFormat};
use std::path::PathBuf;

fn main() -> Result<()> {
    let mut time = 0.0f32;
    let mut width = 960u32;
    let mut height = 540u32;
    let mut out = PathBuf::from("target/backdrop/lava.png");
    let mut seed = 0xE7E2_0001u64;
    let mut legacy = false;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--legacy" {
            legacy = true;
            index += 1;
            continue;
        }
        let value = args.get(index + 1).cloned().unwrap_or_default();
        match args[index].as_str() {
            "--time" => time = value.parse().context("--time")?,
            "--width" => width = value.parse().context("--width")?,
            "--height" => height = value.parse().context("--height")?,
            "--out" => out = PathBuf::from(value),
            "--seed" => seed = value.parse().context("--seed")?,
            other => anyhow::bail!("unknown argument {other}"),
        }
        index += 2;
    }

    let palette = demo_palette(seed);
    let frame = compose_lava(&palette, seed, time, width, height, !legacy);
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
