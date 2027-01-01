//! Writing the library back to Apple XML.
//!
//! Reading the XML into [`Library`] is deliberately lossy: the model names the
//! fields Eternal uses and drops the rest, including keys a later iTunes writes
//! and keys nobody here understands yet. Serialising that model would therefore
//! delete data on the first save - artwork counts, sort overrides, file
//! bookkeeping, smart-playlist blobs - none of which is ours to lose.
//!
//! So a save does not serialise the model. It keeps the parsed tree the file
//! arrived as, applies the model's *movements* to it, and writes it back. What
//! Eternal changed changes; everything else is left as it was found.
//!
//! Two rules follow, and both are deliberate:
//!
//! * A field is written when the model has a value for it. A field the model
//!   does not have is **left alone**, not removed. Eternal cannot yet clear a
//!   field in the interface, so "absent in the model" always means "Eternal did
//!   not change it" - and treating that as "delete it" is how a save loses an
//!   unparsed value.
//! * A playlist's `Playlist Items` is rewritten only when the file already had
//!   one for that playlist. The master library entry has no such key in the
//!   original, and adding one would invent a shape the reference does not write.
//!
//! Writing is a backup, a temporary sibling and a rename, in that order. The
//! backup is taken once per opened document, so a long session keeps the file as
//! it was before the session rather than one copy per edit.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{anyhow, bail, Context, Result};
use plist::{Dictionary, Value};

use crate::{Library, Membership, PlaylistId, Track, TrackId};

/// A library file, kept as the tree it was read from.
pub struct Document {
    path: PathBuf,
    value: Value,
    /// The file as it was when opened: a length and a modification time. A save
    /// refuses to run when either changed, because that means something else
    /// wrote the file after it was read and this tree is stale.
    opened_len: u64,
    opened_modified: Option<SystemTime>,
    backup: Option<PathBuf>,
}

/// What an application of the model changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Applied {
    pub removed: usize,
    pub added: usize,
    pub tracks: usize,
}

impl Document {
    /// Create a new, valid empty Apple XML library and open it for writing.
    pub fn create(path: &Path, music_folder: Option<&Path>) -> Result<Self> {
        if path.exists() {
            bail!("{} already exists", path.display());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let mut root = Dictionary::new();
        root.insert(
            "Major Version".into(),
            Value::Integer(plist::Integer::from(1)),
        );
        root.insert(
            "Minor Version".into(),
            Value::Integer(plist::Integer::from(1)),
        );
        root.insert(
            "Date".into(),
            Value::Date(plist::Date::from(SystemTime::now())),
        );
        root.insert(
            "Application Version".into(),
            Value::String("11.0.0.163".into()),
        );
        root.insert("Features".into(), Value::Integer(plist::Integer::from(0)));
        root.insert("Show Content Ratings".into(), Value::Boolean(true));
        let music_folder_url = music_folder.map(music_folder_url).unwrap_or_default();
        root.insert("Music Folder".into(), Value::String(music_folder_url));
        let identity = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(1);
        root.insert(
            "Library Persistent ID".into(),
            Value::String(format!("{identity:016X}")),
        );
        root.insert("Tracks".into(), Value::Dictionary(Dictionary::new()));
        root.insert("Playlists".into(), Value::Array(Vec::new()));
        Value::Dictionary(root)
            .to_file_xml(path)
            .with_context(|| format!("creating the library at {}", path.display()))?;
        Self::open(path)
    }

    /// Read a library file and keep its tree.
    pub fn open(path: &Path) -> Result<Self> {
        let value = Value::from_file(path)
            .with_context(|| format!("reading the library at {}", path.display()))?;
        if !value
            .as_dictionary()
            .is_some_and(|d| d.contains_key("Tracks"))
        {
            bail!(
                "{} is not an iTunes library: it has no Tracks dictionary",
                path.display()
            );
        }
        let metadata = std::fs::metadata(path)
            .with_context(|| format!("reading the library at {}", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
            value,
            opened_len: metadata.len(),
            opened_modified: metadata.modified().ok(),
            backup: None,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Point the library at a different managed media root.
    pub fn set_music_folder(&mut self, folder: &Path) -> Result<()> {
        let root = self
            .value
            .as_dictionary_mut()
            .ok_or_else(|| anyhow!("the library root is not a dictionary"))?;
        root.insert(
            "Music Folder".into(),
            Value::String(music_folder_url(folder)),
        );
        Ok(())
    }

    /// The copy taken before this document's first save, if it has saved.
    pub fn backup(&self) -> Option<&Path> {
        self.backup.as_deref()
    }

    /// Apply the model's movements to the tree.
    ///
    /// Idempotent: applying the same model twice changes nothing the first
    /// application did not already change.
    pub fn apply(&mut self, library: &Library) -> Result<Applied> {
        let root = self
            .value
            .as_dictionary_mut()
            .ok_or_else(|| anyhow!("the library root is not a dictionary"))?;

        let mut tracks = match root.remove("Tracks") {
            Some(Value::Dictionary(tracks)) => tracks,
            Some(_) => bail!("the library's Tracks entry is not a dictionary"),
            None => Dictionary::new(),
        };

        // The model is the authority for *which* tracks exist; the tree is the
        // authority for everything else about them. A record the model no longer
        // holds is one the operator deleted.
        let kept: HashSet<String> = library.tracks.keys().map(|id| id.to_string()).collect();
        let before = tracks.len();
        tracks.retain(|key, _| kept.contains(key));
        let removed = before - tracks.len();

        let mut added = 0usize;
        for (id, track) in &library.tracks {
            let key = id.to_string();
            if !tracks.contains_key(&key) {
                tracks.insert(key.clone(), Value::Dictionary(Dictionary::new()));
                added += 1;
            }
            let Some(Value::Dictionary(record)) = tracks.get_mut(&key) else {
                bail!("track {id} is not a dictionary in the library");
            };
            update_track(record, track);
        }

        let tracks_held = tracks.len();
        root.insert("Tracks".into(), Value::Dictionary(tracks));
        update_playlists(root, library);
        root.insert(
            "Date".into(),
            Value::Date(plist::Date::from(SystemTime::now())),
        );

        Ok(Applied {
            removed,
            added,
            tracks: tracks_held,
        })
    }

    /// Write the tree back, keeping a copy of the file as it was.
    ///
    /// Returns the backup path the first time it is called, and the same path
    /// afterwards so a caller can report it without tracking it itself.
    pub fn save(&mut self) -> Result<PathBuf> {
        self.check_unmodified()?;

        let name = self
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| anyhow!("the library path has no file name"))?;
        let directory = self
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();

        let backup_path = match &self.backup {
            Some(path) => path.clone(),
            None => {
                let path = directory.join(format!("{name}.eternal-{}.bak", stamp()));
                std::fs::copy(&self.path, &path).with_context(|| {
                    format!(
                        "copying {} to {} before saving",
                        self.path.display(),
                        path.display()
                    )
                })?;
                self.backup = Some(path.clone());
                path
            }
        };

        // Written beside the file and renamed over it, so a crash mid-write
        // cannot leave a half-written library.
        let temporary = directory.join(format!(".{name}.eternal-tmp"));
        if let Err(error) = self.value.to_file_xml(&temporary) {
            let _ = std::fs::remove_file(&temporary);
            return Err(anyhow!(error))
                .with_context(|| format!("writing the library to {}", temporary.display()));
        }
        if let Err(error) = std::fs::rename(&temporary, &self.path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(anyhow!(error))
                .with_context(|| format!("replacing {}", self.path.display()));
        }

        let metadata = std::fs::metadata(&self.path)?;
        self.opened_len = metadata.len();
        self.opened_modified = metadata.modified().ok();
        Ok(backup_path)
    }

    /// Refuse to overwrite a file that changed after it was read.
    fn check_unmodified(&self) -> Result<()> {
        let metadata = std::fs::metadata(&self.path)
            .with_context(|| format!("reading the library at {}", self.path.display()))?;
        let changed =
            metadata.len() != self.opened_len || metadata.modified().ok() != self.opened_modified;
        if changed {
            bail!(
                "{} changed on disk since it was opened, so it was not overwritten. \
                 Reopen it and make the change again.",
                self.path.display()
            );
        }
        Ok(())
    }
}

/// Write one track's fields into its record.
///
/// Only fields the model has are written; see the module comment for why absent
/// values are left alone rather than removed.
fn update_track(record: &mut Dictionary, track: &Track) {
    // The dictionary key is the identity Eternal reads, but the reference
    // writes the same value inside the record as `Track ID`. A record added by
    // this application otherwise reaches iTunes with no Track ID at all.
    set_integer(record, "Track ID", Some(track.track_id.0));
    if let Some(persistent) = track.persistent_id {
        set_string(
            record,
            "Persistent ID",
            Some(&format!("{:016X}", persistent.0)),
        );
    }

    set_optional_string(record, "Name", &track.name);
    set_optional_string(record, "Artist", &track.artist);
    set_optional_string(record, "Album", &track.album);
    set_optional_string(record, "Album Artist", &track.album_artist);
    set_optional_string(record, "Sort Name", &track.sort_name);
    set_optional_string(record, "Sort Artist", &track.sort_artist);
    set_optional_string(record, "Sort Album", &track.sort_album);
    set_optional_string(record, "Sort Album Artist", &track.sort_album_artist);
    set_optional_string(record, "Sort Composer", &track.sort_composer);
    set_optional_string(record, "Genre", &track.genre);
    set_optional_string(record, "Composer", &track.composer);
    set_optional_string(record, "Comment", &track.comment);
    set_optional_string(record, "Grouping", &track.grouping);
    set_optional_string(record, "Kind", &track.kind);
    set_optional_string(record, "Track Type", &track.track_type);
    if track.alternate_titles.is_empty() {
        record.remove("Alternate Titles");
    } else {
        let items = track
            .alternate_titles
            .iter()
            .map(|alias| {
                let mut entry = Dictionary::new();
                entry.insert("Title".into(), Value::String(alias.title.clone()));
                entry.insert("Language".into(), Value::String(alias.language.clone()));
                entry.insert("Kind".into(), Value::String(alias.kind.clone()));
                entry.insert("Source".into(), Value::String(alias.source.clone()));
                Value::Dictionary(entry)
            })
            .collect();
        record.insert("Alternate Titles".into(), Value::Array(items));
    }

    set_integer(record, "Track Number", track.track_number.map(u64::from));
    set_integer(record, "Disc Number", track.disc_number.map(u64::from));
    set_signed(record, "Year", track.year.map(i64::from));
    set_optional_string(record, "Release Date", &track.release_date);
    set_integer(record, "Size", track.size_bytes);
    set_integer(record, "Total Time", track.duration_ms);
    set_integer(record, "Bit Rate", track.bit_rate_kbps.map(u64::from));
    set_integer(record, "Sample Rate", track.sample_rate_hz.map(u64::from));
    set_integer(record, "Channels", track.channels.map(u64::from));
    set_integer(record, "Bit Depth", track.bit_depth.map(u64::from));
    set_integer(record, "Artwork Count", track.artwork_count.map(u64::from));
    set_integer(
        record,
        "File Folder Count",
        track.file_folder_count.map(u64::from),
    );
    set_integer(
        record,
        "Library Folder Count",
        track.library_folder_count.map(u64::from),
    );

    set_integer(record, "Play Count", track.play_count.map(u64::from));
    set_integer(record, "Skip Count", track.skip_count.map(u64::from));
    set_integer(record, "Rating", track.rating.map(u64::from));
    if let Some(computed) = track.rating_computed {
        record.insert("Rating Computed".into(), Value::Boolean(computed));
    }
    set_integer(record, "Rating Updated At", track.rating_updated_at);
    set_integer(record, "Album Rating", track.album_rating.map(u64::from));

    set_optional_date(record, "Date Added", &track.date_added);
    set_optional_date(record, "Date Modified", &track.date_modified);
    set_optional_date(record, "Play Date UTC", &track.play_date_utc);
    set_optional_date(record, "Skip Date", &track.skip_date_utc);

    // Flags the model carries as booleans. `Disabled` is the checkbox drawn
    // inverted in the table, so it has to survive a round trip unchanged.
    if let Some(disabled) = track.media.disabled {
        record.insert("Disabled".into(), Value::Boolean(disabled));
    }
    if let Some(compilation) = track.media.compilation {
        record.insert("Compilation".into(), Value::Boolean(compilation));
    }
    if let Some(explicit) = track.explicit {
        record.insert("Explicit".into(), Value::Boolean(explicit));
    }

    if let Some(path) = &track.path {
        record.insert("Location".into(), Value::String(location_url(path)));
    }
}

/// Rewrite the playlist membership the model is authoritative for.
fn update_playlists(root: &mut Dictionary, library: &Library) {
    let Some(Value::Array(playlists)) = root.get_mut("Playlists") else {
        return;
    };
    let mut existing_ids = HashSet::new();
    for entry in playlists.iter_mut() {
        let Value::Dictionary(record) = entry else {
            continue;
        };
        let Some(id) = record.get("Playlist ID").and_then(as_u64) else {
            continue;
        };
        existing_ids.insert(id);
        let Some(playlist) = library.playlists.get(&PlaylistId(id)) else {
            continue;
        };
        // Eternal-native pin state is omitted from the XML when false so an
        // imported original playlist stays byte-shaped unless pinned.
        if playlist.pinned {
            record.insert("Eternal Pinned".into(), Value::Boolean(true));
        } else {
            record.remove("Eternal Pinned");
        }

        match &playlist.membership {
            Membership::Explicit(items) => {
                if record.contains_key("Playlist Items") {
                    record.insert("Playlist Items".into(), items_value(items));
                }
            }
            Membership::Smart { criteria, cached } => {
                // Eternal-native smart playlists round-trip through a separate
                // JSON key; imported iTunes blobs are never rewritten.
                if criteria.imported.is_none() {
                    if let Ok(encoded) = serde_json::to_string(criteria) {
                        record.insert("Eternal Smart Criteria".into(), Value::String(encoded));
                    }
                }
                // The cached resolution is iTunes' to rewrite from its own
                // criteria. All this does is drop ids that no longer exist, so
                // the file cannot name a track it does not contain.
                if let Some(Value::Array(existing)) = record.get_mut("Playlist Items") {
                    existing.retain(|item| match item_id(item) {
                        Some(id) => library.tracks.contains_key(&TrackId(id)),
                        None => true,
                    });
                }
                if record.contains_key("Eternal Smart Criteria")
                    && record.contains_key("Playlist Items")
                {
                    record.insert("Playlist Items".into(), items_value(cached));
                }
            }
        }
    }
    // Playlists created by a paired client exist only in the model. Add their
    // records without touching the playlists the file already carried.
    for playlist in library.playlists.values() {
        if existing_ids.contains(&playlist.playlist_id.0) {
            continue;
        }
        let mut record = Dictionary::new();
        match &playlist.membership {
            Membership::Explicit(items) => {
                record.insert("Name".into(), Value::String(playlist.name.clone()));
                record.insert(
                    "Playlist ID".into(),
                    Value::Integer(plist::Integer::from(playlist.playlist_id.0)),
                );
                record.insert(
                    "Playlist Persistent ID".into(),
                    Value::String(format!(
                        "{:016X}",
                        playlist.persistent_id.unwrap_or(playlist.playlist_id.0)
                    )),
                );
                record.insert("Visible".into(), Value::Boolean(playlist.visible));
                if playlist.pinned {
                    record.insert("Eternal Pinned".into(), Value::Boolean(true));
                }
                record.insert("Playlist Items".into(), items_value(items));
            }
            Membership::Smart { criteria, cached } => {
                // Imported smart playlists carry opaque iTunes blobs; do not
                // synthesize those for new Eternal playlists.
                if criteria.imported.is_some() {
                    continue;
                }
                let Ok(encoded) = serde_json::to_string(criteria) else {
                    continue;
                };
                record.insert("Name".into(), Value::String(playlist.name.clone()));
                record.insert(
                    "Playlist ID".into(),
                    Value::Integer(plist::Integer::from(playlist.playlist_id.0)),
                );
                record.insert(
                    "Playlist Persistent ID".into(),
                    Value::String(format!(
                        "{:016X}",
                        playlist.persistent_id.unwrap_or(playlist.playlist_id.0)
                    )),
                );
                record.insert("Visible".into(), Value::Boolean(playlist.visible));
                if playlist.pinned {
                    record.insert("Eternal Pinned".into(), Value::Boolean(true));
                }
                record.insert("Eternal Smart Criteria".into(), Value::String(encoded));
                record.insert("Playlist Items".into(), items_value(cached));
            }
        }
        playlists.push(Value::Dictionary(record));
        existing_ids.insert(playlist.playlist_id.0);
    }
}

fn items_value(items: &[TrackId]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|id| {
                let mut entry = Dictionary::new();
                entry.insert("Track ID".into(), Value::Integer(int(id.0)));
                Value::Dictionary(entry)
            })
            .collect(),
    )
}

fn item_id(item: &Value) -> Option<u64> {
    match item {
        Value::Dictionary(dict) => dict.get("Track ID").and_then(as_u64),
        other => as_u64(other),
    }
}

fn set_optional_string(record: &mut Dictionary, key: &str, value: &Option<String>) {
    if let Some(value) = value {
        set_string(record, key, Some(value));
    }
}

fn set_string(record: &mut Dictionary, key: &str, value: Option<&str>) {
    if let Some(value) = value {
        record.insert(key.into(), Value::String(value.to_owned()));
    }
}

fn set_integer(record: &mut Dictionary, key: &str, value: Option<u64>) {
    if let Some(value) = value {
        record.insert(key.into(), Value::Integer(int(value)));
    }
}

/// A field whose XML integer may be negative (`Year` is the only one today).
fn set_signed(record: &mut Dictionary, key: &str, value: Option<i64>) {
    if let Some(value) = value {
        record.insert(key.into(), Value::Integer(plist::Integer::from(value)));
    }
}

/// Write a date as a `<date>`, keeping the string form when it does not parse.
///
/// The XML stores these as dates, not strings, and a reader that treats the
/// distinction as meaningful would otherwise see a type change on every save.
fn set_optional_date(record: &mut Dictionary, key: &str, value: &Option<String>) {
    let Some(value) = value else { return };
    let stored = plist::Date::from_xml_format(value)
        .map(Value::Date)
        .unwrap_or_else(|_| Value::String(value.clone()));
    record.insert(key.into(), stored);
}

fn int(value: u64) -> plist::Integer {
    plist::Integer::from(i64::try_from(value).unwrap_or(i64::MAX))
}

fn music_folder_url(folder: &Path) -> String {
    let text = folder.to_string_lossy();
    let with_separator = if text.ends_with(['/', '\\']) {
        text.into_owned()
    } else {
        format!("{text}/")
    };
    location_url(&with_separator)
}

/// A `Location` as iTunes writes it: a `file://localhost/` URL with the path
/// percent-encoded.
///
/// The model holds the file's own path for a file added in this session, and the
/// original URL for one that came out of the XML. Both are written back in the
/// URL form, which is the only form the original reads.
pub fn location_url(path: &str) -> String {
    if path.starts_with("file:") {
        return path.to_owned();
    }
    let normalized = path.replace('\\', "/");
    let normalized = normalized
        .strip_prefix('/')
        .unwrap_or(&normalized)
        .to_owned();
    let mut encoded = String::with_capacity(normalized.len() + 16);
    for byte in normalized.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    format!("file://localhost/{encoded}")
}

fn as_u64(value: &Value) -> Option<u64> {
    value.as_unsigned_integer().or_else(|| {
        value
            .as_signed_integer()
            .and_then(|n| u64::try_from(n).ok())
    })
}

/// A file-name-safe stamp, in the same shape the XML writes its dates.
fn stamp() -> String {
    crate::plist::xml_timestamp(SystemTime::now()).replace(':', "-")
}

#[cfg(test)]
mod tests {
    use super::update_track;
    use crate::model::{Track, TrackId};
    use plist::{Dictionary, Value};

    #[test]
    fn explicit_flag_is_written_only_when_known() {
        let mut unknown = Dictionary::new();
        update_track(
            &mut unknown,
            &Track {
                track_id: TrackId(1),
                ..Default::default()
            },
        );
        assert!(!unknown.contains_key("Explicit"));

        let mut explicit = Dictionary::new();
        update_track(
            &mut explicit,
            &Track {
                track_id: TrackId(2),
                explicit: Some(true),
                ..Default::default()
            },
        );
        assert_eq!(explicit.get("Explicit"), Some(&Value::Boolean(true)));

        let mut clean = Dictionary::new();
        update_track(
            &mut clean,
            &Track {
                track_id: TrackId(3),
                explicit: Some(false),
                ..Default::default()
            },
        );
        assert_eq!(clean.get("Explicit"), Some(&Value::Boolean(false)));
    }
}
