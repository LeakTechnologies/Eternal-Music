//! Media folder scanner.
//!
//! Scans a directory tree for decodable audio, recording file identity and the
//! sidecar assets that sit alongside it (artwork, lyrics). Tag *probing* is left to
//! the decode layer; this pass only builds the inventory, because walking 114 GB
//! should stay fast and interruption-tolerant.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::model::{Library, PersistentId, Track, TrackId};

/// Extensions we recognise as audio. FFmpeg-backed probing decides whether a file
/// actually decodes; this list only keeps the walk cheap.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "flac", "mp3", "m4a", "aac", "mp4", "wav", "wave", "aiff", "aif", "aifc", "alac", "ogg", "oga",
    "opus", "wma", "ape", "wv", "mpc", "dsf", "dff", "mka", "webm", "tta", "ofr", "tak",
];

pub const PLAYLIST_EXTENSIONS: &[&str] = &["m3u", "m3u8", "cue", "pls"];

/// Archives a folder walk offers to unpack. Only the formats
/// `eternal_core::archive` can read belong here.
pub const ARCHIVE_EXTENSIONS: &[&str] = &["zip"];

pub const ARTWORK_FILENAMES: &[&str] = &[
    "folder.jpg",
    "folder.png",
    "cover.jpg",
    "cover.png",
    "front.jpg",
    "front.png",
    "album.jpg",
    "album.png",
    "artwork.jpg",
    "artwork.png",
];

#[derive(Debug, Default, Clone)]
pub struct ScanStats {
    pub audio_files: usize,
    pub artwork_files: usize,
    pub lyric_files: usize,
    pub playlist_files: usize,
    pub skipped_unsupported: usize,
    pub directories: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Default, Clone)]
pub struct ScanResult {
    pub library: Library,
    pub stats: ScanStats,
    /// Album folder -> artwork file, so tracks can find their cover.
    pub artwork_by_folder: BTreeMap<PathBuf, PathBuf>,
    /// Track file -> lyrics file.
    pub lyrics_by_track: BTreeMap<PathBuf, PathBuf>,
    /// Discovered playlists that are not part of the iTunes model.
    pub sidecar_playlists: Vec<PathBuf>,
}

fn has_ext(path: &Path, exts: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
        .unwrap_or(false)
}

/// Directories that must not contribute tracks: hidden tool/config folders and
/// Eternal's own repair backups. A backup of an album is not a second album.
fn ignored_directory(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    name.starts_with('.') || name.starts_with("eternal-tag-backup-")
}

/// Folder names that are OS/download containers, not album/artist metadata.
pub fn is_generic_folder_name(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    matches!(
        n.as_str(),
        "downloads"
            | "download"
            | "music"
            | "audio"
            | "new folder"
            | "desktop"
            | "documents"
            | "videos"
            | "temp"
            | "tmp"
    )
}

fn stem_lower(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// How strongly a file name says "this is the album's cover".
///
/// Lower is stronger: the position in `ARTWORK_FILENAMES` is the order the
/// reference looks for the names, and a picture that is not one of them ties
/// last. The ranking lives here because the folder scan and the archive reader
/// ask the same question.
pub fn artwork_rank(path: &Path) -> usize {
    let name = stem_lower(path);
    ARTWORK_FILENAMES
        .iter()
        .position(|known| *known == name)
        .unwrap_or(ARTWORK_FILENAMES.len())
}

/// Whether `candidate` should replace `existing` as a folder's cover.
///
/// A canonical name always beats a picture that is not one, so a stray shot
/// cannot displace the album art; among equals the first one seen stays.
pub fn prefer_artwork(existing: Option<&Path>, candidate: &Path) -> bool {
    match existing {
        None => true,
        Some(existing) => artwork_rank(candidate) < artwork_rank(existing),
    }
}

/// Walk `root` and build a library of one track per audio file.
///
/// Track IDs are assigned sequentially from 1 in a deterministic traversal order
/// (sorted), so repeated scans of the same tree produce identical libraries.
pub fn scan_folder(root: &Path) -> Result<ScanResult> {
    let mut result = ScanResult::default();
    let mut next_id: u64 = 1;
    let mut seen_dirs = std::collections::BTreeSet::new();

    // Pass 1: walk and classify.
    let mut audio: Vec<PathBuf> = Vec::new();
    let mut artwork: Vec<(PathBuf, PathBuf)> = Vec::new(); // (folder, file)
    let mut lyrics: Vec<PathBuf> = Vec::new();

    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        // Guard against symlink loops via canonical identity.
        let canon = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !seen_dirs.insert(canon) {
            continue;
        }
        result.stats.directories += 1;

        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut sorted: Vec<_> = entries.flatten().collect();
        sorted.sort_by_key(|e| e.file_name());

        for entry in sorted {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if !ignored_directory(&path) {
                    stack.push(path);
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }

            if has_ext(&path, AUDIO_EXTENSIONS) {
                if let Ok(md) = entry.metadata() {
                    result.stats.total_bytes += md.len();
                }
                result.stats.audio_files += 1;
                audio.push(path);
            } else if has_ext(&path, PLAYLIST_EXTENSIONS) {
                result.stats.playlist_files += 1;
                result.sidecar_playlists.push(path);
            } else {
                let name = stem_lower(&path);
                if ARTWORK_FILENAMES.contains(&name.as_str()) {
                    result.stats.artwork_files += 1;
                    if let Some(parent) = path.parent() {
                        artwork.push((parent.to_path_buf(), path));
                    }
                } else if has_ext(&path, &["lrc", "txt"]) && path_is_lyrics(&path) {
                    result.stats.lyric_files += 1;
                    lyrics.push(path);
                } else {
                    result.stats.skipped_unsupported += 1;
                }
            }
        }
    }

    audio.sort();
    lyrics.sort();

    // Album folder -> artwork (first match wins; `folder.*` sorts before `cover.*`
    // only if we sort, so prefer the canonical names by priority).
    for (folder, file) in artwork {
        let replace = prefer_artwork(
            result.artwork_by_folder.get(&folder).map(PathBuf::as_path),
            &file,
        );
        if replace {
            result.artwork_by_folder.insert(folder, file);
        }
    }

    // Track file -> sibling .lrc with a matching stem.
    for lrc in &lyrics {
        let Some(stem) = lrc.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(parent) = lrc.parent() else { continue };
        let candidate = parent.join(format!("{stem}.flac"));
        if candidate.exists() {
            result.lyrics_by_track.insert(candidate, lrc.clone());
        }
    }

    // Pass 2: build tracks in sorted order.
    for path in &audio {
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let (track_no, name) = parse_track_number(stem);
        let parent = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str());

        let size_bytes = std::fs::metadata(path).ok().map(|metadata| metadata.len());
        let mut track = Track {
            track_id: TrackId(next_id),
            persistent_id: Some(PersistentId(stable_path_id(path))),
            name: Some(name.to_string()),
            path: Some(path.to_string_lossy().into_owned()),
            size_bytes,
            ..Default::default()
        };
        if let Some(n) = track_no {
            track.track_number = Some(n);
        }
        // Album falls back to the containing folder, which is how Soulseek-style
        // trees are laid out. The decode layer will overwrite this from tags.
        // Generic download/system folders are not meaningful album metadata.
        if let Some(p) = parent {
            if !is_generic_folder_name(p) {
                track.album = Some(p.to_string());
            }
        }

        result.library.add_track(track);
        next_id += 1;
    }

    Ok(result)
}

/// What a folder offers to an *existing* library.
///
/// `scan_folder` builds a library of its own; this answers the narrower
/// question File > Add Folder to Library asks: which files should be probed and
/// inserted, and which archives should be unpacked first.
#[derive(Debug, Default, Clone)]
pub struct FolderContents {
    pub audio: Vec<PathBuf>,
    pub archives: Vec<PathBuf>,
    /// Files that are neither music nor an archive.
    pub skipped: usize,
}

/// Walk `root` for the files an import would take.
///
/// Only music and archives are reported. A folder's own `cover.jpg` is not
/// returned: a picture becomes a track's artwork when it arrives inside an
/// archive, which is the case where the library has nowhere else to look.
pub fn folder_contents(root: &Path) -> FolderContents {
    let mut contents = FolderContents::default();
    let mut seen_dirs = std::collections::BTreeSet::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        // The same symlink guard as `scan_folder`: a loop must not walk forever.
        let canon = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !seen_dirs.insert(canon) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut sorted: Vec<_> = entries.flatten().collect();
        sorted.sort_by_key(|entry| entry.file_name());
        for entry in sorted {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !ignored_directory(&path) {
                    stack.push(path);
                }
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            if has_ext(&path, AUDIO_EXTENSIONS) {
                contents.audio.push(path);
            } else if has_ext(&path, ARCHIVE_EXTENSIONS) {
                contents.archives.push(path);
            } else {
                contents.skipped += 1;
            }
        }
    }
    contents.audio.sort();
    contents.archives.sort();
    contents
}

/// A `.txt` next to audio is treated as lyrics only if a same-stem audio file exists;
/// plain readmes and notes are left alone.
fn path_is_lyrics(path: &Path) -> bool {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("lrc"))
        .unwrap_or(false)
    {
        return true;
    }
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(parent) = path.parent() else {
        return false;
    };
    AUDIO_EXTENSIONS
        .iter()
        .any(|ext| parent.join(format!("{stem}.{ext}")).exists())
}

/// "03 - Title" or "03. Title" -> (Some(3), "Title").
fn parse_track_number(stem: &str) -> (Option<u32>, &str) {
    for sep in [" - ", " – ", ". ", "_"] {
        if let Some((head, rest)) = stem.split_once(sep) {
            let digits: String = head.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() && digits.len() == head.len() {
                let trimmed = rest.trim();
                if !trimmed.is_empty() {
                    return (digits.parse().ok(), trimmed);
                }
            }
        }
    }
    (None, stem)
}

/// Deterministic identity from the absolute path, so a track keeps its ID across
/// rescans. FNV-1a keeps this dependency-free and stable.
pub fn stable_path_id(path: &Path) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_track_numbers() {
        assert_eq!(parse_track_number("03 - Title"), (Some(3), "Title"));
        assert_eq!(parse_track_number("07. Other"), (Some(7), "Other"));
        assert_eq!(parse_track_number("NoNumber"), (None, "NoNumber"));
        assert_eq!(parse_track_number("2019 - Live"), (Some(2019), "Live"));
    }

    #[test]
    fn stable_path_id_is_path_sensitive() {
        assert_ne!(
            stable_path_id(Path::new("a.flac")),
            stable_path_id(Path::new("b.flac"))
        );
        assert_eq!(
            stable_path_id(Path::new("a.flac")),
            stable_path_id(Path::new("a.flac"))
        );
    }

    #[test]
    fn hidden_and_repair_backup_folders_do_not_become_albums() {
        let root = std::env::temp_dir().join(format!(
            "eternal-scan-hidden-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let hidden = root.join(".hidden-tool");
        let backup = root.join(".eternal-tag-backup-20260101-000000");
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(root.join("01 - Real.flac"), b"a").unwrap();
        std::fs::write(hidden.join("02 - Hidden.flac"), b"a").unwrap();
        std::fs::write(backup.join("03 - Backup.flac"), b"a").unwrap();

        let scanned = scan_folder(&root).unwrap();
        assert_eq!(scanned.library.tracks.len(), 1);
        let contents = folder_contents(&root);
        assert_eq!(contents.audio, vec![root.join("01 - Real.flac")]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_folder_offers_audio_and_archives() {
        let root = std::env::temp_dir().join(format!("eternal-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let album = root.join("Album");
        std::fs::create_dir_all(&album).unwrap();
        std::fs::write(album.join("01 - One.flac"), b"a").unwrap();
        std::fs::write(album.join("cover.jpg"), b"c").unwrap();
        std::fs::write(album.join("notes.txt"), b"n").unwrap();
        std::fs::write(root.join("Other.zip"), b"z").unwrap();

        let contents = folder_contents(&root);
        assert_eq!(contents.audio, vec![album.join("01 - One.flac")]);
        assert_eq!(contents.archives, vec![root.join("Other.zip")]);
        assert_eq!(contents.skipped, 2);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn scanned_tracks_record_the_file_size() {
        let root = std::env::temp_dir().join(format!(
            "eternal-scan-size-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let album = root.join("Album");
        std::fs::create_dir_all(&album).unwrap();
        std::fs::write(album.join("01 - One.flac"), b"abcd").unwrap();
        let scanned = scan_folder(&root).unwrap();
        let track = scanned.library.tracks.values().next().unwrap();
        assert_eq!(track.size_bytes, Some(4));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn folder_prefers_a_canonical_cover_name_over_another_picture() {
        assert!(prefer_artwork(None, Path::new("folder.jpg")));
        assert!(prefer_artwork(
            Some(Path::new("artwork.jpg")),
            Path::new("folder.png")
        ));
        assert!(prefer_artwork(
            Some(Path::new("cover.jpg")),
            Path::new("folder.jpg")
        ));
        // A less canonical name never displaces the one already chosen.
        assert!(!prefer_artwork(
            Some(Path::new("folder.jpg")),
            Path::new("artwork.jpg")
        ));
    }
}
