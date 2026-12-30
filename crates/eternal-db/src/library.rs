//! Shadow library store for the XML-to-SQLite migration.
//!
//! This is the first durable `LibraryStore` slice described by ADR 0003. The
//! XML remains authoritative until parity and write-path acceptance pass, but
//! this store keeps normalized hot columns plus a lossless source record so the
//! migration can be compared and replayed without silently dropping fields.

use anyhow::{Context, Result};
use eternal_core::{Library, Membership, Playlist, PlaylistId, Track, TrackId};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};

pub const LIBRARY_SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub tracks: usize,
    pub playlists: usize,
    pub playlist_items: usize,
    pub schema_version: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParityReport {
    pub expected_tracks: usize,
    pub stored_tracks: usize,
    pub expected_playlists: usize,
    pub stored_playlists: usize,
    pub mismatched_tracks: Vec<TrackId>,
    pub mismatched_playlists: Vec<PlaylistId>,
}

impl ParityReport {
    pub fn is_clean(&self) -> bool {
        self.expected_tracks == self.stored_tracks
            && self.expected_playlists == self.stored_playlists
            && self.mismatched_tracks.is_empty()
            && self.mismatched_playlists.is_empty()
    }
}

pub struct LibraryStore {
    conn: Connection,
}

impl LibraryStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("creating library database directory {}", parent.display())
            })?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("opening library database {}", path.display()))?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        let mut store = Self { conn };
        store.ensure_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let mut store = Self { conn };
        store.ensure_schema()?;
        Ok(store)
    }

    fn ensure_schema(&mut self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS library_meta (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                revision INTEGER NOT NULL,
                library_persistent_id INTEGER,
                music_folder TEXT
            );
            CREATE TABLE IF NOT EXISTS tracks (
                track_id INTEGER PRIMARY KEY,
                persistent_id INTEGER,
                name TEXT,
                artist TEXT,
                album TEXT,
                album_artist TEXT,
                genre TEXT,
                track_number INTEGER,
                disc_number INTEGER,
                year INTEGER,
                duration_ms INTEGER,
                size_bytes INTEGER,
                bit_depth INTEGER,
                channels INTEGER,
                path TEXT,
                play_count INTEGER,
                rating INTEGER,
                artwork_count INTEGER,
                media_json TEXT NOT NULL,
                source_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS tracks_artist ON tracks(artist, album_artist);
            CREATE INDEX IF NOT EXISTS tracks_album ON tracks(album, disc_number, track_number);
            CREATE INDEX IF NOT EXISTS tracks_path ON tracks(path);

            CREATE TABLE IF NOT EXISTS playlists (
                playlist_id INTEGER PRIMARY KEY,
                persistent_id INTEGER,
                name TEXT NOT NULL,
                visible INTEGER NOT NULL,
                distinguished_kind INTEGER,
                membership_kind TEXT NOT NULL,
                source_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS playlist_items (
                playlist_id INTEGER NOT NULL REFERENCES playlists(playlist_id) ON DELETE CASCADE,
                position INTEGER NOT NULL,
                track_id INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, position)
            );
            CREATE INDEX IF NOT EXISTS playlist_items_track ON playlist_items(track_id);
            "#,
        )?;
        self.conn
            .pragma_update(None, "user_version", LIBRARY_SCHEMA_VERSION)?;
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?)
    }

    /// Replace the shadow database from a complete in-memory library in one
    /// transaction. Interrupting the import leaves the previous shadow usable.
    pub fn import_library(&mut self, library: &Library) -> Result<ImportReport> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM playlist_items", [])?;
        tx.execute("DELETE FROM playlists", [])?;
        tx.execute("DELETE FROM tracks", [])?;
        tx.execute("DELETE FROM library_meta", [])?;
        let revision = i64::try_from(library.revision)
            .context("library revision exceeds the SQLite integer range")?;
        let persistent_id = library
            .library_persistent_id
            .map(|value| {
                i64::try_from(value).context("library persistent ID exceeds the SQLite integer range")
            })
            .transpose()?;
        tx.execute(
            "INSERT INTO library_meta (id, revision, library_persistent_id, music_folder) VALUES (1, ?, ?, ?)",
            params![revision, persistent_id, library.music_folder],
        )?;

        let mut playlist_items = 0usize;
        for track in library.tracks.values() {
            let media_json = serde_json::to_string(&track.media)?;
            let source_json = serde_json::to_string(track)?;
            let duration_ms = track
                .duration_ms
                .map(|value| {
                    i64::try_from(value).context("track duration exceeds the SQLite integer range")
                })
                .transpose()?;
            let size_bytes = track
                .size_bytes
                .map(|value| {
                    i64::try_from(value).context("track size exceeds the SQLite integer range")
                })
                .transpose()?;
            tx.execute(
                "INSERT INTO tracks (
                    track_id, persistent_id, name, artist, album, album_artist, genre,
                    track_number, disc_number, year, duration_ms, size_bytes, bit_depth,
                    channels, path, play_count, rating, artwork_count, media_json, source_json
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    track.track_id.0 as i64,
                    track.persistent_id.map(|id| id.0 as i64),
                    track.name,
                    track.artist,
                    track.album,
                    track.album_artist,
                    track.genre,
                    track.track_number,
                    track.disc_number,
                    track.year,
                    duration_ms,
                    size_bytes,
                    track.bit_depth,
                    track.channels,
                    track.path,
                    track.play_count,
                    track.rating,
                    track.artwork_count,
                    media_json,
                    source_json,
                ],
            )?;
        }

        for playlist in library.playlists.values() {
            let source_json = serde_json::to_string(playlist)?;
            let (kind, items) = match &playlist.membership {
                Membership::Explicit(items) => ("explicit", Some(items.as_slice())),
                Membership::Smart { .. } => ("smart", None),
            };
            tx.execute(
                "INSERT INTO playlists (
                    playlist_id, persistent_id, name, visible, distinguished_kind,
                    membership_kind, source_json
                ) VALUES (?, ?, ?, ?, ?, ?, ?)",
                params![
                    playlist.playlist_id.0 as i64,
                    playlist.persistent_id.map(|id| id as i64),
                    playlist.name,
                    playlist.visible as i32,
                    playlist.distinguished_kind,
                    kind,
                    source_json,
                ],
            )?;
            if let Some(items) = items {
                for (position, track_id) in items.iter().enumerate() {
                    tx.execute(
                        "INSERT INTO playlist_items (playlist_id, position, track_id) VALUES (?, ?, ?)",
                        params![playlist.playlist_id.0 as i64, position as i64, track_id.0 as i64],
                    )?;
                    playlist_items += 1;
                }
            }
        }

        tx.commit()?;
        Ok(ImportReport {
            tracks: library.tracks.len(),
            playlists: library.playlists.len(),
            playlist_items,
            schema_version: LIBRARY_SCHEMA_VERSION,
        })
    }

    pub fn load_library(&self) -> Result<Library> {
        let mut library = Library::default();
        let (revision, persistent_id, music_folder) = self.conn.query_row(
            "SELECT revision, library_persistent_id, music_folder FROM library_meta WHERE id = 1",
            [],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )?;
        library.revision = u64::try_from(revision)
            .context("stored library revision is negative or invalid")?;
        library.library_persistent_id = persistent_id
            .map(|value| {
                u64::try_from(value)
                    .context("stored library persistent ID is negative or invalid")
            })
            .transpose()?;
        library.music_folder = music_folder;

        let mut statement = self
            .conn
            .prepare("SELECT source_json, media_json FROM tracks ORDER BY track_id")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })?;
        for row in rows {
            let (source_json, media_json) = row?;
            let mut track: Track = serde_json::from_str(&source_json)?;
            if track.explicit.is_none() {
                if let Some(media_json) = media_json {
                    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&media_json) {
                        if let Some(explicit) = value.get("explicit").and_then(|v| v.as_bool()) {
                            track.explicit = Some(explicit);
                        }
                    }
                }
            }
            library.tracks.insert(track.track_id, track);
        }

        let mut statement = self
            .conn
            .prepare("SELECT source_json FROM playlists ORDER BY playlist_id")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            let playlist: Playlist = serde_json::from_str(&row?)?;
            library.playlists.insert(playlist.playlist_id, playlist);
        }
        Ok(library)
    }

    pub fn compare(&self, expected: &Library) -> Result<ParityReport> {
        let stored = self.load_library()?;
        let mut mismatched_tracks = Vec::new();
        for (id, expected_track) in &expected.tracks {
            match stored.tracks.get(id) {
                Some(stored_track)
                    if serde_json::to_vec(expected_track)? == serde_json::to_vec(stored_track)? => {
                }
                _ => mismatched_tracks.push(*id),
            }
        }
        let mut mismatched_playlists = Vec::new();
        for (id, expected_playlist) in &expected.playlists {
            match stored.playlists.get(id) {
                Some(stored_playlist)
                    if serde_json::to_vec(expected_playlist)?
                        == serde_json::to_vec(stored_playlist)? => {}
                _ => mismatched_playlists.push(*id),
            }
        }
        Ok(ParityReport {
            expected_tracks: expected.tracks.len(),
            stored_tracks: stored.tracks.len(),
            expected_playlists: expected.playlists.len(),
            stored_playlists: stored.playlists.len(),
            mismatched_tracks,
            mismatched_playlists,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eternal_core::{Membership, Playlist, PlaylistId, Track, TrackId};

    fn fixture() -> Library {
        let mut library = Library::new();
        library.revision = 12;
        library.library_persistent_id = Some(7);
        library.music_folder = Some("C:/Example/Music".into());
        library.add_track(Track {
            track_id: TrackId(10),
            persistent_id: Some(eternal_core::PersistentId(44)),
            name: Some("Adidas".into()),
            artist: Some("DJ Blyatman".into()),
            album: Some("Konnichiwa".into()),
            album_artist: Some("DJ Blyatman".into()),
            year: Some(2025),
            duration_ms: Some(168_400),
            bit_depth: Some(24),
            channels: Some(2),
            play_count: Some(4),
            rating: Some(80),
            rating_updated_at: Some(1_700_000_000_123),
            path: Some("C:/Example/Music/Adidas.flac".into()),
            ..Default::default()
        });
        library.add_track(Track {
            track_id: TrackId(11),
            name: Some("Second".into()),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            ..Default::default()
        });
        library.add_playlist(Playlist {
            playlist_id: PlaylistId(3),
            persistent_id: Some(99),
            name: "Favourites".into(),
            visible: true,
            distinguished_kind: None,
            pinned: false,
            membership: Membership::Explicit(vec![TrackId(10), TrackId(11)]),
        });
        library
    }

    #[test]
    fn shadow_import_round_trips_tracks_playlists_and_counters() {
        let source = fixture();
        let mut store = LibraryStore::open_in_memory().unwrap();
        let report = store.import_library(&source).unwrap();
        assert_eq!(report.tracks, 2);
        assert_eq!(report.playlists, 1);
        assert_eq!(report.playlist_items, 2);
        let loaded = store.load_library().unwrap();
        assert_eq!(loaded.tracks.len(), 2);
        assert_eq!(loaded.tracks[&TrackId(10)].play_count, Some(4));
        assert_eq!(loaded.tracks[&TrackId(10)].rating, Some(80));
        assert_eq!(
            loaded.tracks[&TrackId(10)].rating_updated_at,
            Some(1_700_000_000_123)
        );
        assert_eq!(loaded.playlists.len(), 1);
        let parity = store.compare(&source).unwrap();
        assert!(parity.is_clean(), "{parity:?}");
    }
}
