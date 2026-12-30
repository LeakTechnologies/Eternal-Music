//! Play one or more files through the default output device.
//!
//! Usage: cargo run --release -p eternal-audio --features native-ffmpeg --example play -- <file>...

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use eternal_audio::CpalOutput;
use eternal_core::playback::{PlayState, Player, QueueItem};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: play <file> [file ...]");
        eprintln!("\noutput devices:");
        for d in CpalOutput::devices() {
            eprintln!("  {d}");
        }
        return Ok(());
    }

    let queue: Vec<QueueItem> = args
        .iter()
        .map(|a| QueueItem {
            track_id: None,
            title: PathBuf::from(a)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| a.clone()),
            artist: String::new(),
            album: String::new(),
            path: PathBuf::from(a),
            duration_seconds: None,
            cdda: None,
        })
        .collect();

    let output = CpalOutput::new().context("creating output")?;
    let player = Player::spawn(output);

    player.set_queue(queue);
    // Give the queue time to land before starting.
    std::thread::sleep(Duration::from_millis(100));
    player.play();

    let start = Instant::now();
    let mut last_title = String::new();
    let cap = Duration::from_secs(
        std::env::var("ETERNAL_PLAY_MAX_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(600),
    );
    loop {
        let s = player.status();
        if s.title != last_title {
            eprintln!("now playing: {}", s.title);
            last_title = s.title.clone();
        }
        if std::env::var("ETERNAL_PLAY_VERBOSE").is_ok() {
            eprintln!(
                "  t={:>6.1}s state={:?} pos={:>8.2}s dur={:?}",
                start.elapsed().as_secs_f64(),
                s.state,
                s.position_seconds,
                s.duration_seconds
            );
        }
        // Exit once playback has started and then stopped, or at the cap.
        if s.state == PlayState::Stopped && start.elapsed() > Duration::from_millis(500) {
            break;
        }
        if start.elapsed() > cap {
            eprintln!("reached time cap");
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    eprintln!("finished in {:.1}s wall", start.elapsed().as_secs_f64());
    Ok(())
}
