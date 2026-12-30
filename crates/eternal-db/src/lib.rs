//! Private EternalDB knowledge and listening stores.
//!
//! The two stores are deliberately separate SQLite files. They are linked by
//! stable Eternal IDs and metadata snapshots, not by merging personal history
//! into the shared knowledge catalogue. This crate owns schema and storage; a
//! later local data service owns cross-store query contracts.

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub mod knowledge;
pub mod library;
pub mod listening_report;

pub const KNOWLEDGE_SCHEMA_VERSION: i64 = 2;
pub const LISTENING_SCHEMA_VERSION: i64 = 2;

/// A UUIDv7 for a new Eternal entity, session, event or snapshot.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// The two database paths. The caller chooses the per-user data root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorePaths {
    pub knowledge: PathBuf,
    pub listening: PathBuf,
}

impl StorePaths {
    /// The documented local layout:
    /// `<root>/eternaldb/knowledge.sqlite`
    /// `<root>/eternal-listening/listening.sqlite`
    pub fn under(root: &Path) -> Self {
        Self {
            knowledge: root.join("eternaldb").join("knowledge.sqlite"),
            listening: root.join("eternal-listening").join("listening.sqlite"),
        }
    }
}

/// One frozen display fact for a listening event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetadataSnapshot {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: Option<String>,
    pub duration_ms: Option<u64>,
    pub recording_id: Option<String>,
    pub source_state: String,
    #[serde(default)]
    pub track_year: Option<i32>,
    #[serde(default)]
    pub track_number: Option<u32>,
    #[serde(default)]
    pub disc_number: Option<u32>,
    #[serde(default)]
    pub compilation: Option<bool>,
    #[serde(default)]
    pub explicit: Option<bool>,
    #[serde(default)]
    pub artist_credits_json: Option<String>,
    #[serde(default)]
    pub source_detail: Option<String>,
    #[serde(default)]
    pub app_version: Option<String>,
    #[serde(default)]
    pub capture_schema_version: Option<i64>,
}

/// One canonical qualifying listen. `event_id` is generated once and retries
/// are idempotent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListenEvent {
    pub event_id: String,
    pub playback_session_id: Option<String>,
    pub device_id: String,
    pub library_id: String,
    pub library_entry_id: Option<String>,
    pub recording_id: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub audible_ms: u64,
    pub duration_ms: Option<u64>,
    pub qualification_rule_version: String,
    pub qualification_state: String,
    pub end_reason: String,
    pub source_kind: String,
    pub privacy_scope: String,
    pub metadata_snapshot_id: Option<String>,
    #[serde(default = "default_platform")]
    pub platform: String,
    #[serde(default)]
    pub local_offset_minutes: Option<i32>,
    #[serde(default)]
    pub source_detail: Option<String>,
    #[serde(default)]
    pub app_version: Option<String>,
}

/// One playback attempt. A session may not qualify as a listen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackSession {
    pub playback_session_id: String,
    pub device_id: String,
    pub library_id: String,
    pub library_entry_id: Option<String>,
    pub recording_id: Option<String>,
    pub file_id: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub local_offset_minutes: Option<i32>,
    pub duration_ms: Option<u64>,
    pub position_start_ms: Option<u64>,
    pub position_end_ms: Option<u64>,
    pub audible_ms: u64,
    pub source_kind: String,
    pub end_reason: String,
    pub qualification_rule_version: String,
    pub qualification_state: String,
    pub privacy_scope: String,
    pub metadata_snapshot_id: Option<String>,
    #[serde(default = "default_platform")]
    pub platform: String,
    #[serde(default)]
    pub source_detail: Option<String>,
    #[serde(default)]
    pub app_version: Option<String>,
}

fn default_platform() -> String {
    "unknown".to_owned()
}

/// A private knowledge entity. The full claims/relationships model lands in
/// later migrations; this is the stable identity row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnowledgeEntity {
    pub entity_uuid: String,
    pub kind: String,
    pub display_name: String,
    pub sort_name: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub state: String,
}

/// One track's contribution to a private listening summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackStat {
    pub recording_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: Option<String>,
    pub plays: u64,
    pub audible_ms: u64,
}

/// One artist, album or genre aggregate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameStat {
    pub name: String,
    pub plays: u64,
    pub audible_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlatformStat {
    pub platform: String,
    pub plays: u64,
    pub audible_ms: u64,
}

/// A period summary over qualifying local listen events. Imported play counts
/// are deliberately absent: they are baselines, not dated events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeningSummary {
    pub start: String,
    pub end: String,
    pub total_plays: u64,
    pub total_audible_ms: u64,
    pub unresolved_events: u64,
    pub unknown_genre_events: u64,
    pub top_tracks: Vec<TrackStat>,
    pub top_artists: Vec<NameStat>,
    pub top_albums: Vec<NameStat>,
    pub top_genres: Vec<NameStat>,
    #[serde(default)]
    pub platforms: Vec<PlatformStat>,
}

pub struct EternalStores {
    knowledge: Mutex<Connection>,
    listening: Mutex<Connection>,
    paths: StorePaths,
}

impl EternalStores {
    pub fn open(paths: StorePaths) -> Result<Self> {
        if let Some(parent) = paths.knowledge.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        if let Some(parent) = paths.listening.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let knowledge = open_connection(&paths.knowledge)?;
        let listening = open_connection(&paths.listening)?;
        migrate(
            &knowledge,
            "knowledge",
            KNOWLEDGE_SCHEMA_VERSION,
            KNOWLEDGE_SCHEMA,
        )?;
        migrate(
            &listening,
            "listening",
            LISTENING_SCHEMA_VERSION,
            LISTENING_SCHEMA,
        )?;
        Ok(Self {
            knowledge: Mutex::new(knowledge),
            listening: Mutex::new(listening),
            paths,
        })
    }

    pub fn paths(&self) -> &StorePaths {
        &self.paths
    }

    pub fn put_entity(&self, entity: &KnowledgeEntity) -> Result<()> {
        let connection = self.knowledge.lock().unwrap();
        connection.execute(
            "INSERT INTO entities
             (entity_uuid, kind, display_name, sort_name, created_at, updated_at, state)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(entity_uuid) DO UPDATE SET
               kind = excluded.kind,
               display_name = excluded.display_name,
               sort_name = excluded.sort_name,
               updated_at = excluded.updated_at,
               state = excluded.state",
            params![
                entity.entity_uuid,
                entity.kind,
                entity.display_name,
                entity.sort_name,
                entity.created_at,
                entity.updated_at,
                entity.state,
            ],
        )?;
        Ok(())
    }

    pub fn entity_count(&self) -> Result<u64> {
        let connection = self.knowledge.lock().unwrap();
        let count: i64 =
            connection.query_row("SELECT COUNT(*) FROM entities", [], |row| row.get(0))?;
        Ok(count as u64)
    }

    pub fn put_metadata_snapshot(&self, snapshot: &MetadataSnapshot) -> Result<()> {
        let connection = self.listening.lock().unwrap();
        connection.execute(
            "INSERT INTO metadata_snapshots
             (metadata_snapshot_id, title, artist, album, album_artist, genre,
              duration_ms, recording_id, source_state, track_year, track_number,
              disc_number, compilation, explicit, artist_credits_json, source_detail,
              app_version, capture_schema_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
             ON CONFLICT(metadata_snapshot_id) DO NOTHING",
            params![
                snapshot.id,
                snapshot.title,
                snapshot.artist,
                snapshot.album,
                snapshot.album_artist,
                snapshot.genre,
                snapshot.duration_ms.map(|value| value as i64),
                snapshot.recording_id,
                snapshot.source_state,
                snapshot.track_year,
                snapshot.track_number.map(|value| value as i64),
                snapshot.disc_number.map(|value| value as i64),
                snapshot.compilation.map(|value| if value { 1i64 } else { 0i64 }),
                snapshot.explicit.map(|value| if value { 1i64 } else { 0i64 }),
                snapshot.artist_credits_json,
                snapshot.source_detail,
                snapshot.app_version,
                snapshot.capture_schema_version,
            ],
        )?;
        Ok(())
    }

    /// Returns true when this call inserted the event, false when the same
    /// `event_id` was already present.
    pub fn insert_listen_event(&self, event: &ListenEvent) -> Result<bool> {
        let connection = self.listening.lock().unwrap();
        let changed = connection.execute(
            "INSERT OR IGNORE INTO listen_events
             (event_id, playback_session_id, device_id, library_id,
              library_entry_id, recording_id, started_at, ended_at, audible_ms,
              duration_ms, qualification_rule_version, qualification_state,
              end_reason, source_kind, privacy_scope, metadata_snapshot_id,
              platform, local_offset_minutes, source_detail, app_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
            params![
                event.event_id,
                event.playback_session_id,
                event.device_id,
                event.library_id,
                event.library_entry_id,
                event.recording_id,
                event.started_at,
                event.ended_at,
                event.audible_ms as i64,
                event.duration_ms.map(|value| value as i64),
                event.qualification_rule_version,
                event.qualification_state,
                event.end_reason,
                event.source_kind,
                event.privacy_scope,
                event.metadata_snapshot_id,
                event.platform,
                event.local_offset_minutes,
                event.source_detail,
                event.app_version,
            ],
        )?;
        Ok(changed == 1)
    }

    pub fn insert_playback_session(&self, session: &PlaybackSession) -> Result<bool> {
        let connection = self.listening.lock().unwrap();
        let changed = connection.execute(
            "INSERT OR IGNORE INTO playback_sessions
             (playback_session_id, device_id, library_id, library_entry_id,
              recording_id, file_id, started_at, ended_at, local_offset_minutes,
              duration_ms, position_start_ms, position_end_ms, audible_ms,
              source_kind, end_reason, qualification_rule_version,
              qualification_state, privacy_scope, metadata_snapshot_id,
              platform, source_detail, app_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                     ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
            params![
                session.playback_session_id,
                session.device_id,
                session.library_id,
                session.library_entry_id,
                session.recording_id,
                session.file_id,
                session.started_at,
                session.ended_at,
                session.local_offset_minutes,
                session.duration_ms.map(|value| value as i64),
                session.position_start_ms.map(|value| value as i64),
                session.position_end_ms.map(|value| value as i64),
                session.audible_ms as i64,
                session.source_kind,
                session.end_reason,
                session.qualification_rule_version,
                session.qualification_state,
                session.privacy_scope,
                session.metadata_snapshot_id,
                session.platform,
                session.source_detail,
                session.app_version,
            ],
        )?;
        Ok(changed == 1)
    }

    /// Close a session that was inserted when playback began. The session row
    /// remains even when the play did not qualify.
    pub fn finish_playback_session(
        &self,
        playback_session_id: &str,
        ended_at: &str,
        position_end_ms: Option<u64>,
        audible_ms: u64,
        end_reason: &str,
        qualification_state: &str,
    ) -> Result<()> {
        let connection = self.listening.lock().unwrap();
        connection.execute(
            "UPDATE playback_sessions SET
               ended_at = ?2,
               position_end_ms = ?3,
               audible_ms = ?4,
               end_reason = ?5,
               qualification_state = ?6
             WHERE playback_session_id = ?1",
            params![
                playback_session_id,
                ended_at,
                position_end_ms.map(|value| value as i64),
                audible_ms as i64,
                end_reason,
                qualification_state,
            ],
        )?;
        Ok(())
    }

    /// Read one playback session by its client-visible identity. Legacy rows
    /// and paired-client retries may not have one.
    pub fn playback_session(&self, playback_session_id: &str) -> Result<Option<PlaybackSession>> {
        let connection = self.listening.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT playback_session_id, device_id, library_id, library_entry_id, recording_id, file_id,
                    started_at, ended_at, local_offset_minutes, duration_ms, position_start_ms, position_end_ms,
                    audible_ms, source_kind, end_reason, qualification_rule_version, qualification_state,
                    privacy_scope, metadata_snapshot_id, platform, source_detail, app_version
             FROM playback_sessions WHERE playback_session_id = ?1",
        )?;
        let mut rows = statement.query_map([playback_session_id], |row| {
            Ok(PlaybackSession {
                playback_session_id: row.get(0)?,
                device_id: row.get(1)?,
                library_id: row.get(2)?,
                library_entry_id: row.get(3)?,
                recording_id: row.get(4)?,
                file_id: row.get(5)?,
                started_at: row.get(6)?,
                ended_at: row.get(7)?,
                local_offset_minutes: row.get(8)?,
                duration_ms: row.get::<_, Option<i64>>(9)?.map(|v| v.max(0) as u64),
                position_start_ms: row.get::<_, Option<i64>>(10)?.map(|v| v.max(0) as u64),
                position_end_ms: row.get::<_, Option<i64>>(11)?.map(|v| v.max(0) as u64),
                audible_ms: row.get::<_, i64>(12)?.max(0) as u64,
                source_kind: row.get(13)?,
                end_reason: row.get(14)?,
                qualification_rule_version: row.get(15)?,
                qualification_state: row.get(16)?,
                privacy_scope: row.get(17)?,
                metadata_snapshot_id: row.get(18)?,
                platform: row
                    .get::<_, Option<String>>(19)?
                    .unwrap_or_else(default_platform),
                source_detail: row.get(20)?,
                app_version: row.get(21)?,
            })
        })?;
        Ok(rows.next().transpose()?)
    }

    /// Sessions left open by a crash or forced exit. The caller decides whether
    /// they qualify as interrupted listens.
    pub fn open_playback_sessions(&self) -> Result<Vec<PlaybackSession>> {
        let connection = self.listening.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT playback_session_id, device_id, library_id, library_entry_id, recording_id, file_id,
                    started_at, ended_at, local_offset_minutes, duration_ms, position_start_ms, position_end_ms,
                    audible_ms, source_kind, end_reason, qualification_rule_version, qualification_state,
                    privacy_scope, metadata_snapshot_id, platform, source_detail, app_version
             FROM playback_sessions WHERE ended_at IS NULL ORDER BY started_at",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(PlaybackSession {
                playback_session_id: row.get(0)?,
                device_id: row.get(1)?,
                library_id: row.get(2)?,
                library_entry_id: row.get(3)?,
                recording_id: row.get(4)?,
                file_id: row.get(5)?,
                started_at: row.get(6)?,
                ended_at: row.get(7)?,
                local_offset_minutes: row.get(8)?,
                duration_ms: row.get::<_, Option<i64>>(9)?.map(|v| v.max(0) as u64),
                position_start_ms: row.get::<_, Option<i64>>(10)?.map(|v| v.max(0) as u64),
                position_end_ms: row.get::<_, Option<i64>>(11)?.map(|v| v.max(0) as u64),
                audible_ms: row.get::<_, i64>(12)?.max(0) as u64,
                source_kind: row.get(13)?,
                end_reason: row.get(14)?,
                qualification_rule_version: row.get(15)?,
                qualification_state: row.get(16)?,
                privacy_scope: row.get(17)?,
                metadata_snapshot_id: row.get(18)?,
                platform: row
                    .get::<_, Option<String>>(19)?
                    .unwrap_or_else(default_platform),
                source_detail: row.get(20)?,
                app_version: row.get(21)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn listen_event_count(&self) -> Result<u64> {
        let connection = self.listening.lock().unwrap();
        let count: i64 =
            connection.query_row("SELECT COUNT(*) FROM listen_events", [], |row| row.get(0))?;
        Ok(count as u64)
    }

    /// Qualified event counts per library entry inside the trailing `days`
    /// window, aggregated across every platform that synced listens here.
    pub fn recent_entry_listen_counts(&self, days: u32) -> Result<Vec<(String, u64)>> {
        let connection = self.listening.lock().unwrap();
        let modifier = format!("-{} days", days.clamp(1, 3_650));
        let mut statement = connection.prepare(
            "SELECT library_entry_id, COUNT(*)
             FROM listen_events
             WHERE qualification_state = 'qualified'
               AND library_entry_id IS NOT NULL
               AND library_entry_id != ''
               AND started_at >= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?1)
             GROUP BY library_entry_id",
        )?;
        let rows = statement.query_map(params![modifier], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?.max(0) as u64,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Aggregate recent qualified listens without opening the live recorder's
    /// connections. Used by the sync host endpoint on the HTTP worker thread.
    pub fn recent_entry_listen_counts_at(
        paths: &StorePaths,
        days: u32,
    ) -> Result<Vec<(String, u64)>> {
        if !paths.listening.is_file() {
            return Ok(Vec::new());
        }
        let connection = Connection::open(&paths.listening)
            .with_context(|| format!("opening {}", paths.listening.display()))?;
        let modifier = format!("-{} days", days.clamp(1, 3_650));
        let mut statement = connection.prepare(
            "SELECT library_entry_id, COUNT(*)
             FROM listen_events
             WHERE qualification_state = 'qualified'
               AND library_entry_id IS NOT NULL
               AND library_entry_id != ''
               AND started_at >= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?1)
             GROUP BY library_entry_id",
        )?;
        let rows = statement.query_map(params![modifier], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?.max(0) as u64,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Summarize qualifying events in `[start, end)` using the event's frozen
    /// metadata snapshot. The caller supplies the timezone-adjusted UTC bounds
    /// and labels the range in the UI. Imported counters are not included.
    pub fn listening_summary(&self, start: &str, end: &str) -> Result<ListeningSummary> {
        #[derive(Default)]
        struct TrackAgg {
            recording_id: Option<String>,
            title: String,
            artist: String,
            album: String,
            genre: Option<String>,
            plays: u64,
            audible_ms: u64,
        }

        let connection = self.listening.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT e.event_id, e.recording_id, e.audible_ms,
                    e.metadata_snapshot_id, s.title, s.artist, s.album, s.genre,
                    e.library_id, e.library_entry_id, e.platform, e.source_kind
             FROM listen_events e
             LEFT JOIN metadata_snapshots s
               ON s.metadata_snapshot_id = e.metadata_snapshot_id
             WHERE e.started_at >= ?1 AND e.started_at < ?2
               AND e.qualification_state = 'qualified'
             ORDER BY e.started_at",
        )?;
        let rows = statement.query_map(params![start, end], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                row.get::<_, Option<String>>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, Option<String>>(11)?,
            ))
        })?;

        let mut total_plays = 0u64;
        let mut total_audible_ms = 0u64;
        let mut unresolved_events = 0u64;
        let mut unknown_genre_events = 0u64;
        let mut tracks: HashMap<String, TrackAgg> = HashMap::new();
        let mut artists: HashMap<String, NameStat> = HashMap::new();
        let mut albums: HashMap<String, NameStat> = HashMap::new();
        let mut genres: HashMap<String, NameStat> = HashMap::new();
        let mut platforms: HashMap<String, PlatformStat> = HashMap::new();

        for row in rows {
            let (
                event_id,
                recording_id,
                audible_ms,
                snapshot_id,
                title,
                artist,
                album,
                genre,
                library_id,
                library_entry_id,
                platform,
                _source_kind,
            ) = row?;
            let audible_ms = audible_ms.max(0) as u64;
            total_plays += 1;
            total_audible_ms = total_audible_ms.saturating_add(audible_ms);
            let platform_name = platform.unwrap_or_else(|| "unknown".to_owned());
            let p = platforms
                .entry(platform_name.clone())
                .or_insert_with(|| PlatformStat {
                    platform: platform_name,
                    plays: 0,
                    audible_ms: 0,
                });
            p.plays += 1;
            p.audible_ms = p.audible_ms.saturating_add(audible_ms);
            if recording_id.is_none() {
                unresolved_events += 1;
            }
            let key = recording_id
                .clone()
                .or_else(|| {
                    library_entry_id
                        .as_ref()
                        .map(|entry| format!("{library_id}\0{entry}"))
                })
                .or_else(|| snapshot_id.clone())
                .unwrap_or(event_id);
            let track = tracks.entry(key).or_default();
            track.recording_id = recording_id;
            track.title = title;
            track.artist = artist.clone();
            track.album = album.clone();
            track.genre = genre.clone();
            track.plays += 1;
            track.audible_ms = track.audible_ms.saturating_add(audible_ms);

            add_name(
                &mut artists,
                if artist.trim().is_empty() {
                    "Unknown artist"
                } else {
                    artist.trim()
                },
                audible_ms,
            );
            add_name(
                &mut albums,
                if album.trim().is_empty() {
                    "Unknown album"
                } else {
                    album.trim()
                },
                audible_ms,
            );
            let mut found_genre = false;
            if let Some(value) = genre {
                for part in value.split(';') {
                    let part = part.trim();
                    if !part.is_empty() {
                        add_name(&mut genres, part, audible_ms);
                        found_genre = true;
                    }
                }
            }
            if !found_genre {
                unknown_genre_events += 1;
            }
        }

        let mut top_tracks: Vec<TrackStat> = tracks
            .into_values()
            .map(|track| TrackStat {
                recording_id: track.recording_id,
                title: if track.title.trim().is_empty() {
                    "Unknown track".to_owned()
                } else {
                    track.title
                },
                artist: track.artist,
                album: track.album,
                genre: track.genre,
                plays: track.plays,
                audible_ms: track.audible_ms,
            })
            .collect();
        sort_tracks(&mut top_tracks);
        top_tracks.truncate(10);

        let mut top_artists = artists.into_values().collect::<Vec<_>>();
        sort_names(&mut top_artists);
        top_artists.truncate(10);
        let mut top_albums = albums.into_values().collect::<Vec<_>>();
        sort_names(&mut top_albums);
        top_albums.truncate(10);
        let mut top_genres = genres.into_values().collect::<Vec<_>>();
        sort_names(&mut top_genres);
        top_genres.truncate(10);

        let mut platforms = platforms.into_values().collect::<Vec<_>>();
        platforms.sort_by(|left, right| {
            right
                .plays
                .cmp(&left.plays)
                .then_with(|| right.audible_ms.cmp(&left.audible_ms))
                .then_with(|| left.platform.cmp(&right.platform))
        });

        Ok(ListeningSummary {
            start: start.to_owned(),
            end: end.to_owned(),
            total_plays,
            total_audible_ms,
            unresolved_events,
            unknown_genre_events,
            top_tracks,
            top_artists,
            top_albums,
            top_genres,
            platforms,
        })
    }

    pub fn listening_period_report(
        &self,
        period_kind: &str,
        period_key: &str,
        timezone: &str,
        local_offset_minutes: Option<i32>,
        start_utc: &str,
        end_utc: &str,
    ) -> Result<listening_report::ListeningPeriodReport> {
        let connection = self.listening.lock().unwrap();
        let cutoff = now_string();
        listening_report::build_period_report(
            &connection,
            period_kind,
            period_key,
            timezone,
            local_offset_minutes,
            start_utc,
            end_utc,
            &cutoff,
        )
    }

    pub fn year_review(
        &self,
        year: i32,
        timezone: &str,
        local_offset_minutes: Option<i32>,
    ) -> Result<listening_report::YearReviewSnapshot> {
        let start_utc = format!("{year:04}-01-01T00:00:00Z");
        let end_utc = format!("{:04}-01-01T00:00:00Z", year + 1);
        let cutoff = now_string();
        let report = {
            let connection = self.listening.lock().unwrap();
            listening_report::build_period_report(
                &connection,
                "year",
                &year.to_string(),
                timezone,
                local_offset_minutes,
                &start_utc,
                &end_utc,
                &cutoff,
            )?
        };
        let snapshot = listening_report::YearReviewSnapshot {
            year_review_id: new_id(),
            year,
            timezone: timezone.to_owned(),
            coverage_start: report.coverage.start.clone(),
            coverage_end: report.coverage.end.clone(),
            data_cutoff: cutoff.clone(),
            qualification_rule_versions: "1".to_owned(),
            generated_at: cutoff.clone(),
            schema_version: LISTENING_SCHEMA_VERSION,
            report,
        };
        let json = serde_json::to_string(&snapshot)?;
        let connection = self.listening.lock().unwrap();
        connection.execute(
            "INSERT INTO year_review_snapshots
             (year_review_id, year, timezone, coverage_start, coverage_end, data_cutoff,
              qualification_rule_versions, generated_at, schema_version, result_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                snapshot.year_review_id,
                snapshot.year,
                snapshot.timezone,
                snapshot.coverage_start,
                snapshot.coverage_end,
                snapshot.data_cutoff,
                snapshot.qualification_rule_versions,
                snapshot.generated_at,
                snapshot.schema_version as i64,
                json,
            ],
        )?;
        Ok(snapshot)
    }

    pub fn latest_year_review(
        &self,
        year: i32,
    ) -> Result<Option<listening_report::YearReviewSnapshot>> {
        let connection = self.listening.lock().unwrap();
        let json: Option<String> = connection
            .query_row(
                "SELECT result_json FROM year_review_snapshots WHERE year = ?1 ORDER BY generated_at DESC LIMIT 1",
                params![year],
                |row| row.get(0),
            )
            .optional()?;
        match json {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    /// Delete private listening data without touching knowledge or the XML
    /// library. This is a user-history operation, not a catalogue operation.
    pub fn clear_listening(&self) -> Result<()> {
        let mut connection = self.listening.lock().unwrap();
        let transaction = connection.transaction()?;
        for table in [
            "delivery_attempts",
            "delivery_targets",
            "year_review_snapshots",
            "library_count_baselines",
            "counter_high_water",
            "counter_imports",
            "sync_batches",
            "listen_events",
            "playback_sessions",
            "metadata_snapshots",
        ] {
            transaction.execute(&format!("DELETE FROM {table}"), [])?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn table_names(&self, knowledge: bool) -> Result<Vec<String>> {
        let connection = if knowledge {
            self.knowledge.lock().unwrap()
        } else {
            self.listening.lock().unwrap()
        };
        let mut statement = connection
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?;
        let names = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(names)
    }

    pub fn import_musicbrainz_artist_relations(
        &self,
        json_text: &str,
    ) -> Result<knowledge::ArtistRelationImportResult> {
        let connection = self.knowledge.lock().unwrap();
        knowledge::import_musicbrainz_relations_json(&connection, json_text)
    }

    pub fn list_artist_relations(
        &self,
        artist_name: &str,
        artist_mbid: Option<&str>,
    ) -> Result<Vec<knowledge::ArtistRelation>> {
        let connection = self.knowledge.lock().unwrap();
        knowledge::list_artist_relations(&connection, artist_name, artist_mbid)
    }

    pub fn list_all_artist_relations(&self) -> Result<Vec<knowledge::ArtistRelation>> {
        let connection = self.knowledge.lock().unwrap();
        knowledge::list_all_artist_relations(&connection)
    }

    pub fn schema_version(&self, knowledge: bool) -> Result<i64> {
        let connection = if knowledge {
            self.knowledge.lock().unwrap()
        } else {
            self.listening.lock().unwrap()
        };
        let version: Option<Option<i64>> = connection
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
                row.get::<_, Option<i64>>(0)
            })
            .optional()?;
        Ok(version.flatten().unwrap_or(0))
    }
}

fn add_name(names: &mut HashMap<String, NameStat>, name: &str, audible_ms: u64) {
    let entry = names.entry(name.to_owned()).or_insert_with(|| NameStat {
        name: name.to_owned(),
        plays: 0,
        audible_ms: 0,
    });
    entry.plays += 1;
    entry.audible_ms = entry.audible_ms.saturating_add(audible_ms);
}

fn sort_tracks(tracks: &mut [TrackStat]) {
    tracks.sort_by(|left, right| {
        right
            .plays
            .cmp(&left.plays)
            .then_with(|| right.audible_ms.cmp(&left.audible_ms))
            .then_with(|| left.title.cmp(&right.title))
    });
}

fn sort_names(names: &mut [NameStat]) {
    names.sort_by(|left, right| {
        right
            .plays
            .cmp(&left.plays)
            .then_with(|| right.audible_ms.cmp(&left.audible_ms))
            .then_with(|| left.name.cmp(&right.name))
    });
}

fn open_connection(path: &Path) -> Result<Connection> {
    let connection =
        Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(connection)
}

fn migrate(connection: &Connection, name: &str, version: i64, schema: &str) -> Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
           version INTEGER PRIMARY KEY,
           applied_at TEXT NOT NULL
         );",
    )?;
    let current = connection
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
            row.get::<_, Option<i64>>(0)
        })
        .optional()?
        .flatten()
        .unwrap_or(0);
    if current >= version {
        return Ok(());
    }

    // Fresh database: apply the full schema as the current version.
    if current == 0 {
        connection.execute_batch(schema)?;
        connection.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            params![version, now_string()],
        )?;
        let _ = name;
        return Ok(());
    }

    if name == "listening" {
        backup_listening_db(connection)?;
        if current < 2 {
            migrate_listening_v2(connection)?;
            record_migration(connection, 2)?;
        }
    } else if name == "knowledge" {
        if current < 2 {
            migrate_knowledge_v2(connection)?;
            record_migration(connection, 2)?;
        }
    } else {
        connection.execute_batch(schema)?;
        record_migration(connection, version)?;
        return Ok(());
    }

    let _ = schema;
    let _ = version;
    Ok(())
}

fn record_migration(connection: &Connection, version: i64) -> Result<()> {
    connection.execute(
        "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
        params![version, now_string()],
    )?;
    Ok(())
}

fn backup_listening_db(connection: &Connection) -> Result<()> {
    let path: String = connection
        .query_row("PRAGMA database_list('main')", [], |row| row.get(2))
        .unwrap_or_default();
    if path.is_empty() || path == ":memory:" {
        return Ok(());
    }
    let source = PathBuf::from(path);
    if !source.exists() {
        return Ok(());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backup = source.with_extension(format!("sqlite.v1-backup-{stamp}"));
    if backup.exists() {
        return Ok(());
    }
    std::fs::copy(&source, &backup)
        .with_context(|| format!("backing up listening db to {}", backup.display()))?;
    // Also copy WAL/SHM when present so the backup is usable.
    for suffix in ["-wal", "-shm"] {
        let wal = PathBuf::from(format!("{}{}", source.display(), suffix));
        if wal.exists() {
            let _ = std::fs::copy(
                &wal,
                PathBuf::from(format!("{}{}", backup.display(), suffix)),
            );
        }
    }
    Ok(())
}

fn migrate_listening_v2(connection: &Connection) -> Result<()> {
    let alters = [
        "ALTER TABLE metadata_snapshots ADD COLUMN track_year INTEGER",
        "ALTER TABLE metadata_snapshots ADD COLUMN track_number INTEGER",
        "ALTER TABLE metadata_snapshots ADD COLUMN disc_number INTEGER",
        "ALTER TABLE metadata_snapshots ADD COLUMN compilation INTEGER",
        "ALTER TABLE metadata_snapshots ADD COLUMN explicit INTEGER",
        "ALTER TABLE metadata_snapshots ADD COLUMN artist_credits_json TEXT",
        "ALTER TABLE metadata_snapshots ADD COLUMN source_detail TEXT",
        "ALTER TABLE metadata_snapshots ADD COLUMN app_version TEXT",
        "ALTER TABLE metadata_snapshots ADD COLUMN capture_schema_version INTEGER",
        "ALTER TABLE playback_sessions ADD COLUMN platform TEXT NOT NULL DEFAULT 'unknown'",
        "ALTER TABLE playback_sessions ADD COLUMN source_detail TEXT",
        "ALTER TABLE playback_sessions ADD COLUMN app_version TEXT",
        "ALTER TABLE listen_events ADD COLUMN platform TEXT NOT NULL DEFAULT 'unknown'",
        "ALTER TABLE listen_events ADD COLUMN local_offset_minutes INTEGER",
        "ALTER TABLE listen_events ADD COLUMN source_detail TEXT",
        "ALTER TABLE listen_events ADD COLUMN app_version TEXT",
    ];
    for sql in alters {
        match connection.execute(sql, []) {
            Ok(_) => {}
            Err(err) => {
                let msg = err.to_string().to_lowercase();
                if !msg.contains("duplicate column") {
                    return Err(err)
                        .with_context(|| format!("applying listening v2 migration: {sql}"));
                }
            }
        }
    }
    connection.execute_batch(
        "CREATE INDEX IF NOT EXISTS playback_sessions_platform ON playback_sessions(platform);
         CREATE INDEX IF NOT EXISTS listen_events_platform ON listen_events(platform);",
    )?;
    Ok(())
}

fn migrate_knowledge_v2(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS artist_relations (
           relation_id TEXT PRIMARY KEY,
           subject_name TEXT NOT NULL,
           subject_mbid TEXT,
           relation_kind TEXT NOT NULL,
           related_name TEXT NOT NULL,
           related_mbid TEXT,
           source TEXT NOT NULL,
           source_url TEXT,
           begin_date TEXT,
           end_date TEXT,
           ended INTEGER,
           attributes_json TEXT,
           confidence TEXT NOT NULL,
           fetched_at TEXT,
           verified_at TEXT,
           notes TEXT
         );
         CREATE INDEX IF NOT EXISTS artist_relations_subject ON artist_relations(subject_name, relation_kind);
         CREATE INDEX IF NOT EXISTS artist_relations_subject_mbid ON artist_relations(subject_mbid, relation_kind);
         CREATE INDEX IF NOT EXISTS artist_relations_related ON artist_relations(related_name, relation_kind);
         CREATE INDEX IF NOT EXISTS artist_relations_related_mbid ON artist_relations(related_mbid, relation_kind);",
    )?;
    Ok(())
}

pub(crate) fn now_string() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| format!("{}.{}Z", duration.as_secs(), duration.subsec_nanos()))
        .unwrap_or_else(|_| "0.0Z".to_owned())
}

const KNOWLEDGE_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS entities (
  entity_uuid TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  display_name TEXT NOT NULL,
  sort_name TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  state TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS entities_kind_name ON entities(kind, display_name);

CREATE TABLE IF NOT EXISTS external_ids (
  entity_uuid TEXT NOT NULL,
  namespace TEXT NOT NULL,
  value TEXT NOT NULL,
  source_record TEXT,
  retrieved_at TEXT,
  verification_state TEXT,
  PRIMARY KEY (entity_uuid, namespace, value)
);
CREATE INDEX IF NOT EXISTS external_ids_lookup ON external_ids(namespace, value);

CREATE TABLE IF NOT EXISTS claims (
  claim_id TEXT PRIMARY KEY,
  subject_uuid TEXT NOT NULL,
  property TEXT NOT NULL,
  raw_value TEXT,
  normalized_value TEXT,
  source TEXT NOT NULL,
  source_record TEXT,
  retrieved_at TEXT,
  license TEXT,
  evidence_type TEXT,
  verification_state TEXT,
  valid_from TEXT,
  valid_to TEXT
);
CREATE INDEX IF NOT EXISTS claims_subject_property ON claims(subject_uuid, property);

CREATE TABLE IF NOT EXISTS relationships (
  relationship_id TEXT PRIMARY KEY,
  from_uuid TEXT NOT NULL,
  to_uuid TEXT NOT NULL,
  kind TEXT NOT NULL,
  source TEXT,
  evidence TEXT,
  verification_state TEXT
);
CREATE INDEX IF NOT EXISTS relationships_from ON relationships(from_uuid, kind);
CREATE INDEX IF NOT EXISTS relationships_to ON relationships(to_uuid, kind);

CREATE TABLE IF NOT EXISTS assets (
  asset_id TEXT PRIMARY KEY,
  content_hash TEXT,
  mime TEXT,
  width INTEGER,
  height INTEGER,
  source TEXT,
  rights TEXT,
  attribution TEXT,
  user_selection INTEGER NOT NULL DEFAULT 0,
  retention_state TEXT
);

CREATE TABLE IF NOT EXISTS overrides (
  override_id TEXT PRIMARY KEY,
  subject_uuid TEXT,
  property TEXT,
  value TEXT,
  author TEXT,
  created_at TEXT,
  reason TEXT
);

CREATE TABLE IF NOT EXISTS library_links (
  library_id TEXT NOT NULL,
  library_entry_id TEXT,
  file_id TEXT,
  entity_uuid TEXT NOT NULL,
  link_kind TEXT NOT NULL,
  created_at TEXT,
  verified_at TEXT
);
CREATE INDEX IF NOT EXISTS library_links_entry ON library_links(library_id, library_entry_id);
CREATE INDEX IF NOT EXISTS library_links_entity ON library_links(entity_uuid);

CREATE TABLE IF NOT EXISTS lyric_references (
  lyric_reference_id TEXT PRIMARY KEY,
  recording_id TEXT,
  work_id TEXT,
  provider TEXT NOT NULL,
  provider_id TEXT,
  url TEXT,
  link_kind TEXT NOT NULL,
  language TEXT,
  sync_kind TEXT,
  rights_scope TEXT,
  last_verified_at TEXT
);
CREATE INDEX IF NOT EXISTS lyric_references_recording ON lyric_references(recording_id);

CREATE TABLE IF NOT EXISTS artist_relations (
  relation_id TEXT PRIMARY KEY,
  subject_name TEXT NOT NULL,
  subject_mbid TEXT,
  relation_kind TEXT NOT NULL,
  related_name TEXT NOT NULL,
  related_mbid TEXT,
  source TEXT NOT NULL,
  source_url TEXT,
  begin_date TEXT,
  end_date TEXT,
  ended INTEGER,
  attributes_json TEXT,
  confidence TEXT NOT NULL,
  fetched_at TEXT,
  verified_at TEXT,
  notes TEXT
);
CREATE INDEX IF NOT EXISTS artist_relations_subject ON artist_relations(subject_name, relation_kind);
CREATE INDEX IF NOT EXISTS artist_relations_subject_mbid ON artist_relations(subject_mbid, relation_kind);
CREATE INDEX IF NOT EXISTS artist_relations_related ON artist_relations(related_name, relation_kind);
CREATE INDEX IF NOT EXISTS artist_relations_related_mbid ON artist_relations(related_mbid, relation_kind);
"#;

const LISTENING_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS metadata_snapshots (
  metadata_snapshot_id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  artist TEXT NOT NULL,
  album TEXT NOT NULL,
  album_artist TEXT NOT NULL,
  genre TEXT,
  duration_ms INTEGER,
  recording_id TEXT,
  source_state TEXT NOT NULL,
  track_year INTEGER,
  track_number INTEGER,
  disc_number INTEGER,
  compilation INTEGER,
  explicit INTEGER,
  artist_credits_json TEXT,
  source_detail TEXT,
  app_version TEXT,
  capture_schema_version INTEGER
);

CREATE TABLE IF NOT EXISTS playback_sessions (
  playback_session_id TEXT PRIMARY KEY,
  device_id TEXT NOT NULL,
  library_id TEXT NOT NULL,
  library_entry_id TEXT,
  recording_id TEXT,
  file_id TEXT,
  started_at TEXT NOT NULL,
  ended_at TEXT,
  local_offset_minutes INTEGER,
  duration_ms INTEGER,
  position_start_ms INTEGER,
  position_end_ms INTEGER,
  audible_ms INTEGER NOT NULL,
  source_kind TEXT NOT NULL,
  end_reason TEXT NOT NULL,
  qualification_rule_version TEXT NOT NULL,
  qualification_state TEXT NOT NULL,
  privacy_scope TEXT NOT NULL,
  metadata_snapshot_id TEXT,
  platform TEXT NOT NULL DEFAULT 'unknown',
  source_detail TEXT,
  app_version TEXT
);
CREATE INDEX IF NOT EXISTS playback_sessions_started ON playback_sessions(started_at);
CREATE INDEX IF NOT EXISTS playback_sessions_recording ON playback_sessions(recording_id);
CREATE INDEX IF NOT EXISTS playback_sessions_platform ON playback_sessions(platform);

CREATE TABLE IF NOT EXISTS listen_events (
  event_id TEXT PRIMARY KEY,
  playback_session_id TEXT,
  device_id TEXT NOT NULL,
  library_id TEXT NOT NULL,
  library_entry_id TEXT,
  recording_id TEXT,
  started_at TEXT NOT NULL,
  ended_at TEXT,
  audible_ms INTEGER NOT NULL,
  duration_ms INTEGER,
  qualification_rule_version TEXT NOT NULL,
  qualification_state TEXT NOT NULL,
  end_reason TEXT NOT NULL,
  source_kind TEXT NOT NULL,
  privacy_scope TEXT NOT NULL,
  metadata_snapshot_id TEXT,
  platform TEXT NOT NULL DEFAULT 'unknown',
  local_offset_minutes INTEGER,
  source_detail TEXT,
  app_version TEXT
);
CREATE INDEX IF NOT EXISTS listen_events_started ON listen_events(started_at);
CREATE INDEX IF NOT EXISTS listen_events_recording ON listen_events(recording_id);
CREATE INDEX IF NOT EXISTS listen_events_library_entry ON listen_events(library_id, library_entry_id);
CREATE INDEX IF NOT EXISTS listen_events_platform ON listen_events(platform);

CREATE TABLE IF NOT EXISTS sync_batches (
  sync_batch_id TEXT PRIMARY KEY,
  device_id TEXT,
  source TEXT,
  received_at TEXT NOT NULL,
  state TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS counter_imports (
  import_id TEXT PRIMARY KEY,
  sync_batch_id TEXT,
  device_id TEXT NOT NULL,
  library_id TEXT NOT NULL,
  library_entry_id TEXT,
  before_count INTEGER,
  after_count INTEGER,
  delta INTEGER,
  last_played_at TEXT,
  observed_at TEXT NOT NULL,
  state TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS counter_high_water (
  device_id TEXT NOT NULL,
  library_id TEXT NOT NULL,
  library_entry_id TEXT,
  high_water INTEGER NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (device_id, library_id, library_entry_id)
);

CREATE TABLE IF NOT EXISTS library_count_baselines (
  library_id TEXT NOT NULL,
  library_entry_id TEXT,
  play_count INTEGER,
  play_date_utc TEXT,
  captured_at TEXT NOT NULL,
  PRIMARY KEY (library_id, library_entry_id)
);

CREATE TABLE IF NOT EXISTS delivery_targets (
  target_id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  label TEXT,
  enabled INTEGER NOT NULL DEFAULT 0,
  credential_ref TEXT
);

CREATE TABLE IF NOT EXISTS delivery_attempts (
  delivery_attempt_id TEXT PRIMARY KEY,
  event_id TEXT NOT NULL,
  target_id TEXT NOT NULL,
  attempted_at TEXT NOT NULL,
  result TEXT NOT NULL,
  error_class TEXT,
  ambiguity_state TEXT,
  next_attempt_at TEXT
);
CREATE INDEX IF NOT EXISTS delivery_attempts_event ON delivery_attempts(event_id);

CREATE TABLE IF NOT EXISTS year_review_snapshots (
  year_review_id TEXT PRIMARY KEY,
  year INTEGER NOT NULL,
  timezone TEXT NOT NULL,
  coverage_start TEXT,
  coverage_end TEXT,
  data_cutoff TEXT NOT NULL,
  qualification_rule_versions TEXT,
  generated_at TEXT NOT NULL,
  schema_version INTEGER NOT NULL,
  result_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS year_review_year ON year_review_snapshots(year);
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    fn temp_paths() -> StorePaths {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        StorePaths::under(&std::env::temp_dir().join(format!(
            "eternal-db-{}-{stamp}-{sequence}",
            std::process::id()
        )))
    }

    fn event(id: &str) -> ListenEvent {
        ListenEvent {
            event_id: id.to_owned(),
            playback_session_id: Some(format!("session-{id}")),
            device_id: "desktop".to_owned(),
            library_id: "library".to_owned(),
            library_entry_id: Some("entry-1".to_owned()),
            recording_id: Some("recording-1".to_owned()),
            started_at: "2026-11-15T10:00:00Z".to_owned(),
            ended_at: Some("2026-11-15T10:03:20Z".to_owned()),
            audible_ms: 200_000,
            duration_ms: Some(210_000),
            qualification_rule_version: "1".to_owned(),
            qualification_state: "qualified".to_owned(),
            end_reason: "completed".to_owned(),
            source_kind: "local-file".to_owned(),
            privacy_scope: "private".to_owned(),
            metadata_snapshot_id: Some("snapshot-1".to_owned()),
            platform: "desktop".to_owned(),
            local_offset_minutes: Some(0),
            source_detail: Some("local-file".to_owned()),
            app_version: Some("test".to_owned()),
        }
    }

    #[test]
    fn opens_separate_files_and_schemas() {
        let paths = temp_paths();
        let stores = EternalStores::open(paths.clone()).unwrap();
        assert!(paths.knowledge.exists());
        assert!(paths.listening.exists());
        let knowledge = stores.table_names(true).unwrap();
        let listening = stores.table_names(false).unwrap();
        assert!(knowledge.contains(&"entities".to_owned()));
        assert!(!knowledge.contains(&"listen_events".to_owned()));
        assert!(listening.contains(&"listen_events".to_owned()));
        assert!(!listening.contains(&"entities".to_owned()));
        assert_eq!(
            stores.schema_version(true).unwrap(),
            KNOWLEDGE_SCHEMA_VERSION
        );
        assert_eq!(
            stores.schema_version(false).unwrap(),
            LISTENING_SCHEMA_VERSION
        );
        std::fs::remove_dir_all(paths.knowledge.parent().unwrap().parent().unwrap()).ok();
    }

    #[test]
    fn event_retries_are_idempotent() {
        let paths = temp_paths();
        let stores = EternalStores::open(paths.clone()).unwrap();
        assert!(stores.insert_listen_event(&event("event-1")).unwrap());
        assert!(!stores.insert_listen_event(&event("event-1")).unwrap());
        assert_eq!(stores.listen_event_count().unwrap(), 1);
        std::fs::remove_dir_all(paths.knowledge.parent().unwrap().parent().unwrap()).ok();
    }

    #[test]
    fn listening_summary_uses_events_and_snapshots_only() {
        let paths = temp_paths();
        let stores = EternalStores::open(paths.clone()).unwrap();
        stores
            .put_metadata_snapshot(&MetadataSnapshot {
                id: "snapshot-1".to_owned(),
                title: "First".to_owned(),
                artist: "Artist A".to_owned(),
                album: "Album A".to_owned(),
                album_artist: "Artist A".to_owned(),
                genre: Some("Pop".to_owned()),
                duration_ms: Some(200_000),
                recording_id: Some("recording-1".to_owned()),
                source_state: "library".to_owned(),
                track_year: Some(2024),
                track_number: Some(1),
                disc_number: Some(1),
                compilation: Some(false),
                explicit: Some(false),
                artist_credits_json: None,
                source_detail: Some("local-file".to_owned()),
                app_version: Some("test".to_owned()),
                capture_schema_version: Some(2),
            })
            .unwrap();
        stores
            .put_metadata_snapshot(&MetadataSnapshot {
                id: "snapshot-2".to_owned(),
                title: "Second".to_owned(),
                artist: "Artist B".to_owned(),
                album: "Album B".to_owned(),
                album_artist: "Artist B".to_owned(),
                genre: None,
                duration_ms: Some(180_000),
                recording_id: Some("recording-2".to_owned()),
                source_state: "library".to_owned(),
                track_year: None,
                track_number: None,
                disc_number: None,
                compilation: None,
                explicit: None,
                artist_credits_json: None,
                source_detail: Some("local-file".to_owned()),
                app_version: Some("test".to_owned()),
                capture_schema_version: Some(2),
            })
            .unwrap();
        let mut first = event("event-1");
        first.started_at = "2026-06-01T10:00:00Z".to_owned();
        stores.insert_listen_event(&first).unwrap();
        let mut second = event("event-2");
        second.started_at = "2026-07-01T10:00:00Z".to_owned();
        second.metadata_snapshot_id = Some("snapshot-2".to_owned());
        second.recording_id = Some("recording-2".to_owned());
        stores.insert_listen_event(&second).unwrap();
        let mut outside = event("event-3");
        outside.started_at = "2026-09-01T10:00:00Z".to_owned();
        stores.insert_listen_event(&outside).unwrap();

        let summary = stores
            .listening_summary("2026-06-01T00:00:00Z", "2026-09-01T00:00:00Z")
            .unwrap();
        assert_eq!(summary.total_plays, 2);
        assert_eq!(summary.top_tracks.len(), 2);
        assert_eq!(summary.top_artists[0].name, "Artist A");
        assert_eq!(summary.unknown_genre_events, 1);
        assert_eq!(summary.unresolved_events, 0);
        assert_eq!(summary.top_genres[0].name, "Pop");
        std::fs::remove_dir_all(paths.knowledge.parent().unwrap().parent().unwrap()).ok();
    }

    #[test]
    fn clearing_listening_leaves_knowledge_and_files_alone() {
        let paths = temp_paths();
        let stores = EternalStores::open(paths.clone()).unwrap();
        stores
            .put_entity(&KnowledgeEntity {
                entity_uuid: "entity-1".to_owned(),
                kind: "artist".to_owned(),
                display_name: "Example".to_owned(),
                sort_name: None,
                created_at: "2026-11-15T10:00:00Z".to_owned(),
                updated_at: "2026-11-15T10:00:00Z".to_owned(),
                state: "active".to_owned(),
            })
            .unwrap();
        stores.insert_listen_event(&event("event-1")).unwrap();
        stores.clear_listening().unwrap();
        assert_eq!(stores.listen_event_count().unwrap(), 0);
        assert_eq!(stores.entity_count().unwrap(), 1);
        assert!(paths.knowledge.exists());
        assert!(paths.listening.exists());
        std::fs::remove_dir_all(paths.knowledge.parent().unwrap().parent().unwrap()).ok();
    }

    #[test]
    fn metadata_snapshot_is_immutable_on_conflict() {
        let paths = temp_paths();
        let stores = EternalStores::open(paths.clone()).unwrap();
        let snapshot = MetadataSnapshot {
            id: "snapshot-1".to_owned(),
            title: "Original".to_owned(),
            artist: "Artist".to_owned(),
            album: "Album".to_owned(),
            album_artist: "Album Artist".to_owned(),
            genre: None,
            duration_ms: Some(200_000),
            recording_id: Some("recording-1".to_owned()),
            source_state: "library".to_owned(),
            track_year: None,
            track_number: None,
            disc_number: None,
            compilation: None,
            explicit: None,
            artist_credits_json: None,
            source_detail: None,
            app_version: None,
            capture_schema_version: Some(2),
        };
        stores.put_metadata_snapshot(&snapshot).unwrap();
        let changed = MetadataSnapshot {
            title: "Changed".to_owned(),
            ..snapshot.clone()
        };
        stores.put_metadata_snapshot(&changed).unwrap();
        let connection = stores.listening.lock().unwrap();
        let title: String = connection
            .query_row(
                "SELECT title FROM metadata_snapshots WHERE metadata_snapshot_id = 'snapshot-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(title, "Original");
        std::fs::remove_dir_all(paths.knowledge.parent().unwrap().parent().unwrap()).ok();
    }
}
