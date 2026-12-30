use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::{NameStat, PlatformStat, TrackStat};

pub const CAPTURE_PROTOCOL_VERSION: &str = "listening-capture-v2";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CoverageInfo {
    pub start: Option<String>,
    pub end: Option<String>,
    pub data_cutoff: String,
    pub capture_protocol_version: String,
    pub qualification_rule_versions: Vec<String>,
    pub qualified_events: u64,
    pub unqualified_sessions: u64,
    pub interrupted_sessions: u64,
    pub unknown_platform_events: u64,
    pub missing_offset_events: u64,
    pub unresolved_events: u64,
    pub unknown_genre_events: u64,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PeriodTotals {
    pub plays: u64,
    pub audible_ms: u64,
    pub unique_tracks: u64,
    pub unique_artists: u64,
    pub unique_albums: u64,
    pub active_days: u64,
    pub longest_streak_days: u64,
    pub completed_plays: u64,
    pub skipped_sessions: u64,
    pub partial_sessions: u64,
    pub new_tracks: u64,
    pub new_artists: u64,
    pub new_albums: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListeningPeriodReport {
    pub period_kind: String,
    pub period_key: String,
    pub timezone: String,
    pub local_offset_minutes: Option<i32>,
    pub coverage: CoverageInfo,
    pub totals: PeriodTotals,
    pub platforms: Vec<PlatformStat>,
    pub sources: Vec<NameStat>,
    pub top_tracks: Vec<TrackStat>,
    pub top_artists: Vec<NameStat>,
    pub top_albums: Vec<NameStat>,
    pub top_genres: Vec<NameStat>,
    pub days: Vec<DayStat>,
    pub weekdays: Vec<NameStat>,
    pub hours: Vec<NameStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DayStat {
    pub date: String,
    pub plays: u64,
    pub audible_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YearReviewSnapshot {
    pub year_review_id: String,
    pub year: i32,
    pub timezone: String,
    pub coverage_start: Option<String>,
    pub coverage_end: Option<String>,
    pub data_cutoff: String,
    pub qualification_rule_versions: String,
    pub generated_at: String,
    pub schema_version: i64,
    pub report: ListeningPeriodReport,
}

#[derive(Debug, Clone)]
struct EventRow {
    event_id: String,
    recording_id: Option<String>,
    library_id: String,
    library_entry_id: Option<String>,
    started_at: String,
    _ended_at: Option<String>,
    audible_ms: u64,
    qualification_state: String,
    end_reason: String,
    platform: String,
    local_offset_minutes: Option<i32>,
    source_kind: String,
    title: String,
    artist: String,
    album: String,
    genre: Option<String>,
}

pub fn build_period_report(
    conn: &Connection,
    period_kind: &str,
    period_key: &str,
    timezone: &str,
    local_offset_minutes: Option<i32>,
    start_utc: &str,
    end_utc: &str,
    cutoff: &str,
) -> Result<ListeningPeriodReport> {
    let mut stmt = conn.prepare(
        "SELECT e.event_id, e.recording_id, e.library_id, e.library_entry_id, e.started_at, e.ended_at, e.audible_ms,
                e.qualification_state, e.end_reason, COALESCE(e.platform,'unknown'), e.local_offset_minutes,
                COALESCE(e.source_kind,'unknown'),
                COALESCE(s.title,''), COALESCE(s.artist,''), COALESCE(s.album,''), s.genre
         FROM listen_events e
         LEFT JOIN metadata_snapshots s ON s.metadata_snapshot_id = e.metadata_snapshot_id
         WHERE e.started_at >= ?1 AND e.started_at < ?2
         ORDER BY e.started_at",
    )?;
    let rows = stmt.query_map(params![start_utc, end_utc], |row| {
        Ok(EventRow {
            event_id: row.get(0)?,
            recording_id: row.get(1)?,
            library_id: row.get(2)?,
            library_entry_id: row.get(3)?,
            started_at: row.get(4)?,
            _ended_at: row.get(5)?,
            audible_ms: row.get::<_, i64>(6)?.max(0) as u64,
            qualification_state: row.get(7)?,
            end_reason: row.get(8)?,
            platform: row.get(9)?,
            local_offset_minutes: row.get(10)?,
            source_kind: row.get(11)?,
            title: row.get(12)?,
            artist: row.get(13)?,
            album: row.get(14)?,
            genre: row.get(15)?,
        })
    })?;

    let mut qualified = Vec::new();
    let mut unqualified = 0u64;
    let mut unknown_platform_events = 0u64;
    let mut missing_offset_events = 0u64;
    let mut unresolved_events = 0u64;
    let mut unknown_genre_events = 0u64;
    let mut completed_plays = 0u64;
    let mut skipped_sessions = 0u64;
    let mut partial_sessions = 0u64;

    for row in rows {
        let row = row?;
        if row.qualification_state != "qualified" {
            unqualified += 1;
            continue;
        }
        let offset = row.local_offset_minutes.or(local_offset_minutes);
        let local_date = local_date_for(&row.started_at, offset)
            .unwrap_or_else(|| row.started_at.chars().take(10).collect());
        if !local_date_matches(period_kind, period_key, &local_date) {
            continue;
        }
        qualified.push(row);
    }

    let mut tracks: HashMap<String, TrackStat> = HashMap::new();
    let mut artists: HashMap<String, NameStat> = HashMap::new();
    let mut albums: HashMap<String, NameStat> = HashMap::new();
    let mut genres: HashMap<String, NameStat> = HashMap::new();
    let mut platforms: HashMap<String, PlatformStat> = HashMap::new();
    let mut sources: HashMap<String, NameStat> = HashMap::new();
    let mut days: BTreeMap<String, DayStat> = BTreeMap::new();
    let mut weekdays: HashMap<String, NameStat> = HashMap::new();
    let mut hours: HashMap<String, NameStat> = HashMap::new();
    let mut unique_tracks: BTreeSet<String> = BTreeSet::new();
    let mut unique_artists: BTreeSet<String> = BTreeSet::new();
    let mut unique_albums: BTreeSet<String> = BTreeSet::new();
    let mut track_first_seen: HashMap<String, bool> = HashMap::new();
    let mut artist_first_seen: HashMap<String, bool> = HashMap::new();
    let mut album_first_seen: HashMap<String, bool> = HashMap::new();

    let mut total_audible = 0u64;
    for row in &qualified {
        total_audible += row.audible_ms;
        if row.platform == "unknown" {
            unknown_platform_events += 1;
        }
        if row.local_offset_minutes.is_none() {
            missing_offset_events += 1;
        }
        if row.recording_id.is_none() {
            unresolved_events += 1;
        }
        match row.end_reason.as_str() {
            "completed" => completed_plays += 1,
            "skipped" => skipped_sessions += 1,
            _ => partial_sessions += 1,
        }
        let key = row
            .recording_id
            .clone()
            .or_else(|| {
                row.library_entry_id
                    .as_ref()
                    .map(|e| format!("{}\0{}", row.library_id, e))
            })
            .unwrap_or_else(|| row.event_id.clone());
        unique_tracks.insert(key.clone());
        track_first_seen
            .entry(key.clone())
            .or_insert_with(|| first_seen_before(conn, "track", &row, start_utc).unwrap_or(false));
        let track = tracks.entry(key).or_insert_with(|| TrackStat {
            recording_id: row.recording_id.clone(),
            title: if row.title.trim().is_empty() {
                "Unknown track".to_owned()
            } else {
                row.title.clone()
            },
            artist: row.artist.clone(),
            album: row.album.clone(),
            genre: row.genre.clone(),
            plays: 0,
            audible_ms: 0,
        });
        track.plays += 1;
        track.audible_ms += row.audible_ms;

        let artist_name = if row.artist.trim().is_empty() {
            "Unknown artist"
        } else {
            row.artist.trim()
        };
        let artist_key = artist_name.to_ascii_lowercase();
        unique_artists.insert(artist_key.clone());
        artist_first_seen
            .entry(artist_key.clone())
            .or_insert_with(|| first_seen_before(conn, "artist", &row, start_utc).unwrap_or(false));
        add_name(&mut artists, artist_name, row.audible_ms);

        let album_name = if row.album.trim().is_empty() {
            "Unknown album"
        } else {
            row.album.trim()
        };
        let album_key = format!(
            "{}\0{}",
            row.artist.trim().to_ascii_lowercase(),
            album_name.to_ascii_lowercase()
        );
        unique_albums.insert(album_key.clone());
        album_first_seen
            .entry(album_key.clone())
            .or_insert_with(|| first_seen_before(conn, "album", &row, start_utc).unwrap_or(false));
        add_name(&mut albums, album_name, row.audible_ms);

        let mut found_genre = false;
        if let Some(g) = &row.genre {
            for part in g.split(';').map(|p| p.trim()).filter(|p| !p.is_empty()) {
                add_name(&mut genres, part, row.audible_ms);
                found_genre = true;
            }
        }
        if !found_genre {
            unknown_genre_events += 1;
        }

        let p = platforms
            .entry(row.platform.clone())
            .or_insert_with(|| PlatformStat {
                platform: row.platform.clone(),
                plays: 0,
                audible_ms: 0,
            });
        p.plays += 1;
        p.audible_ms += row.audible_ms;
        add_name(
            &mut sources,
            if row.source_kind.trim().is_empty() {
                "unknown"
            } else {
                row.source_kind.trim()
            },
            row.audible_ms,
        );

        let offset = row.local_offset_minutes.or(local_offset_minutes);
        let local_date = local_date_for(&row.started_at, offset)
            .unwrap_or_else(|| row.started_at.chars().take(10).collect());
        let day = days.entry(local_date.clone()).or_insert_with(|| DayStat {
            date: local_date.clone(),
            plays: 0,
            audible_ms: 0,
        });
        day.plays += 1;
        day.audible_ms += row.audible_ms;

        if let Some((wd, hour)) = weekday_hour_for(&row.started_at, offset) {
            add_name(&mut weekdays, &wd, row.audible_ms);
            add_name(&mut hours, &hour, row.audible_ms);
        }
    }

    let mut top_tracks: Vec<TrackStat> = tracks.into_values().collect();
    sort_tracks(&mut top_tracks);
    top_tracks.truncate(10);
    let mut top_artists: Vec<NameStat> = artists.into_values().collect();
    sort_names(&mut top_artists);
    top_artists.truncate(10);
    let mut top_albums: Vec<NameStat> = albums.into_values().collect();
    sort_names(&mut top_albums);
    top_albums.truncate(10);
    let mut top_genres: Vec<NameStat> = genres.into_values().collect();
    sort_names(&mut top_genres);
    top_genres.truncate(10);
    let mut platforms: Vec<PlatformStat> = platforms.into_values().collect();
    platforms.sort_by(|a, b| {
        b.plays
            .cmp(&a.plays)
            .then_with(|| b.audible_ms.cmp(&a.audible_ms))
            .then_with(|| a.platform.cmp(&b.platform))
    });
    let mut sources: Vec<NameStat> = sources.into_values().collect();
    sort_names(&mut sources);
    let mut weekdays: Vec<NameStat> = weekdays.into_values().collect();
    weekdays.sort_by(|a, b| weekday_order(&a.name).cmp(&weekday_order(&b.name)));
    let mut hours: Vec<NameStat> = hours.into_values().collect();
    hours.sort_by(|a, b| a.name.cmp(&b.name));

    let longest_streak_days = longest_streak(days.keys().cloned().collect());
    let new_tracks = track_first_seen.values().filter(|v| !**v).count() as u64;
    let new_artists = artist_first_seen.values().filter(|v| !**v).count() as u64;
    let new_albums = album_first_seen.values().filter(|v| !**v).count() as u64;

    let mut limitations = Vec::new();
    if unknown_platform_events > 0 {
        limitations.push(format!(
            "{unknown_platform_events} qualified events have unknown platform attribution"
        ));
    }
    if missing_offset_events > 0 {
        limitations.push(format!("{missing_offset_events} qualified events are missing local UTC offset; local-day placement may be approximate"));
    }
    if unresolved_events > 0 {
        limitations.push(format!(
            "{unresolved_events} qualified events are not resolved to a stable recording identity"
        ));
    }
    if unknown_genre_events > 0 {
        limitations.push(format!(
            "{unknown_genre_events} qualified events have no genre metadata"
        ));
    }
    limitations.push(
        "Imported XML play counts are excluded; only recorded listen events are included."
            .to_owned(),
    );

    Ok(ListeningPeriodReport {
        period_kind: period_kind.to_owned(),
        period_key: period_key.to_owned(),
        timezone: timezone.to_owned(),
        local_offset_minutes,
        coverage: CoverageInfo {
            start: Some(start_utc.to_owned()),
            end: Some(end_utc.to_owned()),
            data_cutoff: cutoff.to_owned(),
            capture_protocol_version: CAPTURE_PROTOCOL_VERSION.to_owned(),
            qualification_rule_versions: vec!["1".to_owned()],
            qualified_events: qualified.len() as u64,
            unqualified_sessions: unqualified,
            interrupted_sessions: 0,
            unknown_platform_events,
            missing_offset_events,
            unresolved_events,
            unknown_genre_events,
            limitations,
        },
        totals: PeriodTotals {
            plays: qualified.len() as u64,
            audible_ms: total_audible,
            unique_tracks: unique_tracks.len() as u64,
            unique_artists: unique_artists.len() as u64,
            unique_albums: unique_albums.len() as u64,
            active_days: days.len() as u64,
            longest_streak_days,
            completed_plays,
            skipped_sessions,
            partial_sessions,
            new_tracks,
            new_artists,
            new_albums,
        },
        platforms,
        sources,
        top_tracks,
        top_artists,
        top_albums,
        top_genres,
        days: days.into_values().collect(),
        weekdays,
        hours,
    })
}

fn add_name(names: &mut HashMap<String, NameStat>, name: &str, audible_ms: u64) {
    let entry = names.entry(name.to_owned()).or_insert_with(|| NameStat {
        name: name.to_owned(),
        plays: 0,
        audible_ms: 0,
    });
    entry.plays += 1;
    entry.audible_ms += audible_ms;
}
fn sort_tracks(tracks: &mut [TrackStat]) {
    tracks.sort_by(|a, b| {
        b.plays
            .cmp(&a.plays)
            .then_with(|| b.audible_ms.cmp(&a.audible_ms))
            .then_with(|| a.title.cmp(&b.title))
    });
}
fn sort_names(names: &mut [NameStat]) {
    names.sort_by(|a, b| {
        b.plays
            .cmp(&a.plays)
            .then_with(|| b.audible_ms.cmp(&a.audible_ms))
            .then_with(|| a.name.cmp(&b.name))
    });
}
fn weekday_order(name: &str) -> i32 {
    match name {
        "Mon" => 0,
        "Tue" => 1,
        "Wed" => 2,
        "Thu" => 3,
        "Fri" => 4,
        "Sat" => 5,
        "Sun" => 6,
        _ => 9,
    }
}

fn local_date_matches(period_kind: &str, period_key: &str, local_date: &str) -> bool {
    match period_kind {
        "year" => local_date.starts_with(&format!("{}-", period_key)),
        "month" => local_date.starts_with(period_key),
        "day" => local_date == period_key,
        "week" => {
            if let (Some((y, m, d)), Some((sy, sm, sd))) =
                (parse_date(local_date), parse_date(period_key))
            {
                let a = days_from_civil(y, m, d);
                let s = days_from_civil(sy, sm, sd);
                a >= s && a < s + 7
            } else {
                true
            }
        }
        "season" => {
            let parts: Vec<&str> = period_key.split('-').collect();
            if parts.len() != 2 {
                return true;
            }
            let y = parts[0];

            match parts[1] {
                "winter" => {
                    local_date.starts_with(&format!("{}-12", y))
                        || local_date
                            .starts_with(&format!("{:04}-01", y.parse::<i32>().unwrap_or(0) + 1))
                        || local_date
                            .starts_with(&format!("{:04}-02", y.parse::<i32>().unwrap_or(0) + 1))
                }
                "spring" => {
                    local_date.starts_with(&format!("{}-03", y))
                        || local_date.starts_with(&format!("{}-04", y))
                        || local_date.starts_with(&format!("{}-05", y))
                }
                "summer" => {
                    local_date.starts_with(&format!("{}-06", y))
                        || local_date.starts_with(&format!("{}-07", y))
                        || local_date.starts_with(&format!("{}-08", y))
                }
                "autumn" | "fall" => {
                    local_date.starts_with(&format!("{}-09", y))
                        || local_date.starts_with(&format!("{}-10", y))
                        || local_date.starts_with(&format!("{}-11", y))
                }
                _ => true,
            }
        }
        _ => true,
    }
}

fn first_seen_before(
    conn: &Connection,
    kind: &str,
    row: &EventRow,
    start_utc: &str,
) -> Result<bool> {
    let exists: Option<i64> = match kind {
        "track" => {
            if let Some(rid) = &row.recording_id {
                conn.query_row(
                    "SELECT 1 FROM listen_events WHERE recording_id=?1 AND started_at < ?2 LIMIT 1",
                    params![rid, start_utc],
                    |r| r.get(0),
                )
                .optional()?
            } else if let Some(entry) = &row.library_entry_id {
                conn.query_row("SELECT 1 FROM listen_events WHERE library_id=?1 AND library_entry_id=?2 AND started_at < ?3 LIMIT 1", params![row.library_id, entry, start_utc], |r| r.get(0)).optional()?
            } else {
                None
            }
        }
        "artist" => {
            let name = row.artist.trim().to_ascii_lowercase();
            conn.query_row("SELECT 1 FROM listen_events e LEFT JOIN metadata_snapshots s ON s.metadata_snapshot_id=e.metadata_snapshot_id WHERE lower(trim(COALESCE(s.artist,'')))=?1 AND e.started_at < ?2 LIMIT 1", params![name, start_utc], |r| r.get(0)).optional()?
        }
        "album" => {
            let album = row.album.trim().to_ascii_lowercase();
            let artist = row.artist.trim().to_ascii_lowercase();
            conn.query_row("SELECT 1 FROM listen_events e LEFT JOIN metadata_snapshots s ON s.metadata_snapshot_id=e.metadata_snapshot_id WHERE lower(trim(COALESCE(s.album,'')))=?1 AND lower(trim(COALESCE(s.artist,'')))=?2 AND e.started_at < ?3 LIMIT 1", params![album, artist, start_utc], |r| r.get(0)).optional()?
        }
        _ => None,
    };
    Ok(exists.is_some())
}

fn local_date_for(started_at: &str, offset_minutes: Option<i32>) -> Option<String> {
    let offset = offset_minutes?;
    let (y, m, d, hh, mm, ss) = parse_utc(started_at)?;
    let total = days_from_civil(y, m, d) * 86_400
        + (hh as i64) * 3_600
        + (mm as i64) * 60
        + (ss as i64)
        + (offset as i64) * 60;
    let day = total.div_euclid(86_400);
    let (yy, mo, dd) = civil_from_days(day);
    Some(format!("{yy:04}-{mo:02}-{dd:02}"))
}

fn weekday_hour_for(started_at: &str, offset_minutes: Option<i32>) -> Option<(String, String)> {
    let offset = offset_minutes.unwrap_or(0);
    let (y, m, d, hh, mm, ss) = parse_utc(started_at)?;
    let total = days_from_civil(y, m, d) * 86_400
        + (hh as i64) * 3_600
        + (mm as i64) * 60
        + (ss as i64)
        + (offset as i64) * 60;
    let day = total.div_euclid(86_400);
    let sod = total.rem_euclid(86_400);
    let hour = sod / 3600;
    let wd = match (day + 4).rem_euclid(7) {
        0 => "Sun",
        1 => "Mon",
        2 => "Tue",
        3 => "Wed",
        4 => "Thu",
        5 => "Fri",
        6 => "Sat",
        _ => "Sun",
    };
    Some((wd.to_owned(), format!("{hour:02}")))
}

fn longest_streak(days: Vec<String>) -> u64 {
    if days.is_empty() {
        return 0;
    }
    let mut best = 1u64;
    let mut cur = 1u64;
    for w in days.windows(2) {
        if let (Some(a), Some(b)) = (parse_date(&w[0]), parse_date(&w[1])) {
            let da = days_from_civil(a.0, a.1, a.2);
            let db = days_from_civil(b.0, b.1, b.2);
            if db == da + 1 {
                cur += 1;
                best = best.max(cur);
            } else if db != da {
                cur = 1;
            }
        }
    }
    best
}
fn parse_date(s: &str) -> Option<(i32, u32, u32)> {
    let mut p = s.split('-');
    Some((
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
    ))
}
fn parse_utc(s: &str) -> Option<(i32, u32, u32, u32, u32, u32)> {
    let t = s.trim().trim_end_matches('Z');
    let (date, time) = t.split_once('T')?;
    let mut dp = date.split('-');
    let y = dp.next()?.parse().ok()?;
    let m = dp.next()?.parse().ok()?;
    let d = dp.next()?.parse().ok()?;
    let time = time.split('.').next().unwrap_or(time);
    let mut tp = time.split(':');
    let hh = tp.next()?.parse().ok()?;
    let mm = tp.next()?.parse().ok()?;
    let ss = tp.next()?.parse().ok()?;
    Some((y, m, d, hh, mm, ss))
}
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y - (m <= 2) as i32;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era as i64) * 146_097 + (doe as i64) - 719_468
}
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i32) + (era as i32) * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + (m <= 2) as i32, m, d)
}
