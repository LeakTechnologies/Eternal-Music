//! Preview and apply the canonical Eternal library layout.
//!
//! The source collection is never moved or deleted. Files are copied into the
//! chosen managed root, verified by SHA-256, and only then are their library
//! paths updated and the XML saved.
//!
//! Usage:
//!   eternal-organize --library <xml> --root <folder>             [preview]
//!   eternal-organize --library <xml> --root <folder> --apply     [copy + save]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use eternal_core::organize::{plan_library, OrganizationEntry};
use eternal_core::{import_itunes_xml, Document};
use sha2::{Digest, Sha256};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<()> {
    let mut library_path = None;
    let mut root = None;
    let mut apply = false;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.to_string_lossy().as_ref() {
            "--library" => {
                library_path = arguments.next().map(PathBuf::from);
            }
            "--root" => {
                root = arguments.next().map(PathBuf::from);
            }
            "--apply" => apply = true,
            other => anyhow::bail!(
                "unknown argument {other:?}\nusage: eternal-organize --library <xml> --root <folder> [--apply]"
            ),
        }
    }
    let library_path = library_path.ok_or_else(|| anyhow::anyhow!("--library is required"))?;
    let root = root.ok_or_else(|| anyhow::anyhow!("--root is required"))?;

    let mut library = import_itunes_xml(&library_path)?;
    let plan = plan_library(&library, &root);
    let candidates = plan.candidates().collect::<Vec<_>>();
    let already = plan.already_organized().count();
    let missing = plan.missing().count();
    let invalid = plan.invalid().count();
    println!("library: {}", library_path.display());
    println!("managed root: {}", root.display());
    println!(
        "candidates: {}; already organized: {already}; missing: {missing}; invalid: {invalid}",
        candidates.len()
    );

    let mut destinations: HashMap<PathBuf, usize> = HashMap::new();
    for entry in &candidates {
        if let Some(destination) = entry.planned.as_ref().map(|planned| &planned.destination) {
            *destinations.entry(destination.clone()).or_default() += 1;
        }
    }
    let duplicate_destinations = destinations
        .iter()
        .filter(|(_, count)| **count > 1)
        .map(|(path, count)| format!("{} ({count} sources)", path.display()))
        .collect::<Vec<_>>();
    if !duplicate_destinations.is_empty() {
        println!("destination collisions:");
        for collision in &duplicate_destinations {
            println!("  {collision}");
        }
    }

    for entry in &candidates {
        if let (Some(source), Some(planned)) = (&entry.source, &entry.planned) {
            let destination = &planned.destination;
            print!("{} -> {}", source.display(), destination.display());
            if destination.exists() {
                match same_content(source, destination) {
                    Ok(true) => print!(" [same content; reuse]"),
                    Ok(false) => print!(" [COLLISION; will not overwrite]"),
                    Err(error) => print!(" [unreadable: {error}]"),
                }
            }
            println!();
        }
    }

    if !apply {
        println!("preview only; pass --apply to copy and update the library");
        return Ok(());
    }
    if !duplicate_destinations.is_empty() {
        anyhow::bail!("refusing to apply because multiple tracks share a destination");
    }

    std::fs::create_dir_all(&root)?;
    let mut document = Document::open(&library_path)?;
    let mut copied = 0usize;
    let mut reused = 0usize;
    let mut failed = Vec::new();
    for entry in &candidates {
        match apply_entry(entry) {
            Ok(Applied::Copied) => copied += 1,
            Ok(Applied::Reused) => reused += 1,
            Err(error) => failed.push(format!(
                "{}: {error:#}",
                entry
                    .source
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "unknown source".to_owned())
            )),
        }
    }
    if !failed.is_empty() {
        for error in &failed {
            eprintln!("{error}");
        }
        anyhow::bail!(
            "{} of {} candidate(s) failed; the library was not changed",
            failed.len(),
            candidates.len()
        );
    }

    for entry in &candidates {
        let Some(planned) = &entry.planned else {
            continue;
        };
        let Some(track) = library.tracks.get_mut(&entry.track_id) else {
            continue;
        };
        track.path = Some(planned.destination.to_string_lossy().into_owned());
    }
    document.set_music_folder(&root)?;
    document.apply(&library)?;
    let backup = document.save()?;
    println!(
        "copied {copied}; reused {reused}; updated {}; backup {}",
        candidates.len(),
        backup.display()
    );
    Ok(())
}

enum Applied {
    Copied,
    Reused,
}

fn apply_entry(entry: &OrganizationEntry) -> anyhow::Result<Applied> {
    let source = entry
        .source
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("candidate has no source"))?;
    let destination = entry
        .planned
        .as_ref()
        .map(|planned| &planned.destination)
        .ok_or_else(|| anyhow::anyhow!("candidate has no destination"))?;
    if destination.exists() {
        if !same_content(source, destination)? {
            anyhow::bail!("destination already exists with different bytes");
        }
        return Ok(Applied::Reused);
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = destination.with_file_name(format!(
        ".{}.eternal-part",
        destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("track")
    ));
    let result = (|| -> anyhow::Result<()> {
        std::fs::copy(source, &temporary)?;
        if !same_content(source, &temporary)? {
            anyhow::bail!("copied bytes do not match the source");
        }
        std::fs::rename(&temporary, destination)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(Applied::Copied)
}

fn same_content(left: &Path, right: &Path) -> anyhow::Result<bool> {
    if std::fs::metadata(left)?.len() != std::fs::metadata(right)?.len() {
        return Ok(false);
    }
    Ok(hash(left)? == hash(right)?)
}

fn hash(path: &Path) -> anyhow::Result<Vec<u8>> {
    let mut file = std::fs::File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = std::io::Read::read(&mut file, &mut buffer)?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    Ok(digest.finalize().to_vec())
}
