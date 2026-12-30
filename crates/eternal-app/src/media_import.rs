//! Adding individual media files to the open library.
//!
//! The first import path reads a library XML file. This one is the other
//! half of File > Add File to Library: it probes files the user chooses and
//! inserts them as tracks. Probing happens on a worker because FFprobe is a
//! process per file; the library itself is only touched on the UI thread.
//!
//! The added paths are remembered in the application state and re-probed on the
//! next launch. That is an overlay on top of the library XML store, not a second
//! library format: nothing is written to the XML or to the media files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use eternal_core::probe::Prober;
use eternal_core::{Library, PersistentId, Track, TrackId};

/// Resolve both imported legacy file URLs and native paths added by Eternal.
/// Percent decoding applies to URLs only; native percent characters stay literal.
pub fn source_path(location: &str) -> Option<PathBuf> {
    eternal_core::location_to_path(location).or_else(|| {
        let path = PathBuf::from(location);
        path.is_absolute().then_some(path)
    })
}

/// One file, either as a ready track or with the reason it could not be read.
pub struct Prepared {
    pub path: PathBuf,
    pub track: Option<Track>,
    pub error: Option<String>,
}

/// Probes each path. Never panics and never touches the library.
pub fn prepare(paths: &[PathBuf], prober: Option<&dyn Prober>) -> Vec<Prepared> {
    paths
        .iter()
        .map(|path| {
            if path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("flac"))
            {
                if let Err(error) = eternal_core::encode::ensure_flac_seektable(path) {
                    crate::diagnostics::log(
                        "import",
                        &format!(
                            "could not add a FLAC seek table to {}: {error:#}",
                            path.display()
                        ),
                    );
                }
            }
            let Some(prober) = prober else {
                return Prepared {
                    path: path.clone(),
                    track: None,
                    error: Some(
                        "ffprobe is not available; set ETERNAL_FFPROBE or add it to PATH"
                            .to_owned(),
                    ),
                };
            };
            match prober.probe(path) {
                Ok(audio) => {
                    let mut track = Track {
                        track_id: TrackId(0),
                        persistent_id: Some(PersistentId(eternal_core::scan::stable_path_id(path))),
                        name: path
                            .file_stem()
                            .map(|stem| stem.to_string_lossy().into_owned()),
                        path: Some(path.to_string_lossy().into_owned()),
                        ..Track::default()
                    };
                    // The containing folder is an album fallback, exactly as the
                    // folder scanner treats it; probed tags win below.
                    let folder = path
                        .parent()
                        .and_then(Path::file_name)
                        .and_then(|name| name.to_str())
                        .map(str::to_owned);
                    if track.album.is_none() {
                        track.album =
                            folder.filter(|name| !eternal_core::scan::is_generic_folder_name(name));
                    }
                    audio.merge_onto(&mut track);
                    // A newly added file enters the library now, regardless of
                    // the file's modification date. This drives the timed NEW
                    // badge and New & Popular highlight, not release freshness.
                    if track.date_added.is_none() {
                        track.date_added =
                            Some(eternal_core::xml_timestamp(std::time::SystemTime::now()));
                    }
                    if let Ok(metadata) = std::fs::metadata(path) {
                        track.size_bytes = Some(metadata.len());
                        track.date_modified =
                            metadata.modified().ok().map(eternal_core::xml_timestamp);
                    }
                    Prepared {
                        path: path.clone(),
                        track: Some(track),
                        error: None,
                    }
                }
                Err(error) => Prepared {
                    path: path.clone(),
                    track: None,
                    error: Some(format!("{error:#}")),
                },
            }
        })
        .collect()
}

/// What an insertion did.
#[derive(Debug, Default)]
pub struct Inserted {
    pub added: Vec<TrackId>,
    /// The paths that were inserted, for remembering them.
    pub added_paths: Vec<PathBuf>,
    /// Paths that were already in the library.
    pub duplicates: Vec<PathBuf>,
    /// Paths that could not be prepared, with the reason.
    pub failed: Vec<(PathBuf, String)>,
}

/// Inserts prepared tracks into the library, assigning IDs above the current
/// highest. A path already present is not added twice; a path is compared
/// case-insensitively because the Windows file system is.
pub fn insert(library: &mut Library, prepared: Vec<Prepared>) -> Inserted {
    let mut result = Inserted::default();
    let mut known: HashSet<String> = library
        .tracks
        .values()
        .filter_map(|track| track.path.as_deref())
        .map(normalized)
        .collect();
    let mut next = library
        .tracks
        .keys()
        .next_back()
        .map(|id| id.0 + 1)
        .unwrap_or(1);

    for item in prepared {
        let Some(mut track) = item.track else {
            result
                .failed
                .push((item.path, item.error.unwrap_or_else(|| "unreadable".into())));
            continue;
        };
        let path = track.path.clone().unwrap_or_default();
        if !known.insert(normalized(&path)) {
            result.duplicates.push(item.path);
            continue;
        }
        track.track_id = TrackId(next);
        next += 1;
        result.added.push(track.track_id);
        result.added_paths.push(item.path.clone());
        library.add_track(track);
    }
    result
}

/// A path as the library compares it: resolved through the same boundary the
/// table uses, so a `file://localhost/...` location out of the XML and a plain
/// path out of the Added Files overlay name the same file.
///
/// Without this, an added file is written into the XML on one launch and added
/// again as an overlay on the next, because the two forms do not compare equal.
fn normalized(path: &str) -> String {
    source_path(path)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
        .replace('/', "\\")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(path: &str) -> Track {
        Track {
            track_id: TrackId(0),
            path: Some(path.into()),
            name: Some("Song".into()),
            ..Track::default()
        }
    }

    fn prepared(path: &str) -> Prepared {
        Prepared {
            path: PathBuf::from(path),
            track: Some(track(path)),
            error: None,
        }
    }

    #[test]
    fn insertion_assigns_ids_above_the_library() {
        let mut library = Library::new();
        library.add_track(Track {
            track_id: TrackId(4),
            ..Track::default()
        });
        let inserted = insert(&mut library, vec![prepared(r"C:\Example\Music\a.flac")]);
        assert_eq!(inserted.added, vec![TrackId(5)]);
        assert_eq!(library.tracks.len(), 2);
    }

    #[test]
    fn an_existing_path_is_not_added_twice() {
        let mut library = Library::new();
        let first = insert(&mut library, vec![prepared(r"C:\Example\Music\a.flac")]);
        assert_eq!(first.added.len(), 1);
        let second = insert(&mut library, vec![prepared(r"c:\Example\music\A.FLAC")]);
        assert!(second.added.is_empty());
        assert_eq!(second.duplicates.len(), 1);
        assert_eq!(library.tracks.len(), 1);
    }

    #[test]
    fn an_unreadable_file_is_reported_and_does_not_stop_the_batch() {
        let mut library = Library::new();
        let inserted = insert(
            &mut library,
            vec![
                Prepared {
                    path: PathBuf::from(r"C:\Example\Music\broken.flac"),
                    track: None,
                    error: Some("no audio stream".into()),
                },
                prepared(r"C:\Example\Music\good.flac"),
            ],
        );
        assert_eq!(inserted.added.len(), 1);
        assert_eq!(inserted.failed.len(), 1);
        assert!(inserted.failed[0].1.contains("no audio stream"));
    }
}
