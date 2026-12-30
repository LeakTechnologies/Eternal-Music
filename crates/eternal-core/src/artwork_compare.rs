//! Conservative incoming-artwork assessment. Similarity alone never authorizes replacement.
use crate::artwork::Picture;
use crate::artwork_process::CommandOutput;
use anyhow::{bail, Context, Result};
use std::sync::{atomic::AtomicBool, Arc};
use std::{
    path::Path,
    process::{Command, Stdio},
};

const SIDE: usize = 64;
const MAX_PIXELS: u64 = 16_777_216;

#[derive(Clone, Debug)]
pub struct Fingerprint {
    pub width: u64,
    pub height: u64,
    decoded_hash: String,
    review_colour: bool,
    thumbnail: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Assessment {
    ExactDuplicate,
    /// A review candidate, never a claim of improved fidelity. Upscales,
    /// alternate editions, crops and recompressions must remain user decisions.
    Similar {
        similarity: f64,
        incoming_more_pixels: bool,
    },
    Different,
}

pub fn compare(existing: &Fingerprint, incoming: &Fingerprint) -> Assessment {
    if existing.width == incoming.width
        && existing.height == incoming.height
        && existing.decoded_hash == incoming.decoded_hash
        && !existing.review_colour
        && !incoming.review_colour
    {
        return Assessment::ExactDuplicate;
    }
    let old_ratio = existing.width as f64 / existing.height as f64;
    let new_ratio = incoming.width as f64 / incoming.height as f64;
    if (old_ratio / new_ratio - 1.0).abs() > 0.01 {
        return Assessment::Different;
    }
    let similarity = tile_similarity(&existing.thumbnail, &incoming.thumbnail);
    let error = existing
        .thumbnail
        .iter()
        .zip(&incoming.thumbnail)
        .map(|(a, b)| (*a as f64 - *b as f64).abs())
        .sum::<f64>()
        / (SIDE * SIDE * 4) as f64;
    if similarity >= 0.985 && error <= 3.0 {
        Assessment::Similar {
            similarity,
            incoming_more_pixels: incoming.width >= existing.width
                && incoming.height >= existing.height
                && incoming.width * incoming.height > existing.width * existing.height,
        }
    } else {
        Assessment::Different
    }
}

/// Local-window SSIM across RGBA, including colour and transparency. Scores are
/// a conservative shortlist, not an image identity or a no-reference quality metric.
fn tile_similarity(a: &[u8], b: &[u8]) -> f64 {
    let mut total = 0.0;
    for y in (0..SIDE).step_by(8) {
        for x in (0..SIDE).step_by(8) {
            for channel in 0..4 {
                let mut sum_a = 0.0;
                let mut sum_b = 0.0;
                let mut aa = 0.0;
                let mut bb = 0.0;
                let mut ab = 0.0;
                for dy in 0..8 {
                    for dx in 0..8 {
                        let i = ((y + dy) * SIDE + x + dx) * 4 + channel;
                        let u = a[i] as f64;
                        let v = b[i] as f64;
                        sum_a += u;
                        sum_b += v;
                        aa += u * u;
                        bb += v * v;
                        ab += u * v;
                    }
                }
                let ma = sum_a / 64.0;
                let mb = sum_b / 64.0;
                let va = (aa / 64.0 - ma * ma).max(0.0);
                let vb = (bb / 64.0 - mb * mb).max(0.0);
                let covariance = ab / 64.0 - ma * mb;
                total += ((2.0 * ma * mb + 6.5025) * (2.0 * covariance + 58.5225))
                    / ((ma * ma + mb * mb + 6.5025) * (va + vb + 58.5225));
            }
        }
    }
    total / 256.0
}

pub(crate) fn fingerprint(
    ffmpeg: &Path,
    image: &Path,
    info: Picture,
    cancel: Option<&Arc<AtomicBool>>,
) -> Result<Fingerprint> {
    let run = |program: &Path, image: &Path, args: &[&str]| run(program, image, args, cancel);
    if !image.is_file() {
        bail!("Artwork is not a local file");
    }
    if !matches!(info.codec.as_str(), "png" | "mjpeg" | "jpeg" | "bmp") {
        bail!("Automatic duplicate assessment is limited to still PNG, JPEG and BMP images");
    }
    if info.width == 0
        || info.height == 0
        || info
            .width
            .checked_mul(info.height)
            .is_none_or(|n| n > MAX_PIXELS)
    {
        bail!("Artwork assessment supports images up to 16 megapixels");
    }
    // FFmpeg does not generally apply embedded ICC profiles. Such inputs can
    // still be shortlisted for review, but must not be automatically discarded.
    let length = image.metadata()?.len();
    if length > 64 * 1024 * 1024 {
        bail!("Artwork assessment supports files up to 64 MiB");
    }
    let encoded = std::fs::read(image)?;
    let review_colour = [
        b"ICC_PROFILE".as_slice(),
        b"Exif\0\0",
        b"iCCP",
        b"cICP",
        b"gAMA",
        b"cHRM",
        b"sRGB",
    ]
    .iter()
    .any(|marker| encoded.windows(marker.len()).any(|bytes| bytes == *marker))
        || (info.codec == "bmp"
            && encoded
                .get(14..18)
                .is_some_and(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()) > 40));
    let hash = run(
        ffmpeg,
        image,
        &[
            "-vf",
            "format=rgba64le",
            "-c:v",
            "rawvideo",
            "-f",
            "hash",
            "-hash",
            "sha256",
        ],
    )?;
    let hash = String::from_utf8(hash).context("Invalid decoded image hash")?;
    let hash = hash
        .trim()
        .strip_prefix("SHA256=")
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()))
        .context("FFmpeg did not return a decoded-image SHA-256")?
        .to_owned();
    let thumbnail = run(
        ffmpeg,
        image,
        &[
            "-vf",
            "scale=64:64:flags=area,format=rgba",
            "-f",
            "rawvideo",
        ],
    )?;
    if thumbnail.len() != SIDE * SIDE * 4 {
        bail!("Incomplete artwork thumbnail");
    }
    Ok(Fingerprint {
        width: info.width,
        height: info.height,
        decoded_hash: hash,
        review_colour,
        thumbnail,
    })
}

/// Conservative resolution/detail gain check for an already similar cover.
/// Rejects colour-profile uncertainty, simple resampling and uncorrelated noise.
/// This is a bounded heuristic, not proof of an image's provenance or fidelity.
pub(crate) fn detail_upgrade(
    ffmpeg: &Path,
    old_path: &Path,
    new_path: &Path,
    old: &Fingerprint,
    new: &Fingerprint,
    cancel: Option<&Arc<AtomicBool>>,
) -> Result<bool> {
    let run = |program: &Path, image: &Path, args: &[&str]| run(program, image, args, cancel);
    if old.review_colour
        || new.review_colour
        || new.width < old.width * 3 / 2
        || new.height < old.height * 3 / 2
    {
        return Ok(false);
    }
    if !matches!(compare(old, new), Assessment::Similar { similarity, incoming_more_pixels: true } if similarity >= 0.995)
    {
        return Ok(false);
    }
    let width = new.width.min(1536);
    let height = (new.height * width / new.width).max(1);
    if width <= old.width || height <= old.height {
        return Ok(false);
    }
    let decode =
        |path: &Path, filter: String| run(ffmpeg, path, &["-vf", &filter, "-f", "rawvideo"]);
    let filter = format!("scale={width}:{height}:flags=bicubic,format=gray");
    let existing = decode(old_path, filter.clone())?;
    let incoming = decode(new_path, filter)?;
    let reconstructed = decode(
        new_path,
        format!(
            "scale={}:{}:flags=area,scale={width}:{height}:flags=bicubic,format=gray",
            old.width, old.height
        ),
    )?;
    let expected = (width * height) as usize;
    if existing.len() != expected || incoming.len() != expected || reconstructed.len() != expected {
        bail!("Incomplete detail assessment");
    }
    // An image reproducible by resampling its own smaller version brings no
    // reliable extra detail. Check several common upscale filters as well.
    for flags in ["neighbor", "bilinear", "bicubic", "lanczos"] {
        let baseline = decode(
            old_path,
            format!("scale={width}:{height}:flags={flags},format=gray"),
        )?;
        if baseline.len() != expected {
            bail!("Incomplete upscale assessment");
        }
        let error = incoming
            .iter()
            .zip(&baseline)
            .map(|(a, b)| (*a as f64 - *b as f64).abs())
            .sum::<f64>()
            / expected as f64;
        if error <= 1.25 {
            return Ok(false);
        }
    }
    let residual = incoming
        .iter()
        .zip(&reconstructed)
        .map(|(a, b)| (*a as f64 - *b as f64).abs())
        .sum::<f64>()
        / expected as f64;
    if residual < 1.25 {
        return Ok(false);
    }
    let w = width as usize;
    let h = height as usize;
    let mut old_sharp = 0.0;
    let mut new_sharp = 0.0;
    let mut edge_error = 0.0;
    let mut flat_error = 0.0;
    let mut edges = 0usize;
    let mut flats = 0usize;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let lap = |pixels: &[u8]| {
                (4.0 * pixels[i] as f64
                    - pixels[i - 1] as f64
                    - pixels[i + 1] as f64
                    - pixels[i - w] as f64
                    - pixels[i + w] as f64)
                    .abs()
            };
            old_sharp += lap(&existing);
            new_sharp += lap(&incoming);
            let gradient = (existing[i + 1] as i16 - existing[i - 1] as i16).abs()
                + (existing[i + w] as i16 - existing[i - w] as i16).abs();
            let error = (incoming[i] as f64 - reconstructed[i] as f64).abs();
            if gradient >= 8 {
                edge_error += error;
                edges += 1;
            } else {
                flat_error += error;
                flats += 1;
            }
        }
    }
    if edges < expected / 100 || flats < expected / 100 {
        return Ok(false);
    }
    Ok(new_sharp > old_sharp * 1.15
        && edge_error / edges as f64 > 1.7 * (flat_error / flats as f64).max(0.5))
}

fn run(
    ffmpeg: &Path,
    image: &Path,
    args: &[&str],
    cancel: Option<&Arc<AtomicBool>>,
) -> Result<Vec<u8>> {
    let mut command = Command::new(ffmpeg);
    command
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(image)
        .args(["-map", "0:v:0", "-frames:v", "1", "-threads", "1"])
        .args(args)
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command
        .output_cancellable(cancel)
        .context("Assessing incoming artwork")?;
    if !output.status.success() {
        bail!(
            "Artwork assessment failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn solid(value: u8, width: u64) -> Fingerprint {
        Fingerprint {
            width,
            height: width,
            decoded_hash: format!("{value}-{width}"),
            review_colour: false,
            thumbnail: vec![value; SIDE * SIDE * 4],
        }
    }
    #[test]
    fn exact_requires_dimensions_and_full_decoded_hash() {
        let a = solid(20, 100);
        let mut b = a.clone();
        assert_eq!(compare(&a, &b), Assessment::ExactDuplicate);
        b.review_colour = true;
        assert!(matches!(compare(&a, &b), Assessment::Similar { .. }));
        b.review_colour = false;
        b.decoded_hash = "changed detail".into();
        assert!(matches!(compare(&a, &b), Assessment::Similar { .. }));
        b.width = 200;
        b.height = 100;
        assert_eq!(compare(&a, &b), Assessment::Different);
    }
    #[test]
    fn larger_similar_image_is_only_a_review_candidate() {
        assert!(matches!(
            compare(&solid(20, 100), &solid(20, 200)),
            Assessment::Similar {
                incoming_more_pixels: true,
                ..
            }
        ));
        assert!(matches!(
            compare(&solid(20, 200), &solid(20, 100)),
            Assessment::Similar {
                incoming_more_pixels: false,
                ..
            }
        ));
        assert_eq!(
            compare(&solid(20, 100), &solid(240, 100)),
            Assessment::Different
        );
    }
}
