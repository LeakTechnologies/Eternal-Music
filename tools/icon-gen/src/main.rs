//! Rasterise the Eternal square mark into the PNG sizes the app and docs need,
//! and assemble a multi-resolution Windows `.ico`.
//!
//! Usage: icon-gen <square-mark.svg> <output-dir>
//!
//! A pure-Rust pipeline (resvg + tiny-skia) so no system image toolchain is
//! required on any developer machine.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};

/// Sizes used for launchers, the taskbar, tray, and high-density displays.
const SIZES: [u32; 9] = [16, 24, 32, 48, 64, 128, 256, 512, 1024];

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let svg = args
        .next()
        .ok_or_else(|| anyhow!("usage: icon-gen <square-mark.svg> <output-dir>"))?;
    let out = args
        .next()
        .ok_or_else(|| anyhow!("usage: icon-gen <square-mark.svg> <output-dir>"))?;

    let svg_path = PathBuf::from(&svg);
    let out_dir = PathBuf::from(&out);
    std::fs::create_dir_all(&out_dir)
        .with_context(|| format!("creating {}", out_dir.display()))?;

    let bytes = std::fs::read(&svg_path)
        .with_context(|| format!("reading {}", svg_path.display()))?;

    let options = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&bytes, &options).context("parsing SVG")?;
    // The mark is authored square; render at whatever size is requested rather
    // than inheriting any physical-size assumption from the tree.
    let canvas = tree.size();

    let mut pngs: Vec<(u32, Vec<u8>)> = Vec::new();
    for size in SIZES {
        let png = render(&tree, size, canvas)
            .with_context(|| format!("rendering {size}x{size}"))?;
        let path = out_dir.join(format!("eternal-{size}.png"));
        std::fs::write(&path, &png).with_context(|| format!("writing {}", path.display()))?;
        println!("  {} ({} bytes)", path.display(), png.len());
        pngs.push((size, png));
    }

    // The ICO directory encodes width and height in one byte, with 0 meaning
    // 256. Sizes above 256 therefore cannot be represented and must stay as
    // standalone PNGs, or Windows reads a 512px payload as a 256px image.
    let ico_entries: Vec<(u32, Vec<u8>)> = pngs
        .iter()
        .filter(|(size, _)| *size <= 256)
        .cloned()
        .collect();
    if ico_entries.is_empty() {
        return Err(anyhow!("no sizes at or below 256 were rendered"));
    }
    let ico = build_ico(&ico_entries);
    let ico_path = out_dir.join("eternal.ico");
    std::fs::write(&ico_path, &ico).with_context(|| format!("writing {}", ico_path.display()))?;
    println!(
        "  {} ({} bytes, {} sizes; 512/1024 kept as PNG)",
        ico_path.display(),
        ico.len(),
        ico_entries.len()
    );
    Ok(())
}

/// Render the tree to a square RGBA pixmap at `size` and encode as PNG.
fn render(tree: &resvg::usvg::Tree, size: u32, canvas: resvg::usvg::Size) -> Result<Vec<u8>> {
    // Fit the authored viewBox into the requested square without distortion.
    let scale = (size as f32 / canvas.width()).min(size as f32 / canvas.height());
    let w = canvas.width() * scale;
    let h = canvas.height() * scale;
    let tx = (size as f32 - w) / 2.0;
    let ty = (size as f32 - h) / 2.0;
    let transform = tiny_skia::Transform::from_translate(tx, ty).post_scale(scale, scale);
    let mut pixmap = tiny_skia::Pixmap::new(size, size)
        .ok_or_else(|| anyhow!("allocating {size}x{size} pixmap"))?;
    resvg::render(tree, transform, &mut pixmap.as_mut());
    pixmap
        .encode_png()
        .map(|p| p.to_vec())
        .map_err(|e| anyhow!("encoding PNG: {e}"))
}

/// Assemble a Windows `.ico` holding PNG-compressed entries.
///
/// PNG-compressed ICO entries are supported since Windows Vista and are read by
/// every currently supported Windows, including the shell's large-icon view.
fn build_ico(entries: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let count = entries.len() as u16;
    // ICONDIR: reserved, type (1 = icon), image count.
    let mut ico = Vec::with_capacity(6 + entries.len() * 16 + 1024);
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&count.to_le_bytes());

    // Directory entries, then the image payloads.
    let header = 6 + entries.len() * 16;
    let mut offset = header;
    for (size, png) in entries {
        // 256 is encoded as 0 in the single-byte dimension fields.
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        ico.push(dim); // width
        ico.push(dim); // height
        ico.push(0); // palette size (0 = truecolour)
        ico.push(0); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // colour planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += png.len();
    }
    for (_, png) in entries {
        ico.extend_from_slice(png);
    }
    ico
}

/// Kept so the module compiles as a library target in future extensions.
#[allow(dead_code)]
fn _unused(_: &Path) {}
