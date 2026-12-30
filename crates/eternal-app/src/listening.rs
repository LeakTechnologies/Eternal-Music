use std::rc::Rc;

use eternal_core::{model::Track, playback::PlayerStatus, TrackId};
use eternal_db::{
    new_id, EternalStores, ListenEvent, MetadataSnapshot, PlaybackSession, StorePaths,
};

use crate::state;

const QUALIFICATION_RULE_VERSION: &str = "1";
const MIN_AUDIBLE_MS: u64 = 30_000;
const CAPTURE_SCHEMA_VERSION: i64 = 2;

#[derive(Debug, Clone)]
pub struct TrackMeta {
    pub library_id: String,
    pub library_entry_id: String,
    pub file_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: Option<String>,
    pub duration_ms: Option<u64>,
    pub source_kind: String,
    pub source_detail: Option<String>,
    pub track_year: Option<i32>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub compilation: Option<bool>,
    pub explicit: Option<bool>,
    pub artist_credits_json: Option<String>,
}

impl TrackMeta {
    pub fn from_track(track: &Track, library_id: &str) -> Self {
        let library_entry_id = track
            .persistent_id
            .map(|id| format!("{:016x}", id.0))
            .unwrap_or_else(|| format!("track-{:016x}", track.track_id.0));
        let artist_credits_json: Option<String> = None;
        Self {
            library_id: library_id.to_owned(),
            library_entry_id,
            file_id: track.path.clone(),
            title: track.display_name().to_owned(),
            artist: track.display_artist().to_owned(),
            album: track.display_album().to_owned(),
            album_artist: track
                .album_artist
                .clone()
                .unwrap_or_else(|| track.display_artist().to_owned()),
            genre: track.genre.clone(),
            duration_ms: track.duration_ms,
            source_kind: if track.path.is_some() {
                "local-file".to_owned()
            } else {
                "unknown".to_owned()
            },
            source_detail: track.path.clone(),
            track_year: track.year,
            track_number: track.track_number,
            disc_number: track.disc_number,
            compilation: track.media.compilation,
            explicit: track.explicit,
            artist_credits_json,
        }
    }
}

struct ActiveSession {
    track: TrackId,
    playback_session_id: String,
    metadata_snapshot_id: String,
    library_id: String,
    library_entry_id: String,
    file_id: Option<String>,
    recording_id: Option<String>,
    started_at: String,
    started_at_system: std::time::SystemTime,
    local_offset_minutes: Option<i32>,
    last_position_seconds: f64,
    audible_ms: f64,
    duration_ms: Option<u64>,
    source_kind: String,
    source_detail: Option<String>,
    privacy_scope: String,
    platform: String,
    app_version: Option<String>,
}

pub struct LocalListeningRecorder {
    stores: Option<Rc<EternalStores>>,
    device_id: String,
    session: Option<ActiveSession>,
}

impl LocalListeningRecorder {
    pub fn new(stores: Option<Rc<EternalStores>>) -> Self {
        let recorder = Self {
            device_id: state::host_id(),
            stores,
            session: None,
        };
        recorder.recover_open_sessions();
        recorder
    }

    fn app_version() -> Option<String> {
        Some(env!("CARGO_PKG_VERSION").to_owned())
    }

    fn recover_open_sessions(&self) {
        let Some(stores) = self.stores.clone() else {
            return;
        };
        let sessions = match stores.open_playback_sessions() {
            Ok(sessions) => sessions,
            Err(error) => {
                eprintln!("eternal: could not read open listening sessions: {error:#}");
                return;
            }
        };
        for session in sessions {
            if session.device_id != self.device_id {
                // A paired client's live session cannot qualify after the host
                // lost its presence or restarted. Close the attempt without
                // inventing a listen event; the client's completion outbox is
                // the canonical record for an official play.
                let ended_at = eternal_core::xml_timestamp(std::time::SystemTime::now());
                let _ = stores.finish_playback_session(
                    &session.playback_session_id,
                    &ended_at,
                    session.position_end_ms,
                    session.audible_ms,
                    "interrupted",
                    "unqualified",
                );
                continue;
            }
            let ended_at = eternal_core::xml_timestamp(std::time::SystemTime::now());
            let audible_ms = session.audible_ms;
            let threshold = session
                .duration_ms
                .map(|duration| duration.min(MIN_AUDIBLE_MS))
                .unwrap_or(MIN_AUDIBLE_MS);
            let qualified = audible_ms >= threshold;
            let state = if qualified {
                "qualified"
            } else {
                "unqualified"
            };
            if let Err(error) = stores.finish_playback_session(
                &session.playback_session_id,
                &ended_at,
                session.position_end_ms,
                audible_ms,
                "interrupted",
                state,
            ) {
                eprintln!("eternal: could not recover listening session: {error:#}");
                continue;
            }
            if !qualified {
                continue;
            }
            let event = ListenEvent {
                event_id: new_id(),
                playback_session_id: Some(session.playback_session_id.clone()),
                device_id: session.device_id.clone(),
                library_id: session.library_id.clone(),
                library_entry_id: session.library_entry_id.clone(),
                recording_id: session.recording_id.clone(),
                started_at: session.started_at.clone(),
                ended_at: Some(ended_at),
                audible_ms,
                duration_ms: session.duration_ms,
                qualification_rule_version: QUALIFICATION_RULE_VERSION.to_owned(),
                qualification_state: state.to_owned(),
                end_reason: "interrupted".to_owned(),
                source_kind: session.source_kind.clone(),
                privacy_scope: session.privacy_scope.clone(),
                metadata_snapshot_id: session.metadata_snapshot_id.clone(),
                platform: session.platform.clone(),
                local_offset_minutes: session.local_offset_minutes,
                source_detail: session.source_detail.clone(),
                app_version: session.app_version.clone(),
            };
            if let Err(error) = stores.insert_listen_event(&event) {
                eprintln!("eternal: could not write recovered listening event: {error:#}");
            }
        }
    }

    /// Observe one player snapshot. `finished`/`skipped` are the existing
    /// PlayWatcher movements for this tick. The session remains local and no
    /// per-play UI is emitted.
    pub fn observe(
        &mut self,
        status: &PlayerStatus,
        current: Option<&TrackMeta>,
        finished: Option<TrackId>,
        skipped: Option<TrackId>,
    ) {
        let Some(stores) = self.stores.clone() else {
            return;
        };

        if let Some(session_track) = self.session.as_ref().map(|session| session.track) {
            let changed_track = status.current_track != Some(session_track);
            let ended = finished == Some(session_track);
            let skipped_now = skipped == Some(session_track);
            if ended {
                let same_track = status.current_track == Some(session_track);
                self.finish(&stores, "completed", true);
                if same_track {
                    // Repeat-one can restart the same track; the next snapshot
                    // starts a fresh session.
                    return;
                }
            } else if changed_track || status.current_track.is_none() {
                let reason = if skipped_now {
                    "skipped"
                } else if status.current_track.is_none() {
                    "stopped"
                } else {
                    "advanced"
                };
                self.finish(&stores, reason, false);
            } else if skipped_now && self.audible_ms() < self.threshold_ms() {
                self.finish(&stores, "skipped", false);
            }
        }

        if self.session.is_none() {
            if let Some(meta) = current {
                if status.state == eternal_core::PlayState::Playing {
                    self.start(&stores, status, meta);
                }
            }
            return;
        }

        // Detect natural repeat/loop boundaries when the player reports no
        // explicit completion: a large backward jump to near start after real
        // audible progress means the same track restarted.
        let loop_restart = self.session.as_ref().is_some_and(|session| {
            status.current_track == Some(session.track)
                && status.state == eternal_core::PlayState::Playing
                && is_loop_boundary(
                    session.last_position_seconds,
                    status.position_seconds.max(0.0),
                    session.duration_ms,
                    session.audible_ms as u64,
                )
        });
        if loop_restart {
            let track = self.session.as_ref().map(|s| s.track);
            let meta_clone = current.cloned();
            self.finish(&stores, "completed", true);
            if let (Some(track_id), Some(meta)) = (track, meta_clone.as_ref()) {
                if status.current_track == Some(track_id) {
                    self.start(&stores, status, meta);
                }
            }
            return;
        }

        if let Some(session) = &mut self.session {
            if status.current_track == Some(session.track)
                && status.state == eternal_core::PlayState::Playing
            {
                let position = status.position_seconds.max(0.0);
                let delta = position - session.last_position_seconds;
                // A normal tick advances by a fraction of a second. A large
                // jump is a seek and is not counted as audible time.
                if delta > 0.0 && delta <= 2.5 {
                    session.audible_ms += delta * 1000.0;
                }
                session.last_position_seconds = position;
            }
        }
    }

    fn start(&mut self, stores: &EternalStores, status: &PlayerStatus, meta: &TrackMeta) {
        let started_at_system = std::time::SystemTime::now();
        let snapshot = MetadataSnapshot {
            id: new_id(),
            title: meta.title.clone(),
            artist: meta.artist.clone(),
            album: meta.album.clone(),
            album_artist: meta.album_artist.clone(),
            genre: meta.genre.clone(),
            duration_ms: meta.duration_ms,
            recording_id: None,
            source_state: "library".to_owned(),
            track_year: meta.track_year,
            track_number: meta.track_number,
            disc_number: meta.disc_number,
            compilation: meta.compilation,
            explicit: meta.explicit,
            artist_credits_json: meta.artist_credits_json.clone(),
            source_detail: meta.source_detail.clone(),
            app_version: Self::app_version(),
            capture_schema_version: Some(CAPTURE_SCHEMA_VERSION),
        };
        if let Err(error) = stores.put_metadata_snapshot(&snapshot) {
            eprintln!("eternal: could not write listening metadata snapshot: {error:#}");
            return;
        }
        let local_offset_minutes = local_offset_minutes_at(started_at_system);
        let session = PlaybackSession {
            playback_session_id: new_id(),
            device_id: self.device_id.clone(),
            library_id: meta.library_id.clone(),
            library_entry_id: Some(meta.library_entry_id.clone()),
            recording_id: None,
            file_id: meta.file_id.clone(),
            started_at: eternal_core::xml_timestamp(started_at_system),
            ended_at: None,
            local_offset_minutes,
            duration_ms: meta.duration_ms,
            position_start_ms: Some((status.position_seconds.max(0.0) * 1000.0) as u64),
            position_end_ms: None,
            audible_ms: 0,
            source_kind: meta.source_kind.clone(),
            end_reason: "unknown".to_owned(),
            qualification_rule_version: QUALIFICATION_RULE_VERSION.to_owned(),
            qualification_state: "open".to_owned(),
            privacy_scope: "private".to_owned(),
            metadata_snapshot_id: Some(snapshot.id.clone()),
            platform: "desktop".to_owned(),
            source_detail: meta.source_detail.clone(),
            app_version: Self::app_version(),
        };
        if let Err(error) = stores.insert_playback_session(&session) {
            eprintln!("eternal: could not write listening session: {error:#}");
            return;
        }
        self.session = Some(ActiveSession {
            track: status.current_track.unwrap_or_default(),
            playback_session_id: session.playback_session_id,
            metadata_snapshot_id: snapshot.id,
            library_id: meta.library_id.clone(),
            library_entry_id: meta.library_entry_id.clone(),
            file_id: meta.file_id.clone(),
            recording_id: None,
            started_at: session.started_at,
            started_at_system,
            local_offset_minutes,
            last_position_seconds: status.position_seconds.max(0.0),
            audible_ms: 0.0,
            duration_ms: meta.duration_ms,
            source_kind: meta.source_kind.clone(),
            source_detail: meta.source_detail.clone(),
            privacy_scope: "private".to_owned(),
            platform: "desktop".to_owned(),
            app_version: Self::app_version(),
        });
    }

    fn finish(&mut self, stores: &EternalStores, end_reason: &str, completed: bool) {
        let Some(session) = self.session.take() else {
            return;
        };
        let mut audible_ms = session.audible_ms.max(0.0) as u64;
        // Corruption guard only. Normal loop/repeat boundaries are split into
        // separate sessions so audible time stays attributable.
        if let Some(duration) = session.duration_ms {
            if duration > 0 && audible_ms > duration.saturating_mul(4).saturating_add(30_000) {
                audible_ms = duration.saturating_mul(4).saturating_add(30_000);
            }
        }
        let threshold = session
            .duration_ms
            .map(|duration| duration.min(MIN_AUDIBLE_MS))
            .unwrap_or(MIN_AUDIBLE_MS);
        let qualified = completed || audible_ms >= threshold;
        let state = if qualified {
            "qualified"
        } else {
            "unqualified"
        };
        let ended_at = eternal_core::xml_timestamp(std::time::SystemTime::now());
        if let Err(error) = stores.finish_playback_session(
            &session.playback_session_id,
            &ended_at,
            Some((session.last_position_seconds.max(0.0) * 1000.0) as u64),
            audible_ms,
            end_reason,
            state,
        ) {
            eprintln!("eternal: could not close listening session: {error:#}");
        }
        if !qualified {
            return;
        }
        let event = ListenEvent {
            event_id: new_id(),
            playback_session_id: Some(session.playback_session_id),
            device_id: self.device_id.clone(),
            library_id: session.library_id,
            library_entry_id: Some(session.library_entry_id),
            recording_id: session.recording_id,
            started_at: session.started_at,
            ended_at: Some(ended_at),
            audible_ms,
            duration_ms: session.duration_ms,
            qualification_rule_version: QUALIFICATION_RULE_VERSION.to_owned(),
            qualification_state: state.to_owned(),
            end_reason: end_reason.to_owned(),
            source_kind: session.source_kind,
            privacy_scope: session.privacy_scope,
            metadata_snapshot_id: Some(session.metadata_snapshot_id),
            platform: session.platform,
            local_offset_minutes: session.local_offset_minutes,
            source_detail: session.source_detail,
            app_version: session.app_version,
        };
        if let Err(error) = stores.insert_listen_event(&event) {
            eprintln!("eternal: could not write listening event: {error:#}");
        }
    }

    /// Persist the start of a live playback attempt reported by a paired
    /// client. The row is only a session fact; it never creates a listen event
    /// until the client reports completion through `record_paired_play`.
    pub fn record_paired_session_start(
        &mut self,
        meta: &TrackMeta,
        session_id: &str,
        device_id: Option<&str>,
        played_at_ms: Option<u64>,
        platform: Option<&str>,
        local_offset_minutes: Option<i32>,
        source_detail: Option<&str>,
        app_version: Option<&str>,
    ) -> bool {
        let Some(stores) = self.stores.clone() else {
            return true;
        };
        let session_id = session_id.trim();
        if session_id.is_empty() {
            return false;
        }
        if matches!(stores.playback_session(session_id), Ok(Some(_))) {
            return false;
        }
        let started_at = played_at_ms
            .map(epoch_ms_to_xml)
            .unwrap_or_else(|| eternal_core::xml_timestamp(std::time::SystemTime::now()));
        let snapshot = MetadataSnapshot {
            id: new_id(),
            title: meta.title.clone(),
            artist: meta.artist.clone(),
            album: meta.album.clone(),
            album_artist: meta.album_artist.clone(),
            genre: meta.genre.clone(),
            duration_ms: meta.duration_ms,
            recording_id: None,
            source_state: "library".to_owned(),
            track_year: meta.track_year,
            track_number: meta.track_number,
            disc_number: meta.disc_number,
            compilation: meta.compilation,
            explicit: meta.explicit,
            artist_credits_json: meta.artist_credits_json.clone(),
            source_detail: source_detail
                .map(str::to_owned)
                .or_else(|| meta.source_detail.clone()),
            app_version: app_version.map(str::to_owned),
            capture_schema_version: Some(CAPTURE_SCHEMA_VERSION),
        };
        if let Err(error) = stores.put_metadata_snapshot(&snapshot) {
            eprintln!("eternal: could not write paired session metadata snapshot: {error:#}");
            return false;
        }
        let session = PlaybackSession {
            playback_session_id: session_id.to_owned(),
            device_id: device_id
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or("paired-client")
                .to_owned(),
            library_id: meta.library_id.clone(),
            library_entry_id: Some(meta.library_entry_id.clone()),
            recording_id: None,
            file_id: None,
            started_at,
            ended_at: None,
            local_offset_minutes,
            duration_ms: meta.duration_ms,
            position_start_ms: Some(0),
            position_end_ms: None,
            audible_ms: 0,
            source_kind: "paired-client".to_owned(),
            end_reason: "unknown".to_owned(),
            qualification_rule_version: QUALIFICATION_RULE_VERSION.to_owned(),
            qualification_state: "open".to_owned(),
            privacy_scope: "private".to_owned(),
            metadata_snapshot_id: Some(snapshot.id),
            platform: normalize_platform(platform),
            source_detail: source_detail.map(str::to_owned),
            app_version: app_version.map(str::to_owned),
        };
        match stores.insert_playback_session(&session) {
            Ok(inserted) => inserted,
            Err(error) => {
                eprintln!("eternal: could not write paired playback session: {error:#}");
                false
            }
        }
    }

    /// Close a paired playback attempt that stopped or was skipped. This closes
    /// the session row only; it does not create a listen event.
    pub fn record_paired_session_end(
        &mut self,
        session_id: &str,
        ended_at_ms: Option<u64>,
        position_end_ms: Option<u64>,
        audible_ms: Option<u64>,
        end_reason: Option<&str>,
    ) -> bool {
        let Some(stores) = self.stores.clone() else {
            return true;
        };
        let session_id = session_id.trim();
        let Ok(Some(session)) = stores.playback_session(session_id) else {
            return false;
        };
        if session.ended_at.is_some() {
            return false;
        }
        let ended_at = ended_at_ms
            .map(epoch_ms_to_xml)
            .unwrap_or_else(|| eternal_core::xml_timestamp(std::time::SystemTime::now()));
        let audible = audible_ms.unwrap_or(session.audible_ms);
        let reason = normalize_end_reason(end_reason);
        let state = if reason == "completed" {
            "qualified"
        } else {
            "unqualified"
        };
        match stores.finish_playback_session(
            session_id,
            &ended_at,
            position_end_ms.or(session.position_end_ms),
            audible,
            reason,
            state,
        ) {
            Ok(_) => true,
            Err(error) => {
                eprintln!("eternal: could not close paired playback session: {error:#}");
                false
            }
        }
    }

    /// Persist a completed play reported by a paired client.
    pub fn record_paired_play(
        &mut self,
        meta: &TrackMeta,
        event_id: Option<&str>,
        device_id: Option<&str>,
        played_at_ms: Option<u64>,
        platform: Option<&str>,
        local_offset_minutes: Option<i32>,
        audible_ms: Option<u64>,
        source_detail: Option<&str>,
        app_version: Option<&str>,
        playback_session_id: Option<&str>,
    ) -> bool {
        let Some(stores) = self.stores.clone() else {
            return true;
        };
        let playback_session_id = playback_session_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let linked_session = playback_session_id
            .as_deref()
            .and_then(|id| stores.playback_session(id).ok().flatten());
        let occurred_at = played_at_ms
            .map(epoch_ms_to_xml)
            .unwrap_or_else(|| eternal_core::xml_timestamp(std::time::SystemTime::now()));
        let started_at = linked_session
            .as_ref()
            .map(|session| session.started_at.clone())
            .unwrap_or_else(|| occurred_at.clone());
        let metadata_snapshot_id = match linked_session
            .as_ref()
            .and_then(|session| session.metadata_snapshot_id.clone())
        {
            Some(id) => id,
            None => {
                let snapshot = MetadataSnapshot {
                    id: new_id(),
                    title: meta.title.clone(),
                    artist: meta.artist.clone(),
                    album: meta.album.clone(),
                    album_artist: meta.album_artist.clone(),
                    genre: meta.genre.clone(),
                    duration_ms: meta.duration_ms,
                    recording_id: None,
                    source_state: "library".to_owned(),
                    track_year: meta.track_year,
                    track_number: meta.track_number,
                    disc_number: meta.disc_number,
                    compilation: meta.compilation,
                    explicit: meta.explicit,
                    artist_credits_json: meta.artist_credits_json.clone(),
                    source_detail: source_detail
                        .map(str::to_owned)
                        .or_else(|| meta.source_detail.clone()),
                    app_version: app_version.map(str::to_owned),
                    capture_schema_version: Some(CAPTURE_SCHEMA_VERSION),
                };
                if let Err(error) = stores.put_metadata_snapshot(&snapshot) {
                    eprintln!(
                        "eternal: could not write paired listen metadata snapshot: {error:#}"
                    );
                    return true;
                }
                snapshot.id
            }
        };
        let audible = audible_ms
            .or_else(|| {
                linked_session
                    .as_ref()
                    .map(|session| session.audible_ms)
                    .filter(|value| *value > 0)
            })
            .or(meta.duration_ms)
            .unwrap_or(0);
        if let Some(session) = &linked_session {
            let _ = stores.finish_playback_session(
                &session.playback_session_id,
                &occurred_at,
                Some(audible),
                audible,
                "completed",
                "qualified",
            );
        }
        let platform_value = platform.or_else(|| {
            linked_session
                .as_ref()
                .map(|session| session.platform.as_str())
        });
        let event = ListenEvent {
            event_id: event_id
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(new_id),
            playback_session_id: playback_session_id.or_else(|| {
                linked_session
                    .as_ref()
                    .map(|s| s.playback_session_id.clone())
            }),
            device_id: device_id
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .or_else(|| linked_session.as_ref().map(|s| s.device_id.clone()))
                .unwrap_or_else(|| "paired-client".to_owned()),
            library_id: meta.library_id.clone(),
            library_entry_id: Some(meta.library_entry_id.clone()),
            recording_id: None,
            started_at,
            ended_at: Some(occurred_at),
            audible_ms: audible,
            duration_ms: meta
                .duration_ms
                .or_else(|| linked_session.as_ref().and_then(|s| s.duration_ms)),
            qualification_rule_version: QUALIFICATION_RULE_VERSION.to_owned(),
            qualification_state: "qualified".to_owned(),
            end_reason: "completed".to_owned(),
            source_kind: "paired-client".to_owned(),
            privacy_scope: "private".to_owned(),
            metadata_snapshot_id: Some(metadata_snapshot_id),
            platform: normalize_platform(platform_value),
            local_offset_minutes: local_offset_minutes.or_else(|| {
                linked_session
                    .as_ref()
                    .and_then(|session| session.local_offset_minutes)
            }),
            source_detail: source_detail.map(str::to_owned).or_else(|| {
                linked_session
                    .as_ref()
                    .and_then(|s| s.source_detail.clone())
            }),
            app_version: app_version
                .map(str::to_owned)
                .or_else(|| linked_session.as_ref().and_then(|s| s.app_version.clone())),
        };
        match stores.insert_listen_event(&event) {
            Ok(inserted) => inserted,
            Err(error) => {
                eprintln!("eternal: could not write paired listen event: {error:#}");
                true
            }
        }
    }

    fn audible_ms(&self) -> u64 {
        self.session
            .as_ref()
            .map(|session| session.audible_ms.max(0.0) as u64)
            .unwrap_or(0)
    }

    fn threshold_ms(&self) -> u64 {
        self.session
            .as_ref()
            .and_then(|session| session.duration_ms)
            .map(|duration| duration.min(MIN_AUDIBLE_MS))
            .unwrap_or(MIN_AUDIBLE_MS)
    }
}

impl Drop for LocalListeningRecorder {
    fn drop(&mut self) {
        let Some(stores) = self.stores.clone() else {
            return;
        };
        if self.session.is_some() {
            // A clean application exit is a real stop, not a crash to recover
            // on the next launch. Finalize now so the event and its end
            // timestamp are durable even if the app is never reopened.
            self.finish(&stores, "stopped", false);
        }
    }
}

fn is_loop_boundary(
    last_position_seconds: f64,
    position_seconds: f64,
    duration_ms: Option<u64>,
    audible_ms: u64,
) -> bool {
    let delta = position_seconds - last_position_seconds;
    if delta >= -2.5 {
        return false;
    }
    if position_seconds > 5.0 {
        return false;
    }
    let near_end = duration_ms
        .map(|d| last_position_seconds * 1000.0 >= d.saturating_sub(10_000) as f64)
        .unwrap_or(last_position_seconds >= 30.0);
    let heard_enough = duration_ms
        .map(|d| audible_ms >= d.saturating_sub(10_000).min(MIN_AUDIBLE_MS))
        .unwrap_or(audible_ms >= MIN_AUDIBLE_MS);
    near_end && heard_enough
}

fn normalize_platform(platform: Option<&str>) -> String {
    match platform.map(str::trim).unwrap_or("") {
        "desktop" => "desktop".to_owned(),
        "mobile" => "mobile".to_owned(),
        "tv" => "tv".to_owned(),
        _ => "unknown".to_owned(),
    }
}

fn normalize_end_reason(reason: Option<&str>) -> &'static str {
    match reason.map(str::trim).unwrap_or("") {
        "completed" => "completed",
        "skipped" => "skipped",
        "stopped" => "stopped",
        "advanced" => "advanced",
        "interrupted" => "interrupted",
        _ => "unknown",
    }
}

/// Convert Unix epoch milliseconds to the XML timestamp form used by the library.
pub fn epoch_ms_to_xml(ms: u64) -> String {
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms);
    eternal_core::xml_timestamp(time)
}

fn local_offset_minutes_at(time: std::time::SystemTime) -> Option<i32> {
    // Compute local offset without adding a timezone dependency.
    // We compare local calendar decomposition against UTC by using the platform's
    // localtime through `chrono`-free std is not available; use a small Win32/Unix
    // fallback. If unavailable, return None rather than guessing.
    local_offset_minutes_impl(time)
}

#[cfg(windows)]
fn local_offset_minutes_impl(time: std::time::SystemTime) -> Option<i32> {
    use std::mem::MaybeUninit;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SYSTEMTIME {
        y: u16,
        m: u16,
        _dow: u16,
        d: u16,
        hh: u16,
        mm: u16,
        ss: u16,
        _ms: u16,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct TIME_ZONE_INFORMATION {
        bias: i32,
        _sname: [u16; 32],
        _sdate: SYSTEMTIME,
        standard_bias: i32,
        _dname: [u16; 32],
        _ddate: SYSTEMTIME,
        daylight_bias: i32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTimeZoneInformation(lpTimeZoneInformation: *mut TIME_ZONE_INFORMATION) -> u32;
        fn SystemTimeToTzSpecificLocalTime(
            lpTimeZoneInformation: *const TIME_ZONE_INFORMATION,
            lpUniversalTime: *const SYSTEMTIME,
            lpLocalTime: *mut SYSTEMTIME,
        ) -> i32;
    }
    let dt = time.duration_since(std::time::UNIX_EPOCH).ok()?;
    // Convert unix seconds to SYSTEMTIME (UTC)
    let secs = dt.as_secs() as i64;
    let days = secs.div_euclid(86400);
    let sod = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let utc = SYSTEMTIME {
        y: y as u16,
        m: m as u16,
        _dow: 0,
        d: d as u16,
        hh: (sod / 3600) as u16,
        mm: ((sod % 3600) / 60) as u16,
        ss: (sod % 60) as u16,
        _ms: 0,
    };
    unsafe {
        let mut tzi = MaybeUninit::<TIME_ZONE_INFORMATION>::zeroed();
        let _state = GetTimeZoneInformation(tzi.as_mut_ptr());
        let tzi = tzi.assume_init();
        let mut local = MaybeUninit::<SYSTEMTIME>::zeroed();
        if SystemTimeToTzSpecificLocalTime(&tzi, &utc, local.as_mut_ptr()) == 0 {
            // Fall back to bias only.
            let offset = -(tzi.bias + tzi.daylight_bias);
            return Some(offset);
        }
        let local = local.assume_init();
        let local_days = days_from_civil(local.y as i32, local.m as u32, local.d as u32);
        let local_sod = local.hh as i64 * 3600 + local.mm as i64 * 60 + local.ss as i64;
        let utc_sod = sod;
        let mut diff_minutes = ((local_days - days) * 1440 + (local_sod - utc_sod) / 60) as i32;
        // Normalize rare day-boundary representation.
        if diff_minutes > 14 * 60 {
            diff_minutes -= 24 * 60;
        }
        if diff_minutes < -14 * 60 {
            diff_minutes += 24 * 60;
        }
        Some(diff_minutes)
    }
}

#[cfg(not(windows))]
fn local_offset_minutes_impl(_time: std::time::SystemTime) -> Option<i32> {
    None
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y - (m <= 2) as i32;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era as i64) * 146097 + doe as i64 - 719468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i32 + era as i32 * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + (m <= 2) as i32, m, d)
}

/// Open the two private stores under the Eternal data directory. Failure is
/// non-fatal: the player still works, but this launch does not record history.
pub fn open_local_stores() -> Option<Rc<EternalStores>> {
    let root = state::config_root()?.join("Eternal");
    match EternalStores::open(StorePaths::under(&root)) {
        Ok(stores) => Some(Rc::new(stores)),
        Err(error) => {
            eprintln!("eternal: listening store unavailable: {error:#}");
            None
        }
    }
}

/// Sync-host provider exposing cross-device recent listens to Home rankings.
pub struct RecentListeningCountsSource;

impl eternal_sync::RecentListeningSource for RecentListeningCountsSource {
    fn recent_entry_plays(&self, days: u32) -> Vec<(String, u64)> {
        let Some(root) = state::config_root().map(|root| root.join("Eternal")) else {
            return Vec::new();
        };
        let paths = StorePaths::under(&root);
        match eternal_db::EternalStores::recent_entry_listen_counts_at(&paths, days) {
            Ok(rows) => rows,
            Err(error) => {
                eprintln!("eternal: recent listening counts unavailable: {error:#}");
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eternal_core::PlayState;

    fn meta() -> TrackMeta {
        TrackMeta {
            library_id: "library".to_owned(),
            library_entry_id: "entry".to_owned(),
            file_id: Some("file".to_owned()),
            title: "Example".to_owned(),
            artist: "Artist".to_owned(),
            album: "Album".to_owned(),
            album_artist: "Artist".to_owned(),
            genre: Some("Test".to_owned()),
            duration_ms: Some(60_000),
            source_kind: "local-file".to_owned(),
            source_detail: Some("file".to_owned()),
            track_year: Some(2024),
            track_number: Some(1),
            disc_number: Some(1),
            compilation: Some(false),
            explicit: Some(false),
            artist_credits_json: None,
        }
    }

    #[test]
    fn a_played_track_becomes_one_private_listen_event() {
        let root = std::env::temp_dir().join(format!(
            "eternal-listening-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let stores = Rc::new(EternalStores::open(StorePaths::under(&root)).unwrap());
        let mut recorder = LocalListeningRecorder {
            stores: Some(stores.clone()),
            device_id: "desktop-test".to_owned(),
            session: None,
        };
        let mut status = PlayerStatus {
            state: PlayState::Playing,
            current_track: Some(TrackId(1)),
            duration_seconds: Some(60.0),
            ..PlayerStatus::default()
        };
        let meta = meta();
        recorder.observe(&status, Some(&meta), None, None);
        for second in 1..=31 {
            status.position_seconds = f64::from(second);
            recorder.observe(&status, Some(&meta), None, None);
        }
        let stopped = PlayerStatus {
            state: PlayState::Stopped,
            current_track: None,
            ..status
        };
        recorder.observe(&stopped, None, None, None);
        assert_eq!(stores.listen_event_count().unwrap(), 1);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn clean_exit_finalizes_a_qualifying_session_with_platform_and_end_time() {
        let root = std::env::temp_dir().join(format!(
            "eternal-listening-exit-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let stores = Rc::new(EternalStores::open(StorePaths::under(&root)).unwrap());
        let mut recorder = LocalListeningRecorder {
            stores: Some(stores.clone()),
            device_id: "desktop-test".to_owned(),
            session: None,
        };
        let mut status = PlayerStatus {
            state: PlayState::Playing,
            current_track: Some(TrackId(1)),
            duration_seconds: Some(60.0),
            ..PlayerStatus::default()
        };
        let meta = meta();
        recorder.observe(&status, Some(&meta), None, None);
        for second in 1..=31 {
            status.position_seconds = f64::from(second);
            recorder.observe(&status, Some(&meta), None, None);
        }
        // Dropping the recorder is the clean application-exit path: no stop
        // snapshot arrives, so the recorder itself must close the session.
        drop(recorder);
        assert_eq!(stores.listen_event_count().unwrap(), 1);
        assert!(stores.open_playback_sessions().unwrap().is_empty());
        let summary = stores
            .listening_summary("2000-01-01T00:00:00Z", "2100-01-01T00:00:00Z")
            .unwrap();
        assert_eq!(summary.total_plays, 1);
        assert_eq!(
            summary.platforms.first().map(|row| row.platform.as_str()),
            Some("desktop")
        );
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn loop_boundary_creates_distinct_sessions() {
        let root = std::env::temp_dir().join(format!(
            "eternal-listening-loop-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let stores = Rc::new(EternalStores::open(StorePaths::under(&root)).unwrap());
        let mut recorder = LocalListeningRecorder {
            stores: Some(stores.clone()),
            device_id: "desktop-test".to_owned(),
            session: None,
        };
        let mut meta = meta();
        meta.duration_ms = Some(40_000);
        let mut status = PlayerStatus {
            state: PlayState::Playing,
            current_track: Some(TrackId(7)),
            duration_seconds: Some(40.0),
            position_seconds: 0.0,
            ..PlayerStatus::default()
        };
        recorder.observe(&status, Some(&meta), None, None);
        for second in 1..=39 {
            status.position_seconds = f64::from(second);
            recorder.observe(&status, Some(&meta), None, None);
        }
        // Loop back near start without a completed-play signal.
        status.position_seconds = 1.0;
        recorder.observe(&status, Some(&meta), None, None);
        for second in 2..=31 {
            status.position_seconds = f64::from(second);
            recorder.observe(&status, Some(&meta), None, None);
        }
        status.state = PlayState::Stopped;
        status.current_track = None;
        recorder.observe(&status, None, None, None);
        assert_eq!(stores.listen_event_count().unwrap(), 2);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_paired_live_session_links_its_completed_event_and_closes_skips_without_an_event() {
        let root = std::env::temp_dir().join(format!(
            "eternal-listening-live-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let stores = Rc::new(EternalStores::open(StorePaths::under(&root)).unwrap());
        let mut recorder = LocalListeningRecorder {
            stores: Some(stores.clone()),
            device_id: "desktop-test".to_owned(),
            session: None,
        };
        let mut meta = meta();
        meta.duration_ms = Some(180_000);
        meta.source_kind = "paired-client".to_owned();
        let started_ms = 1_700_000_000_000;
        let ended_ms = started_ms + 150_000;
        assert!(recorder.record_paired_session_start(
            &meta,
            "session-listen",
            Some("phone-a"),
            Some(started_ms),
            Some("mobile"),
            Some(-300),
            Some("downloaded"),
            Some("0.1.272"),
        ));
        assert!(recorder.record_paired_play(
            &meta,
            Some("event-session"),
            Some("phone-a"),
            Some(ended_ms),
            Some("mobile"),
            Some(-300),
            Some(145_000),
            Some("downloaded"),
            Some("0.1.272"),
            Some("session-listen"),
        ));
        assert_eq!(stores.listen_event_count().unwrap(), 1);
        let session = stores
            .playback_session("session-listen")
            .unwrap()
            .expect("the live session exists");
        assert_eq!(session.started_at, epoch_ms_to_xml(started_ms));
        assert_eq!(
            session.ended_at.as_deref(),
            Some(epoch_ms_to_xml(ended_ms).as_str())
        );
        assert_eq!(session.end_reason, "completed");
        assert_eq!(session.qualification_state, "qualified");
        assert_eq!(session.audible_ms, 145_000);

        assert!(recorder.record_paired_session_start(
            &meta,
            "session-skip",
            Some("phone-a"),
            Some(started_ms + 200_000),
            Some("mobile"),
            Some(-300),
            Some("downloaded"),
            Some("0.1.272"),
        ));
        assert!(recorder.record_paired_session_end(
            "session-skip",
            Some(started_ms + 210_000),
            Some(10_000),
            Some(9_000),
            Some("skipped"),
        ));
        assert_eq!(stores.listen_event_count().unwrap(), 1);
        let skipped = stores
            .playback_session("session-skip")
            .unwrap()
            .expect("the skipped session exists");
        assert_eq!(skipped.end_reason, "skipped");
        assert_eq!(skipped.qualification_state, "unqualified");
        // A late end does not overwrite a completed session.
        assert!(!recorder.record_paired_session_end(
            "session-listen",
            Some(ended_ms + 1_000),
            Some(145_000),
            Some(145_000),
            Some("stopped"),
        ));
        assert_eq!(
            stores
                .playback_session("session-listen")
                .unwrap()
                .unwrap()
                .end_reason,
            "completed"
        );
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn paired_plays_keep_distinct_devices_and_drop_retried_event_ids() {
        let root = std::env::temp_dir().join(format!(
            "eternal-listening-paired-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let stores = Rc::new(EternalStores::open(StorePaths::under(&root)).unwrap());
        let mut recorder = LocalListeningRecorder {
            stores: Some(stores.clone()),
            device_id: "desktop-test".to_owned(),
            session: None,
        };
        let mut meta = meta();
        meta.duration_ms = Some(180_000);
        meta.source_kind = "paired-client".to_owned();
        assert!(recorder.record_paired_play(
            &meta,
            Some("event-a"),
            Some("phone-a"),
            Some(1_700_000_000_000),
            Some("mobile"),
            Some(120),
            Some(144_000),
            Some("streamed"),
            Some("0.1.220"),
            None
        ));
        assert!(!recorder.record_paired_play(
            &meta,
            Some("event-a"),
            Some("phone-a"),
            Some(1_700_000_000_000),
            Some("mobile"),
            Some(120),
            Some(144_000),
            Some("streamed"),
            Some("0.1.220"),
            None
        ));
        assert!(recorder.record_paired_play(
            &meta,
            Some("event-b"),
            Some("phone-b"),
            Some(1_700_000_001_000),
            Some("mobile"),
            Some(120),
            Some(180_000),
            Some("downloaded"),
            Some("0.1.220"),
            None
        ));
        assert!(recorder.record_paired_play(
            &meta,
            Some("event-c"),
            Some("tv-c"),
            Some(1_700_000_002_000),
            Some("tv"),
            Some(120),
            Some(180_000),
            Some("streamed"),
            Some("0.1.220"),
            None
        ));
        assert_eq!(stores.listen_event_count().unwrap(), 3);
        assert_eq!(
            epoch_ms_to_xml(1_700_000_000_000),
            eternal_core::xml_timestamp(
                std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_700_000_000_000)
            )
        );
        std::fs::remove_dir_all(root).ok();
    }
}
