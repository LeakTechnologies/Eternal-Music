use anyhow::{Context, Result};
use eternal_backdrop::{bake_frost, package_dir};
use std::path::PathBuf;

fn main() -> Result<()> {
    let mut out = PathBuf::from("target/backdrop");
    let mut frames = 12u32;
    let mut width = 384u32;
    let mut height = 216u32;
    let mut loop_seconds = 30.0f32;
    let mut columns = 4u32;
    let mut seed = 0xE7E2_0001u64;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        let value = args.get(index + 1).cloned().unwrap_or_default();
        match args[index].as_str() {
            "--out" => out = PathBuf::from(value),
            "--frames" => frames = value.parse().context("--frames")?,
            "--width" => width = value.parse().context("--width")?,
            "--height" => height = value.parse().context("--height")?,
            "--loop" => loop_seconds = value.parse().context("--loop")?,
            "--columns" => columns = value.parse().context("--columns")?,
            "--seed" => seed = value.parse().context("--seed")?,
            other => anyhow::bail!("unknown argument {other}"),
        }
        index += 2;
    }

    let material = bake_frost(seed, frames, width, height, loop_seconds, columns)?;
    let directory = package_dir(&out, &material.manifest);
    material.save(&directory)?;
    println!("{}", directory.display());
    Ok(())
}
