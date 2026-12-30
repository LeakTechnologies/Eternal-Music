//! Turning the paths an operator chose into files the library can probe.
//!
//! File > Add File to Library and File > Add Folder to Library both accept an
//! archive as well as audio, because a release usually arrives as one. The
//! archive is unpacked **beside itself**, into a folder of the same name: the
//! library keeps a reference to a file rather than a copy of it, so a temporary
//! folder would leave every track pointing at a file that is gone by the next
//! launch.
//!
//! A picture in the archive becomes the cover for the tracks it arrived with,
//! unless a track carries its own - see `artwork::store_cover`.

use std::path::{Path, PathBuf};

use eternal_core::archive;

/// What a batch of chosen paths turned into.
#[derive(Debug, Default)]
pub struct Expanded {
    /// Files to probe: the chosen audio plus everything an archive held.
    pub audio: Vec<PathBuf>,
    /// Extracted track -> the picture that should cover it.
    pub covers: Vec<(PathBuf, PathBuf)>,
    /// Chosen paths that could not be used, with the reason.
    pub failures: Vec<(PathBuf, String)>,
    /// Archive entries that were neither music nor a picture.
    pub skipped: usize,
}

/// Whether `path` is an archive this build can read.
pub fn is_archive(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            eternal_core::scan::ARCHIVE_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
        .unwrap_or(false)
}

/// Where an archive is unpacked: a folder of the same name beside it.
///
/// `None` when the path has no name to use as a folder.
pub fn destination_for(archive: &Path) -> Option<PathBuf> {
    Some(archive.parent()?.join(archive.file_stem()?))
}

/// The paths an import should take from what the operator chose or dropped.
///
/// A folder is walked for the music and archives inside it; anything else is
/// taken as it is. One rule for the menu and for a drop, so the two cannot
/// disagree about what a folder means.
pub fn importable(chosen: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for path in chosen {
        if path.is_dir() {
            let contents = eternal_core::scan::folder_contents(&path);
            paths.extend(contents.audio);
            paths.extend(contents.archives);
        } else {
            paths.push(path);
        }
    }
    paths
}

/// Splits `chosen` into audio to probe and archives to unpack.
///
/// One archive that cannot be read does not stop the batch: it is reported and
/// the rest are still used, the same way an unreadable track does not stop an
/// import.
pub fn expand(chosen: &[PathBuf]) -> Expanded {
    let mut expanded = Expanded::default();
    for path in chosen {
        if !is_archive(path) {
            expanded.audio.push(path.clone());
            continue;
        }
        let Some(destination) = destination_for(path) else {
            expanded.failures.push((
                path.clone(),
                "the archive has no folder to unpack into".to_owned(),
            ));
            continue;
        };
        match archive::extract(path, &destination) {
            Ok(extracted) => {
                expanded.skipped += extracted.skipped;
                if extracted.audio.is_empty() {
                    expanded
                        .failures
                        .push((path.clone(), "the archive held no music".to_owned()));
                }
                if let Some(cover) = extracted.artwork.first() {
                    for track in &extracted.audio {
                        expanded.covers.push((track.clone(), cover.clone()));
                    }
                }
                expanded.audio.extend(extracted.audio);
            }
            Err(error) => expanded.failures.push((path.clone(), format!("{error:#}"))),
        }
    }
    expanded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_is_unpacked_beside_itself() {
        assert_eq!(
            destination_for(Path::new(r"H:\Example\Media\Music\Archive\DLB\Release.zip")),
            Some(PathBuf::from(r"H:\Example\Media\Music\Archive\DLB\Release"))
        );
    }

    #[test]
    fn a_bare_file_name_unpacks_beside_the_current_folder() {
        assert_eq!(
            destination_for(Path::new("Release.zip")),
            Some(PathBuf::from("Release"))
        );
    }

    #[test]
    fn only_archives_this_build_reads_are_unpacked() {
        assert!(is_archive(Path::new(r"C:\Example\Music\release.ZIP")));
        assert!(!is_archive(Path::new(r"C:\Example\Music\release.flac")));
        assert!(!is_archive(Path::new(r"C:\Example\Music\release.rar")));
        assert!(!is_archive(Path::new(r"C:\Example\Music\release")));
    }

    #[test]
    fn audio_paths_pass_through_and_archives_do_not() {
        let expanded = expand(&[PathBuf::from(r"C:\Example\Music\a.flac")]);
        assert_eq!(
            expanded.audio,
            vec![PathBuf::from(r"C:\Example\Music\a.flac")]
        );
        assert!(expanded.covers.is_empty());
        assert!(expanded.failures.is_empty());
    }
}
