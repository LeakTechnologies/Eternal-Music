//! Decode a real file to PCM and sanity-check the output.
//!
//! Run with:
//!   cargo run --features native-ffmpeg --example decode_check -- <audio file> [seconds]

#[cfg(feature = "native-ffmpeg")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use eternal_core::decode::open_decoder;

    let path = match std::env::args().nth(1) {
        Some(p) => p,
        None => {
            eprintln!("usage: decode_check <audio file> [seconds]");
            std::process::exit(2);
        }
    };
    let limit_seconds: f64 = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5.0);

    let sw = std::time::Instant::now();
    let mut dec = open_decoder(std::path::Path::new(&path))?;

    let of = dec.output_format();
    println!("file        : {path}");
    println!(
        "output fmt  : {} Hz, {} ch, depth {:?}",
        of.sample_rate_hz, of.channels, of.bit_depth
    );
    if let Some(d) = dec.duration_seconds() {
        println!("duration    : {d:.2} s");
    }

    let mut total_frames: u64 = 0;
    let mut total_samples: u64 = 0;
    let mut blocks = 0u32;
    let mut peak: f32 = 0.0;
    let mut sum_sq: f64 = 0.0;
    let mut nonfinite = 0u64;
    let mut clipped = 0u64;

    loop {
        let Some(block) = dec.next_block()? else {
            break;
        };
        blocks += 1;
        total_frames += block.frames as u64;
        total_samples += block.samples.len() as u64;
        for &s in &block.samples {
            if !s.is_finite() {
                nonfinite += 1;
                continue;
            }
            let a = s.abs();
            if a > peak {
                peak = a;
            }
            if a > 1.0 {
                clipped += 1;
            }
            sum_sq += (s as f64) * (s as f64);
        }
        if total_frames as f64 / of.sample_rate_hz as f64 >= limit_seconds {
            break;
        }
    }

    let elapsed = sw.elapsed();
    let audio_secs = total_frames as f64 / of.sample_rate_hz as f64;
    let rms = if total_samples > 0 {
        (sum_sq / total_samples as f64).sqrt()
    } else {
        0.0
    };

    println!("\ndecoded     : {total_frames} frames ({audio_secs:.2} s) in {blocks} blocks");
    println!("samples     : {total_samples}");
    println!("peak        : {peak:.6}");
    println!("rms         : {rms:.6}");
    println!("non-finite  : {nonfinite}");
    println!("clipped >1  : {clipped}");
    let realtime = audio_secs / elapsed.as_secs_f64();
    println!(
        "speed       : {realtime:.1}x realtime  ({:.0} ms wall)",
        elapsed.as_secs_f64() * 1000.0
    );

    // Assertions that catch the failure modes that actually matter.
    let ok = total_frames > 0 && peak > 0.0 && nonfinite == 0 && clipped == 0;
    if !ok {
        eprintln!("\nDECODE CHECK FAILED");
        std::process::exit(1);
    }
    println!("\nDECODE CHECK OK");
    Ok(())
}

#[cfg(not(feature = "native-ffmpeg"))]
fn main() {
    eprintln!("built without --features native-ffmpeg");
    std::process::exit(3);
}
