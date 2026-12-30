//! Library organization planning.
//!
//! This module owns the mapping from a track's identity and metadata to its
//! canonical media-folder path. It does not move files or edit the library;
//! callers preview the plan and apply it explicitly.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::model::{Library, Track};

/// The subdirectory under the library's `Music Folder`.
pub const MUSIC_SUBDIR: &str = "Music";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedPath {
    /// Path relative to the music folder, beginning with `Music`.
    pub relative: PathBuf,
    /// The complete destination path.
    pub destination: PathBuf,
    /// Whether the plan needs a `Disc N` directory.
    pub multi_disc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrganizeError {
    MissingSourceExtension(PathBuf),
    InvalidSourceExtension(PathBuf),
}

impl fmt::Display for OrganizeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingSourceExtension(path) => {
                write!(formatter, "{} has no file extension", path.display())
            }
            Self::InvalidSourceExtension(path) => {
                write!(
                    formatter,
                    "{} has an invalid file extension",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for OrganizeError {}

/// Resolve the library's `Music Folder` to a native path.
///
/// The XML stores this as a `file://localhost/...` URL, but a native absolute
/// path is accepted as a fallback for a library created locally.
pub fn library_music_root(library: &Library) -> Option<PathBuf> {
    let raw = library.music_folder.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    crate::plist::location_to_path(raw).or_else(|| {
        let path = PathBuf::from(raw);
        path.is_absolute().then_some(path)
    })
}

/// Plan the canonical destination for one track.
///
/// Layout:
///
/// ```text
/// <Music Folder>/Music/<Album Artist>/<Album>/<NN> <Title>.<ext>
/// ```
///
/// Multi-disc albums add a `Disc N` directory before the file. Album artist
/// falls back to artist; missing metadata gets explicit, stable placeholders.
/// Metadata is never used directly as a path component before Windows-safe
/// component sanitization.
pub fn plan_track(
    music_folder: &Path,
    track: &Track,
    source: &Path,
) -> Result<PlannedPath, OrganizeError> {
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::trim)
        .filter(|extension| !extension.is_empty())
        .ok_or_else(|| OrganizeError::MissingSourceExtension(source.to_path_buf()))?
        .to_ascii_lowercase();
    if extension.contains(['/', '\\', ':']) {
        return Err(OrganizeError::InvalidSourceExtension(source.to_path_buf()));
    }

    let album_artist = component(
        track
            .album_artist
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .or(track.artist.as_deref()),
        "Unknown Artist",
    );
    let album = component(track.album.as_deref(), "Unknown Album");
    let title = component(
        track
            .name
            .as_deref()
            .or_else(|| source.file_stem().and_then(|stem| stem.to_str())),
        "Unknown Title",
    );
    let track_number = track
        .track_number
        .filter(|number| *number > 0)
        .map(|number| format!("{number:02} "))
        .unwrap_or_default();
    let filename = format!("{track_number}{title}.{extension}");
    let filename = component(Some(&filename), "Unknown Title");

    let disc = track.disc_number.filter(|number| *number > 1);
    let mut relative = PathBuf::from(MUSIC_SUBDIR).join(&album_artist).join(&album);
    if let Some(disc) = disc {
        relative.push(format!("Disc {disc}"));
    }
    relative.push(filename);

    // Every component came from sanitization, but keep the containment rule
    // explicit: a future component change must not let metadata escape the root.
    if relative.components().any(|part| {
        matches!(
            part,
            std::path::Component::ParentDir | std::path::Component::RootDir
        )
    }) {
        // Defensive fallback; sanitization should make this unreachable.
        let safe = format!("{}-{}.{}", album_artist, album, extension);
        relative = PathBuf::from(MUSIC_SUBDIR).join(sanitize_component(&safe, "Unknown Title"));
    }

    Ok(PlannedPath {
        destination: music_folder.join(&relative),
        relative,
        multi_disc: disc.is_some(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrganizationStatus {
    AlreadyOrganized,
    Candidate,
    MissingSource,
    NoPath,
    InvalidSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganizationEntry {
    pub track_id: crate::model::TrackId,
    pub source: Option<PathBuf>,
    pub planned: Option<PlannedPath>,
    pub status: OrganizationStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OrganizationPlan {
    pub root: PathBuf,
    pub entries: Vec<OrganizationEntry>,
}

impl OrganizationPlan {
    pub fn candidates(&self) -> impl Iterator<Item = &OrganizationEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.status == OrganizationStatus::Candidate)
    }

    pub fn already_organized(&self) -> impl Iterator<Item = &OrganizationEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.status == OrganizationStatus::AlreadyOrganized)
    }

    pub fn missing(&self) -> impl Iterator<Item = &OrganizationEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.status == OrganizationStatus::MissingSource)
    }

    pub fn invalid(&self) -> impl Iterator<Item = &OrganizationEntry> {
        self.entries.iter().filter(|entry| {
            matches!(
                entry.status,
                OrganizationStatus::NoPath | OrganizationStatus::InvalidSource
            )
        })
    }
}

/// Build a preview for every track in the library.
///
/// This never touches the filesystem beyond checking whether a source exists.
/// `AlreadyOrganized` means the source already equals the canonical destination;
/// a file can be under the media root and still be a `Candidate` when its folder
/// layout differs.
pub fn plan_library(library: &Library, root: &Path) -> OrganizationPlan {
    let mut plan = OrganizationPlan {
        root: root.to_path_buf(),
        entries: Vec::with_capacity(library.tracks.len()),
    };
    for (id, track) in &library.tracks {
        let source = track.path.as_deref().and_then(native_source_path);
        let Some(source) = source else {
            plan.entries.push(OrganizationEntry {
                track_id: *id,
                source: None,
                planned: None,
                status: OrganizationStatus::NoPath,
            });
            continue;
        };
        let planned = plan_track(root, track, &source);
        let status = if !source.is_file() {
            OrganizationStatus::MissingSource
        } else {
            match &planned {
                Ok(planned) if same_path(&source, &planned.destination) => {
                    OrganizationStatus::AlreadyOrganized
                }
                Ok(_) => OrganizationStatus::Candidate,
                Err(_) => OrganizationStatus::InvalidSource,
            }
        };
        plan.entries.push(OrganizationEntry {
            track_id: *id,
            source: Some(source),
            planned: planned.ok(),
            status,
        });
    }
    plan
}

fn native_source_path(value: &str) -> Option<PathBuf> {
    crate::plist::location_to_path(value).or_else(|| {
        let path = PathBuf::from(value);
        path.is_absolute().then_some(path)
    })
}

fn same_path(left: &Path, right: &Path) -> bool {
    left.to_string_lossy()
        .replace('/', "\\")
        .eq_ignore_ascii_case(&right.to_string_lossy().replace('/', "\\"))
}

fn component(value: Option<&str>, fallback: &str) -> String {
    sanitize_component(value.unwrap_or_default(), fallback)
}

/// Windows-safe path component. Invalid characters become `_`; trailing dots
/// and spaces are removed; reserved device names are prefixed. Unicode is kept.
fn sanitize_component(value: &str, fallback: &str) -> String {
    let mut cleaned: String = value
        .trim()
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
                )
            {
                '_'
            } else {
                character
            }
        })
        .collect();
    while cleaned.ends_with('.') || cleaned.ends_with(' ') {
        cleaned.pop();
    }
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return fallback.to_owned();
    }
    let stem = cleaned
        .split_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(&cleaned)
        .trim()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        cleaned.insert(0, '_');
    }
    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Track, TrackId};

    fn track() -> Track {
        Track {
            track_id: TrackId(1),
            name: Some("The Robots".into()),
            artist: Some("Kraftwerk".into()),
            album: Some("The Man-Machine".into()),
            album_artist: Some("Kraftwerk".into()),
            track_number: Some(1),
            ..Track::default()
        }
    }

    fn expected_relative(parts: &[&str]) -> PathBuf {
        parts
            .iter()
            .fold(PathBuf::new(), |path, part| path.join(part))
    }

    #[test]
    fn plans_the_canonical_album_path() {
        let music_root = Path::new("Music Library");
        let source = Path::new("incoming").join("robots.flac");
        let planned = plan_track(music_root, &track(), &source).unwrap();
        let relative = expected_relative(&[
            "Music",
            "Kraftwerk",
            "The Man-Machine",
            "01 The Robots.flac",
        ]);
        assert_eq!(planned.relative, relative);
        assert_eq!(planned.destination, music_root.join(&relative));
        assert!(!planned.multi_disc);
    }

    #[test]
    fn album_artist_wins_and_artist_is_the_fallback() {
        let mut value = track();
        value.album_artist = None;
        assert_eq!(
            plan_track(Path::new("Media"), &value, Path::new("robots.flac"))
                .unwrap()
                .relative,
            expected_relative(&[
                "Music",
                "Kraftwerk",
                "The Man-Machine",
                "01 The Robots.flac",
            ])
        );
        value.artist = None;
        assert!(
            plan_track(Path::new("Media"), &value, Path::new("robots.flac"))
                .unwrap()
                .relative
                .starts_with(expected_relative(&["Music", "Unknown Artist"]))
        );
    }

    #[test]
    fn multi_disc_albums_get_a_disc_directory() {
        let mut value = track();
        value.disc_number = Some(2);
        assert_eq!(
            plan_track(Path::new("Media"), &value, Path::new("robots.flac"))
                .unwrap()
                .relative,
            expected_relative(&[
                "Music",
                "Kraftwerk",
                "The Man-Machine",
                "Disc 2",
                "01 The Robots.flac",
            ])
        );
    }

    #[test]
    fn missing_track_number_and_title_use_stable_fallbacks() {
        let mut value = track();
        value.track_number = None;
        value.name = None;
        let source = Path::new("incoming").join("robots.flac");
        assert_eq!(
            plan_track(Path::new("Media"), &value, &source)
                .unwrap()
                .relative,
            expected_relative(&["Music", "Kraftwerk", "The Man-Machine", "robots.flac",])
        );
    }

    #[test]
    fn invalid_and_reserved_components_are_sanitized() {
        let mut value = track();
        value.album_artist = Some(r"AC/DC: Live?".into());
        value.album = Some("CON".into());
        value.name = Some("A <B> | C".into());
        let planned = plan_track(Path::new("Media"), &value, Path::new("robots.flac")).unwrap();
        assert_eq!(
            planned.relative,
            expected_relative(&["Music", "AC_DC_ Live_", "_CON", "01 A _B_ _ C.flac",])
        );
        assert!(!planned.relative.to_string_lossy().contains(".."));
    }

    #[test]
    fn unicode_is_preserved() {
        let mut value = track();
        value.album_artist = Some("Björk".into());
        value.album = Some("Homogénic".into());
        value.name = Some("Jóga".into());
        assert!(plan_track(
            Path::new(r"C:\Example\Media"),
            &value,
            Path::new("joga.flac")
        )
        .unwrap()
        .relative
        .to_string_lossy()
        .contains("Björk"));
    }

    #[test]
    fn library_plan_separates_organized_candidates_and_missing_sources() {
        let root = std::env::temp_dir().join(format!(
            "eternal-organize-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let organized = root
            .join("Music")
            .join("Kraftwerk")
            .join("The Man-Machine")
            .join("01 The Robots.flac");
        std::fs::create_dir_all(organized.parent().unwrap()).unwrap();
        std::fs::write(&organized, b"organized").unwrap();
        let candidate = root.join("incoming").join("robots.flac");
        std::fs::create_dir_all(candidate.parent().unwrap()).unwrap();
        std::fs::write(&candidate, b"candidate").unwrap();

        let mut library = Library::default();
        let mut organized_track = track();
        organized_track.path = Some(organized.to_string_lossy().into_owned());
        library.add_track(organized_track);
        let mut candidate_track = track();
        candidate_track.track_id = TrackId(2);
        candidate_track.path = Some(candidate.to_string_lossy().into_owned());
        library.add_track(candidate_track);
        let missing_track = Track {
            track_id: TrackId(3),
            path: Some(root.join("missing.flac").to_string_lossy().into_owned()),
            ..track()
        };
        library.add_track(missing_track);
        let no_path = Track {
            track_id: TrackId(4),
            ..track()
        };
        library.add_track(no_path);

        let plan = plan_library(&library, &root);
        assert_eq!(plan.already_organized().count(), 1);
        assert_eq!(plan.candidates().count(), 1);
        assert_eq!(plan.missing().count(), 1);
        assert_eq!(plan.invalid().count(), 1);
        let candidate = plan.candidates().next().unwrap();
        assert_eq!(
            candidate.planned.as_ref().unwrap().relative,
            expected_relative(&[
                "Music",
                "Kraftwerk",
                "The Man-Machine",
                "01 The Robots.flac",
            ])
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn extension_is_required() {
        let error = plan_track(
            Path::new(r"C:\Example\Media"),
            &track(),
            Path::new("robots"),
        )
        .unwrap_err();
        assert!(matches!(error, OrganizeError::MissingSourceExtension(_)));
    }

    #[test]
    fn library_music_folder_is_resolved_from_the_url() {
        let library = Library {
            music_folder: Some(
                "file://localhost/C:/Profiles/Example/Music/iTunes/iTunes%20Media/".into(),
            ),
            ..Library::default()
        };
        assert_eq!(
            library_music_root(&library),
            Some(PathBuf::from(
                "C:/Profiles/Example/Music/iTunes/iTunes Media/"
            ))
        );
    }
}
