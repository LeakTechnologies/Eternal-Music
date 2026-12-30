//! Converts one file with a named encoder, for checking the backend by hand.
//!
//! ```text
//! cargo run -p eternal-core --example convert -- <source> <dest-dir> <aac|alac|mp3|aiff|wav> [kbps]
//! ```
//!
//! The source is only read; the output goes to the directory given. Nothing is
//! added to any library.

use std::path::PathBuf;

use anyhow::{bail, Result};
use eternal_core::encode::{Encoder, EncoderSettings, Tags};
use eternal_core::Converter;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        bail!("usage: convert <source> <dest-dir> <aac|alac|mp3|aiff|wav> [kbps]");
    }
    let source = PathBuf::from(&args[0]);
    let dest = PathBuf::from(&args[1]);
    let encoder = match args[2].to_ascii_lowercase().as_str() {
        "aac" | "m4a" => Encoder::Aac,
        "alac" | "lossless" => Encoder::AppleLossless,
        "mp3" => Encoder::Mp3,
        "aiff" => Encoder::Aiff,
        "wav" => Encoder::Wav,
        other => bail!("unknown encoder {other}"),
    };
    let mut settings = match encoder {
        Encoder::Aac => EncoderSettings::aac_default(),
        Encoder::Mp3 => EncoderSettings::mp3_default(),
        other => EncoderSettings::lossless(other),
    };
    if let Some(kbps) = args.get(3) {
        settings.bitrate_kbps = Some(kbps.parse()?);
    }

    let converter = Converter::discover()?;
    let converted = converter.convert(&source, &dest, &settings, &Tags::default())?;
    println!("ffmpeg: {}", converter.ffmpeg().display());
    println!("output: {}", converted.path.display());
    match &converted.audio {
        Some(audio) => println!(
            "probed: {} ms, {} kbps, {:?}",
            audio.duration_ms, audio.bit_rate_kbps, audio.codec
        ),
        None => println!("probed: no probe backend; only the file was written"),
    }
    Ok(())
}
