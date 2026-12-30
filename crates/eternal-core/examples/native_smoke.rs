//! Smoke test for the native FFmpeg backend.
//!
//! Run with:
//!   cargo run --features native-ffmpeg --example native_smoke -- <audio file>
//!
//! Proves the libAV bindings link *and* execute: initialise libAV, demux a real
//! file, read its stream parameters, and pull packets.

#[cfg(feature = "native-ffmpeg")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use ffmpeg_next as ff;

    let path = match std::env::args().nth(1) {
        Some(p) => p,
        None => {
            eprintln!("usage: native_smoke <audio file>");
            std::process::exit(2);
        }
    };

    ff::init()?;
    println!("ffmpeg::init OK");

    let mut ctx = ff::format::input(&path)?;
    println!("opened: {path}");
    println!("  duration : {:?} (stream timebase units)", ctx.duration());
    println!("  bit_rate : {:?}", ctx.bit_rate());

    let stream_count = ctx.streams().count();
    println!("  streams  : {stream_count}");

    if let Some(stream) = ctx.streams().best(ff::media::Type::Audio) {
        let params = stream.parameters();
        println!(
            "  audio stream idx {} medium {:?} codec_id {:?}",
            stream.index(),
            params.medium(),
            params.id()
        );
        println!("  time_base : {}", stream.time_base());
    }

    // Pull packets to prove the demuxer actually runs.
    let mut packets = 0usize;
    let mut bytes = 0usize;
    for (_stream, packet) in ctx.packets() {
        packets += 1;
        bytes += packet.size();
        if packets >= 10 {
            break;
        }
    }
    println!("  read {packets} packets (~{bytes} bytes)");

    println!("\nNATIVE FFMPEG BACKEND OK");
    Ok(())
}

#[cfg(not(feature = "native-ffmpeg"))]
fn main() {
    eprintln!("built without --features native-ffmpeg");
    std::process::exit(3);
}
