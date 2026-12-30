//! Repair FLAC files that can play but cannot seek.
//!
//! Some metadata/remux paths write FLAC without a SEEKTABLE. The audio is fine,
//! but ExoPlayer and other seek-by-index players cannot scrub or restart those
//! tracks. This tool adds the table without re-encoding audio or changing any
//! other metadata block.
//!
//! Usage:
//!   eternal-repair-flac <file-or-folder> [more paths...]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn collect(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_file() {
        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("flac"))
        {
            files.push(path.to_path_buf());
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("flac"))
        {
            files.push(path);
        }
    }
}

fn main() -> ExitCode {
    let mut files = Vec::new();
    for argument in std::env::args_os().skip(1) {
        collect(Path::new(&argument), &mut files);
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        eprintln!("usage: eternal-repair-flac <file-or-folder> [more paths...]");
        return ExitCode::from(2);
    }

    let mut repaired = 0usize;
    let mut failed = 0usize;
    for path in &files {
        match eternal_core::encode::ensure_flac_seektable(path) {
            Ok(true) => {
                repaired += 1;
                println!("repaired {}", path.display());
            }
            Ok(false) => println!("unchanged {}", path.display()),
            Err(error) => {
                failed += 1;
                eprintln!("failed {}: {error:#}", path.display());
            }
        }
    }
    println!(
        "checked {} file(s); repaired {repaired}; failed {failed}",
        files.len()
    );
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
