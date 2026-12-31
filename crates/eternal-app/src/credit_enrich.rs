//! Background MusicBrainz performer-credit enrichment.
//!
//! The raw media tags stay untouched. Confirmed artist credits are persisted in
//! the versioned `artist-credits.json` sidecar and applied to desktop and sync
//! presentations, so a new album with incomplete `ARTIST` tags can acquire its
//! featured performers without a manual per-track lookup.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use eternal_core::TrackId;
use eternal_sync::{AlbumCreditTrack, ResolvedCreditEntry};

/// Bound one background pass so startup stays responsive and provider traffic
/// remains gentle. Newly added albums sort ahead of the older backlog.
pub const MAX_ALBUMS_PER_RUN: usize = 12;
const FAILURE_COOLDOWN_SECS: u64 = 600;
const MAX_FAILURE_ATTEMPTS: u32 = 3;

/// One local library track offered to enrichment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub id: TrackId,
    pub raw_artist: String,
    pub title: String,
    pub album: String,
    pub album_artist: String,
    pub track_number: Option<u32>,
    pub duration_ms: Option<u64>,
    pub date_added: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Update {
    Finished {
        added: usize,
        albums_checked: usize,
        albums_matched: usize,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Attempt {
    retries: u32,
    last_attempt_unix: u64,
    #[serde(default)]
    last_error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Progress {
    #[serde(default)]
    failed: HashMap<String, Attempt>,
    #[serde(default)]
    cancelled: Vec<String>,
    #[serde(default)]
    no_match: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AlbumPlan {
    artist: String,
    album: String,
    tracks: Vec<Track>,
    priority_date: String,
    priority_id: u64,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn credit_key(raw_artist: &str, title: &str, album: &str) -> String {
    eternal_sync::artist_credit_key(raw_artist, title, album)
}

fn ensure_cache_shape(mut value: serde_json::Value) -> serde_json::Value {
    if !value.is_object() {
        value = serde_json::json!({});
    }
    let object = value.as_object_mut().expect("cache is an object");
    object
        .entry("version".to_owned())
        .or_insert_with(|| serde_json::json!(1));
    object
        .entry("entries".to_owned())
        .or_insert_with(|| serde_json::json!({}));
    object
        .entry("overrides".to_owned())
        .or_insert_with(|| serde_json::json!({}));
    if !object
        .get("entries")
        .is_some_and(serde_json::Value::is_object)
    {
        object.insert("entries".to_owned(), serde_json::json!({}));
    }
    if !object
        .get("overrides")
        .is_some_and(serde_json::Value::is_object)
    {
        object.insert("overrides".to_owned(), serde_json::json!({}));
    }
    value
}

fn load_cache(path: &Path) -> Result<serde_json::Value, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let value: serde_json::Value = serde_json::from_str(&text)
                .map_err(|error| format!("artist-credits file is not JSON: {error}"))?;
            Ok(ensure_cache_shape(value))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(ensure_cache_shape(serde_json::json!({})))
        }
        Err(error) => Err(format!("could not read artist-credits file: {error}")),
    }
}

fn save_json(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("could not encode {}: {error}", path.display()))?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes)
        .map_err(|error| format!("could not write {}: {error}", temporary.display()))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| format!("could not replace {}: {error}", path.display()))
}

/// Persist an explicit user correction (for example a chosen collaboration
/// separator) into the sidecar's `overrides` map. Resolver `entries`, progress
/// and unknown fields are preserved; explicit overrides always win.
pub fn set_user_credit_override(
    path: &Path,
    key: &str,
    credits: &eternal_core::artist_credits::ArtistCredits,
) -> Result<(), String> {
    let mut cache = load_cache(path)?;
    let value = serde_json::to_value(credits)
        .map_err(|error| format!("could not encode artist credits: {error}"))?;
    cache
        .as_object_mut()
        .and_then(|object| object.get_mut("overrides"))
        .and_then(serde_json::Value::as_object_mut)
        .ok_or_else(|| "artist-credits overrides map is unavailable".to_owned())?
        .insert(key.to_owned(), value);
    save_json(path, &cache)
}

fn progress_path(credits_path: &Path) -> PathBuf {
    credits_path.with_extension("enrich-progress.json")
}

fn load_progress(path: &Path) -> Progress {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn cache_keys(cache: &serde_json::Value) -> HashSet<String> {
    let mut keys = HashSet::new();
    for field in ["entries", "overrides"] {
        if let Some(map) = cache.get(field).and_then(serde_json::Value::as_object) {
            keys.extend(map.keys().cloned());
        }
    }
    keys
}

fn progress_skips(key: &str, progress: &Progress, now: u64) -> bool {
    if progress.no_match.iter().any(|existing| existing == key)
        || progress.cancelled.iter().any(|existing| existing == key)
    {
        return true;
    }
    progress.failed.get(key).is_some_and(|attempt| {
        now.saturating_sub(attempt.last_attempt_unix)
            < FAILURE_COOLDOWN_SECS.saturating_mul(u64::from(attempt.retries.max(1)))
    })
}

fn plan_albums(
    tracks: &[Track],
    cache: &serde_json::Value,
    progress: &Progress,
    now: u64,
    limit: usize,
) -> Vec<AlbumPlan> {
    let known = cache_keys(cache);
    let mut groups: Vec<AlbumPlan> = Vec::new();
    for track in tracks {
        let album = track.album.trim();
        let raw_artist = track.raw_artist.trim();
        let title = track.title.trim();
        if album.is_empty() || raw_artist.is_empty() || title.is_empty() {
            continue;
        }
        let album_artist = track.album_artist.trim();
        let artist = if album_artist.is_empty() {
            raw_artist.to_owned()
        } else {
            album_artist.to_owned()
        };
        let key = credit_key(raw_artist, title, album);
        let pending = !known.contains(&key) && !progress_skips(&key, progress, now);
        if !pending {
            continue;
        }
        let priority_date = track.date_added.clone().unwrap_or_default();
        let priority_id = track.id.0;
        if let Some(group) = groups.iter_mut().find(|group| {
            group.artist.eq_ignore_ascii_case(&artist) && group.album.eq_ignore_ascii_case(album)
        }) {
            group.tracks.push(track.clone());
            if priority_date > group.priority_date {
                group.priority_date = priority_date;
            }
            group.priority_id = group.priority_id.max(priority_id);
        } else {
            groups.push(AlbumPlan {
                artist,
                album: album.to_owned(),
                tracks: vec![track.clone()],
                priority_date,
                priority_id,
            });
        }
    }
    // Include already-resolved sibling tracks so the release can be matched
    // against the whole local album, then drop groups with nothing pending.
    for group in &mut groups {
        for track in tracks {
            let album = track.album.trim();
            let title = track.title.trim();
            let raw_artist = track.raw_artist.trim();
            if album.is_empty() || title.is_empty() || raw_artist.is_empty() {
                continue;
            }
            let key = credit_key(raw_artist, title, album);
            if progress_skips(&key, progress, now) {
                continue;
            }
            let belongs = if track.album_artist.trim().is_empty() {
                raw_artist.eq_ignore_ascii_case(&group.artist)
            } else {
                track
                    .album_artist
                    .trim()
                    .eq_ignore_ascii_case(&group.artist)
            };
            if belongs
                && album.eq_ignore_ascii_case(&group.album)
                && !group.tracks.iter().any(|existing| existing.id == track.id)
            {
                group.tracks.push(track.clone());
            }
        }
    }
    groups.sort_by(|left, right| {
        right
            .priority_date
            .cmp(&left.priority_date)
            .then_with(|| right.priority_id.cmp(&left.priority_id))
            .then_with(|| left.artist.cmp(&right.artist))
            .then_with(|| left.album.cmp(&right.album))
    });
    groups.truncate(limit);
    groups
}

fn merge_entries(
    cache: &mut serde_json::Value,
    entries: &[ResolvedCreditEntry],
) -> Result<usize, String> {
    let object = cache
        .as_object_mut()
        .ok_or_else(|| "artist-credits cache root is not an object".to_owned())?;
    let overrides = object
        .get("overrides")
        .and_then(serde_json::Value::as_object)
        .cloned()
        .unwrap_or_default();
    let entries_map = object
        .entry("entries".to_owned())
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()
        .ok_or_else(|| "artist-credits entries is not an object".to_owned())?;
    let mut added = 0usize;
    for entry in entries {
        if overrides.contains_key(&entry.key) || entries_map.contains_key(&entry.key) {
            continue;
        }
        let value = serde_json::to_value(&entry.credits)
            .map_err(|error| format!("could not encode resolved credits: {error}"))?;
        entries_map.insert(entry.key.clone(), value);
        added += 1;
    }
    Ok(added)
}

fn enrich(
    tracks: &[Track],
    credits_path: &Path,
    stop: &AtomicBool,
    added: &mut usize,
    albums_checked: &mut usize,
    albums_matched: &mut usize,
) -> Result<(), String> {
    let mut cache = load_cache(credits_path)?;
    let progress_file = progress_path(credits_path);
    let mut progress = load_progress(&progress_file);
    let now = unix_now();
    let groups = plan_albums(tracks, &cache, &progress, now, MAX_ALBUMS_PER_RUN);
    for group in groups {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        *albums_checked += 1;
        let inputs: Vec<AlbumCreditTrack> = group
            .tracks
            .iter()
            .map(|track| AlbumCreditTrack {
                raw_artist: track.raw_artist.clone(),
                title: track.title.clone(),
                track_number: track.track_number,
                duration_ms: track.duration_ms,
            })
            .collect();
        match eternal_sync::resolve_album_artist_credits(&group.artist, &group.album, &inputs) {
            Ok(Some(entries)) => {
                *albums_matched += 1;
                let inserted = merge_entries(&mut cache, &entries)?;
                *added += inserted;
                save_json(credits_path, &cache)?;
                for track in &group.tracks {
                    let key = credit_key(
                        track.raw_artist.trim(),
                        track.title.trim(),
                        track.album.trim(),
                    );
                    progress.no_match.retain(|existing| existing != &key);
                }
                crate::diagnostics::log(
                    "metadata",
                    &format!(
                        "performer credits resolved for {} - {} ({inserted} new)",
                        group.artist, group.album
                    ),
                );
            }
            Ok(None) => {
                for track in &group.tracks {
                    let key = credit_key(
                        track.raw_artist.trim(),
                        track.title.trim(),
                        track.album.trim(),
                    );
                    if !progress.no_match.iter().any(|existing| existing == &key) {
                        progress.no_match.push(key);
                    }
                }
                crate::diagnostics::log(
                    "metadata",
                    &format!(
                        "no unambiguous release for {} - {}",
                        group.artist, group.album
                    ),
                );
            }
            Err(error) => {
                for track in &group.tracks {
                    let key = credit_key(
                        track.raw_artist.trim(),
                        track.title.trim(),
                        track.album.trim(),
                    );
                    let attempt = progress.failed.entry(key.clone()).or_default();
                    attempt.retries = attempt.retries.saturating_add(1);
                    attempt.last_attempt_unix = unix_now();
                    attempt.last_error = error.clone();
                    if attempt.retries >= MAX_FAILURE_ATTEMPTS
                        && !progress.cancelled.iter().any(|existing| existing == &key)
                    {
                        progress.cancelled.push(key);
                    }
                }
                save_json(
                    &progress_file,
                    &serde_json::to_value(&progress).map_err(|error| error.to_string())?,
                )?;
                crate::diagnostics::log(
                    "metadata",
                    &format!(
                        "performer credit lookup failed for {} - {}: {error}",
                        group.artist, group.album
                    ),
                );
                return Err(error);
            }
        }
        save_json(
            &progress_file,
            &serde_json::to_value(&progress).map_err(|error| error.to_string())?,
        )?;
    }
    save_json(
        &progress_file,
        &serde_json::to_value(&progress).map_err(|error| error.to_string())?,
    )?;
    Ok(())
}

/// Run one bounded background enrichment pass.
pub fn spawn(
    tracks: Vec<Track>,
    credits_path: PathBuf,
    stop: Arc<AtomicBool>,
    sender: mpsc::Sender<Update>,
) {
    std::thread::spawn(move || {
        let mut added = 0usize;
        let mut albums_checked = 0usize;
        let mut albums_matched = 0usize;
        let error = enrich(
            &tracks,
            &credits_path,
            &stop,
            &mut added,
            &mut albums_checked,
            &mut albums_matched,
        )
        .err();
        let _ = sender.send(Update::Finished {
            added,
            albums_checked,
            albums_matched,
            error,
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eternal_core::artist_credits::{ArtistCredit, ArtistCredits, CreditRole, CreditSource};

    fn track(id: u64, title: &str, added: Option<&str>) -> Track {
        Track {
            id: TrackId(id),
            raw_artist: "Lisa".into(),
            title: title.into(),
            album: "Alter Ego (Deluxe Edition)".into(),
            album_artist: "Lisa".into(),
            track_number: Some(id as u32),
            duration_ms: Some(180_000),
            date_added: added.map(str::to_owned),
        }
    }

    fn credits() -> ArtistCredits {
        ArtistCredits::from_resolved(
            "Lisa",
            vec![
                ArtistCredit {
                    name: "LISA".into(),
                    credited_name: "LISA".into(),
                    artist_mbid: Some("lisa".into()),
                    join_phrase: " feat. ".into(),
                    role: CreditRole::Main,
                    source: CreditSource::MusicBrainz,
                },
                ArtistCredit {
                    name: "Doja Cat".into(),
                    credited_name: "Doja Cat".into(),
                    artist_mbid: Some("doja".into()),
                    join_phrase: String::new(),
                    role: CreditRole::Featured,
                    source: CreditSource::MusicBrainz,
                },
            ],
        )
    }

    #[test]
    fn planning_prioritizes_new_albums_and_skips_cached_or_known_misses() {
        let mut cache = ensure_cache_shape(serde_json::json!({}));
        let existing = credit_key("Lisa", "Rockstar", "Alter Ego (Deluxe Edition)");
        let entries = merge_entries(
            &mut cache,
            &[ResolvedCreditEntry {
                key: existing,
                credits: credits(),
            }],
        )
        .unwrap();
        assert_eq!(entries, 1);
        let mut progress = Progress::default();
        progress.no_match.push(credit_key(
            "Lisa",
            "Elastigirl",
            "Alter Ego (Deluxe Edition)",
        ));
        let tracks = vec![
            track(1, "Rockstar", Some("2026-01-01T00:00:00Z")),
            track(2, "Elastigirl", Some("2026-01-02T00:00:00Z")),
            track(3, "Born Again", Some("2026-02-01T00:00:00Z")),
        ];
        let plans = plan_albums(&tracks, &cache, &progress, 100, 12);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].album, "Alter Ego (Deluxe Edition)");
        assert!(plans[0]
            .tracks
            .iter()
            .any(|track| track.title == "Born Again"));
        assert!(plans[0]
            .tracks
            .iter()
            .any(|track| track.title == "Rockstar"));
        assert!(plans[0]
            .tracks
            .iter()
            .all(|track| track.title != "Elastigirl"));
    }

    #[test]
    fn user_credit_override_preserves_resolver_entries_and_wins() {
        let directory =
            std::env::temp_dir().join(format!("eternal-credit-override-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("artist-credits.json");
        std::fs::write(
            &path,
            serde_json::json!({
                "version": 1,
                "entries": {"unrelated": {"raw_artist": "Keep"}},
                "overrides": {"old": {"raw_artist": "Old"}},
                "extra": true
            })
            .to_string(),
        )
        .unwrap();
        let key = credit_key("Dua Lipa;Ang\u{00e8}le", "Fever", "Fever");
        let credits =
            eternal_core::artist_credits::ArtistCredits::from_local("Dua Lipa;Ang\u{00e8}le")
                .with_collaborator_separator("x");
        set_user_credit_override(&path, &key, &credits).unwrap();
        let cache: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(cache["entries"]["unrelated"]["raw_artist"], "Keep");
        assert_eq!(cache["overrides"]["old"]["raw_artist"], "Old");
        assert_eq!(
            cache["overrides"][&key]["display_credit"],
            "Dua Lipa x Ang\u{00e8}le"
        );
        assert_eq!(cache["extra"], true);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn merging_never_overwrites_an_existing_entry_or_user_override() {
        let key = credit_key("Lisa", "Born Again", "Alter Ego (Deluxe Edition)");
        let mut cache = ensure_cache_shape(serde_json::json!({
            "version": 1,
            "entries": {"unrelated": {"raw_artist": "Keep"}},
            "overrides": {key.clone(): {"raw_artist": "User"}},
            "extra": true
        }));
        let added = merge_entries(
            &mut cache,
            &[ResolvedCreditEntry {
                key: key.clone(),
                credits: credits(),
            }],
        )
        .unwrap();
        assert_eq!(added, 0);
        assert_eq!(cache["entries"]["unrelated"]["raw_artist"], "Keep");
        assert_eq!(cache["overrides"][key]["raw_artist"], "User");
        assert_eq!(cache["extra"], true);
    }
}
