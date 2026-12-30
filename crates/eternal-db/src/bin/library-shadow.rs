//! Import the current XML library into a shadow SQLite database and print a
//! parity report. The XML remains authoritative until the staged cutover.

use anyhow::{bail, Context, Result};
use eternal_db::library::LibraryStore;
use std::path::PathBuf;

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let source = args
        .next()
        .map(PathBuf::from)
        .context("usage: eternal-library-shadow <library.xml> [database.db]")?;
    let database = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| source.with_extension("db"));
    if args.next().is_some() {
        bail!("usage: eternal-library-shadow <library.xml> [database.db]");
    }
    let library = eternal_core::import_itunes_xml(&source)
        .with_context(|| format!("reading {}", source.display()))?;
    let mut store = LibraryStore::open(&database)?;
    let report = store.import_library(&library)?;
    let parity = store.compare(&library)?;
    println!(
        "shadow {} -> {}: {} tracks, {} playlists, {} playlist items; schema {}",
        source.display(),
        database.display(),
        report.tracks,
        report.playlists,
        report.playlist_items,
        report.schema_version
    );
    println!(
        "parity: expected {} tracks / {} playlists; stored {} tracks / {} playlists; {} track mismatches, {} playlist mismatches",
        parity.expected_tracks,
        parity.expected_playlists,
        parity.stored_tracks,
        parity.stored_playlists,
        parity.mismatched_tracks.len(),
        parity.mismatched_playlists.len()
    );
    if !parity.is_clean() {
        bail!("shadow parity failed: {parity:?}");
    }
    Ok(())
}
