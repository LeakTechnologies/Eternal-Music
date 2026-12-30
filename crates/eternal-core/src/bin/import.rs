//! `eternal-import` — exercise the core against a real library.
//!
//! Usage:
//!   eternal-import xml   <path to iTunes Music Library.xml>
//!   eternal-import scan  <media folder> [--top N]

use std::path::PathBuf;

use anyhow::Result;
use eternal_core::{import_itunes_xml, probe_all, scan_folder, FfprobeBackend, Prober};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: eternal-import <xml|scan> <path> [--top N]");
        std::process::exit(2);
    }

    match args[1].as_str() {
        "xml" => run_xml(
            PathBuf::from(&args[2]),
            args.iter().any(|arg| arg == "--smart-rules"),
            args.iter().any(|arg| arg == "--refresh"),
        ),
        "scan" => {
            let top = args
                .iter()
                .position(|a| a == "--top")
                .and_then(|i| args.get(i + 1))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(15);
            let probe = args.iter().any(|a| a == "--probe");
            let threads: usize = args
                .iter()
                .position(|a| a == "--threads")
                .and_then(|i| args.get(i + 1))
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| {
                    std::thread::available_parallelism()
                        .map(|n| n.get().saturating_mul(2))
                        .unwrap_or(8)
                });
            run_scan(PathBuf::from(&args[2]), top, probe, threads)
        }
        other => {
            eprintln!("unknown mode: {other}");
            std::process::exit(2);
        }
    }
}

fn run_xml(path: PathBuf, show_rules: bool, refresh: bool) -> Result<()> {
    let mut lib = import_itunes_xml(&path)?;
    // The membership the file carries, for comparison with the refreshed one.
    let mut cached_counts: std::collections::BTreeMap<String, usize> = Default::default();
    for p in lib.playlists.values() {
        let n = match &p.membership {
            eternal_core::Membership::Explicit(v) => v.len(),
            eternal_core::Membership::Smart { cached, .. } => cached.len(),
        };
        cached_counts.insert(p.name.clone(), n);
    }
    if refresh {
        // The original refreshes its smart playlists when a library is loaded.
        let retained = eternal_core::refresh_smart_playlists(&mut lib);
        for (playlist, reason) in retained {
            let name = lib
                .playlists
                .get(&playlist)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            println!("  retained {name}: {reason}");
        }
    }
    println!("iTunes XML : {}", path.display());
    println!("library pid: {:?}", lib.library_persistent_id);
    println!("music folder: {:?}", lib.music_folder);
    println!("tracks     : {}", lib.track_count());
    println!("playlists  : {}", lib.playlists.len());
    println!();

    for t in lib.tracks.values().take(15) {
        println!("  [{}] {}", t.track_id, t.display_name());
        println!(
            "       artist={:?} album={:?} kind={:?}",
            t.artist, t.album, t.kind
        );
        println!(
            "       dur={:?}ms  br={:?}kbps  sr={:?}Hz  size={:?}",
            t.duration_ms, t.bit_rate_kbps, t.sample_rate_hz, t.size_bytes
        );
        if let Some(p) = &t.path {
            let native = eternal_core::location_to_path(p);
            let exists = native.as_ref().map(|n| n.exists()).unwrap_or(false);
            println!("       path={}  [exists on disk: {}]", p, exists);
        }
    }

    println!();
    for p in lib.playlists.values() {
        let n = match &p.membership {
            eternal_core::Membership::Explicit(v) => v.len(),
            eternal_core::Membership::Smart { cached, .. } => cached.len(),
        };
        println!(
            "  playlist {:<3} {:<28} kind={:?} tracks={} (cached {})",
            p.playlist_id.0,
            p.name,
            p.distinguished_kind,
            n,
            cached_counts.get(&p.name).copied().unwrap_or(n)
        );
        if let eternal_core::Membership::Smart { criteria, .. } = &p.membership {
            match criteria.evaluation_issue() {
                Some(reason) => println!("       retaining imported membership: {reason}"),
                None => println!("       rules supported for membership refresh"),
            }
            if show_rules {
                if let Some(limit) = &criteria.limit {
                    println!("       limit: {}", serde_json::to_string(limit)?);
                }
                if let Some(source) = &criteria.imported {
                    println!("{}", serde_json::to_string_pretty(&source.decoded)?);
                }
            }
        }
    }
    Ok(())
}

fn run_scan(root: PathBuf, top: usize, do_probe: bool, threads: usize) -> Result<()> {
    let mut result = scan_folder(&root)?;

    if do_probe {
        let prober = match FfprobeBackend::discover() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("probe backend unavailable ({e}); continuing without tags");
                println!();
                return report(&result, top, &root);
            }
        };
        println!(
            "probing with {} ({} threads)...",
            prober.backend_name(),
            threads
        );
        let sw = std::time::Instant::now();

        let paths: Vec<PathBuf> = result
            .library
            .tracks
            .values()
            .filter_map(|t| t.path.as_ref().map(PathBuf::from))
            .collect();

        let probed = probe_all(&prober, &paths, threads);

        let mut ok = 0usize;
        let mut failed = 0usize;
        let mut by_path: std::collections::HashMap<PathBuf, eternal_core::ProbedAudio> =
            std::collections::HashMap::new();
        for (path, res) in probed {
            match res {
                Ok(a) => {
                    ok += 1;
                    by_path.insert(path, a);
                }
                Err(_) => {
                    failed += 1;
                }
            }
        }

        // Enrich in place; tags override folder-name guesses.
        for track in result.library.tracks.values_mut() {
            if let Some(p) = track.path.as_ref() {
                if let Some(a) = by_path.get(&PathBuf::from(p)) {
                    a.clone().merge_onto(track);
                }
            }
        }

        println!(
            "probed {ok} ok, {failed} failed in {:.1}s",
            sw.elapsed().as_secs_f32()
        );

        // Summary of what probing actually taught us.
        let lib = &result.library;
        let mut with_artist = 0;
        let mut with_album = 0;
        let mut with_year = 0;
        let mut with_art = 0;
        let mut rates: std::collections::BTreeMap<u32, usize> = Default::default();
        let mut depths: std::collections::BTreeMap<u16, usize> = Default::default();
        let mut channels: std::collections::BTreeMap<u16, usize> = Default::default();
        let mut codecs: std::collections::BTreeMap<String, usize> = Default::default();
        for t in lib.tracks.values() {
            if t.artist.is_some() {
                with_artist += 1;
            }
            if t.album.is_some() {
                with_album += 1;
            }
            if t.year.is_some() {
                with_year += 1;
            }
            if t.artwork_count.unwrap_or(0) > 0 {
                with_art += 1;
            }
            if let Some(r) = t.sample_rate_hz {
                *rates.entry(r).or_default() += 1;
            }
            if let Some(d) = t.bit_depth {
                *depths.entry(d).or_default() += 1;
            }
            if let Some(c) = t.channels {
                *channels.entry(c).or_default() += 1;
            }
            if let Some(k) = &t.kind {
                *codecs.entry(k.clone()).or_default() += 1;
            }
        }
        println!();
        println!("tag coverage after probe:");
        println!("  artist   : {with_artist}");
        println!("  album    : {with_album}");
        println!("  year     : {with_year}");
        println!("  artwork  : {with_art}");
        println!("  sample rates  : {:?}", rates);
        println!("  bit depths   : {:?}", depths);
        println!("  channel counts: {:?}", channels);
        println!("  kinds         : {:?}", codecs);
    }

    report(&result, top, &root)
}

fn report(
    result: &eternal_core::scan::ScanResult,
    top: usize,
    root: &std::path::Path,
) -> Result<()> {
    let s = &result.stats;
    println!("scan root    : {}", root.display());
    println!("directories  : {}", s.directories);
    println!("audio files  : {}", s.audio_files);
    println!("artwork      : {}", s.artwork_files);
    println!("lyrics       : {}", s.lyric_files);
    println!("playlists    : {}", s.playlist_files);
    println!("skipped      : {}", s.skipped_unsupported);
    println!("total size   : {:.2} GB", s.total_bytes as f64 / 1e9);
    println!("tracks built : {}", result.library.track_count());
    println!();

    println!("first {top} tracks:");
    for t in result.library.tracks.values().take(top) {
        println!(
            "  [{:>5}] {:<44} album={:?}",
            t.track_id.0,
            t.display_name(),
            t.album
        );
    }

    println!();
    let mut albums: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for t in result.library.tracks.values() {
        *albums.entry(t.album.as_deref().unwrap_or("?")).or_default() += 1;
    }
    println!("distinct albums: {}", albums.len());
    let mut v: Vec<_> = albums.into_iter().collect();
    v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    println!("top albums by track count:");
    for (name, n) in v.iter().take(10) {
        println!("  {n:>4}  {name}");
    }

    if !result.artwork_by_folder.is_empty() {
        println!();
        println!("albums with artwork: {}", result.artwork_by_folder.len());
    }
    if !result.lyrics_by_track.is_empty() {
        println!("tracks with lyrics : {}", result.lyrics_by_track.len());
    }
    Ok(())
}
