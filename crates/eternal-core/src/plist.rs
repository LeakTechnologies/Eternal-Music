//! Read-only import of `iTunes Music Library.xml`.
//!
//! Schema reference: [`../../docs/library-format-decision.md`](../../docs/library-format-decision.md)
//!
//! Every field is optional. A key that iTunes did not write stays `None` rather than
//! becoming a default, so the import never invents data.

use std::path::PathBuf;

use anyhow::{Context, Result};
use plist::Value;

use crate::model::{
    normalize_title_aliases, Library, Membership, PersistentId, Playlist, PlaylistId, Rating,
    TitleAlias, Track, TrackId,
};

/// Convert `file://localhost/C:/Example/Music/x.mp3` (and the `file:///C:/...` variant) into a
/// native path. Returns `None` for anything that is not a local file URL.
///
/// iTunes emits the `localhost` authority and percent-encodes spaces. Windows URLs
/// carry a leading slash before the drive letter (`/C:/...`), which is *not* a valid
/// absolute path on Windows, so that slash must be dropped. Genuine POSIX paths keep
/// their leading slash.
pub fn location_to_path(location: &str) -> Option<PathBuf> {
    let rest = location
        .strip_prefix("file://localhost")
        .or_else(|| location.strip_prefix("file://"))
        .or_else(|| location.strip_prefix("file:"))?;
    // Strip any authority left behind by the URL form.
    let rest = rest.strip_prefix("//").unwrap_or(rest);

    let decoded = percent_decode(rest);
    if decoded.is_empty() {
        return None;
    }

    // `/C:/Example/Music` -> `C:/Example/Music` (drive-letter form only)
    let bytes = decoded.as_bytes();
    let has_drive =
        bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
    let normalized = if has_drive {
        &decoded[1..]
    } else {
        &decoded[..]
    };

    Some(PathBuf::from(normalized))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn get<'a>(dict: &'a plist::Dictionary, key: &str) -> Option<&'a Value> {
    dict.get(key)
}

/// iTunes stores dates in iTunes' own XML date format. `plist::Date::to_xml_format`
/// reproduces the source text, which keeps the original offset and avoids binding
/// Eternal to a specific date library.
fn date_to_string(d: &plist::Date) -> String {
    d.to_xml_format()
}

/// A timestamp in the format iTunes writes into its XML, such as
/// `2026-10-21T23:34:30Z`.
///
/// The core's own date comparison reads that shape, so a date a host writes
/// back has to be in it. The value is UTC, the same form the original writes
/// in its `Play Date UTC` field.
pub fn xml_timestamp(time: std::time::SystemTime) -> String {
    date_to_string(&plist::Date::from(time))
}

/// Days from the Cocoa epoch (1904-01-01) to the Unix epoch (1970-01-01).
const COCOA_TO_UNIX_DAYS: i64 = 24_107;

/// Convert seconds since the Cocoa epoch to an ISO 8601 instant shaped like
/// [`date_to_string`].
///
/// iTunes writes `Play Date` as an integer count of seconds from the Cocoa
/// epoch, holding *local* time. Verified against the reference library:
/// `Play Date` 3874831448 resolves to 2026-10-14T14:04:08Z, the same instant as
/// the sibling `Play Date UTC` 2026-10-14T18:04:08Z on a UTC+4 machine.
///
/// `Play Date UTC` is preferred when present; this is the fallback for libraries
/// that only carry the integer, and without it the field would import as the
/// literal string "3874831448".
fn cocoa_epoch_to_string(seconds: i64) -> Option<String> {
    let secs = seconds.checked_sub(COCOA_TO_UNIX_DAYS * 86_400)?;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days)?;
    Some(format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    ))
}

/// Days since 1970-01-01 to a civil (year, month, day). Howard Hinnant's
/// algorithm, which is exact for the whole proleptic Gregorian range.
fn civil_from_days(days: i64) -> Option<(i64, u32, u32)> {
    let z = days.checked_add(719_468)?;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe.checked_add(era.checked_mul(400)?)?;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    Some((if m <= 2 { y + 1 } else { y }, m, d))
}

/// Recover the leading `YYYYMMDD` ordinal so numeric smart-playlist comparisons work
/// without pulling in a date/time dependency.
fn date_ordinal(d: &plist::Date) -> Option<i64> {
    let digits: String = date_to_string(d)
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    if digits.len() >= 8 {
        digits[..8].parse().ok()
    } else {
        None
    }
}

fn as_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Integer(_) => as_i64(v).map(|n| n.to_string()),
        Value::Boolean(b) => Some(b.to_string()),
        Value::Real(f) => Some(f.to_string()),
        Value::Date(d) => Some(date_to_string(d)),
        _ => None,
    }
}

fn as_i64(v: &Value) -> Option<i64> {
    if let Some(s) = v.as_signed_integer() {
        return Some(s);
    }
    if let Some(u) = v.as_unsigned_integer() {
        return Some(u as i64);
    }
    match v {
        Value::Real(f) => Some(*f as i64),
        Value::Boolean(b) => Some(i64::from(*b)),
        Value::String(s) => s.trim().parse().ok(),
        Value::Date(d) => date_ordinal(d),
        _ => None,
    }
}

fn as_u32(v: &Value) -> Option<u32> {
    as_i64(v).and_then(|x| u32::try_from(x).ok())
}

fn as_u64(v: &Value) -> Option<u64> {
    as_i64(v).and_then(|x| u64::try_from(x).ok())
}

fn as_bool(v: &Value) -> Option<bool> {
    v.as_boolean()
}

fn as_rating(v: &Value) -> Option<Rating> {
    as_i64(v).and_then(|x| u8::try_from(x.clamp(0, 100)).ok())
}

/// iTunes stores persistent IDs as 16 hex digits, sometimes with a leading zero run.
fn parse_persistent_id(v: &Value) -> Option<PersistentId> {
    let s = match v {
        Value::String(s) => s.clone(),
        _ => {
            let n = v
                .as_unsigned_integer()
                .or_else(|| v.as_signed_integer().map(|x| x as u64))?;
            format!("{n:016X}")
        }
    };
    let trimmed = s.trim().trim_start_matches('0');
    let padded = format!("{:0>16}", trimmed);
    u64::from_str_radix(&padded, 16).ok().map(PersistentId)
}

fn parse_track(id: TrackId, d: &plist::Dictionary) -> Track {
    let mut t = Track {
        track_id: id,
        ..Default::default()
    };
    t.media.from_itunes_xml = true;
    match d.get("Compilation") {
        Some(Value::Boolean(value)) => t.media.compilation = Some(*value),
        Some(_) => {
            t.media.compilation_diagnostic = Some("Invalid XML boolean: Compilation".into());
        }
        None => {}
    }
    // Tolerate the advisory rating other producers write, then let Eternal's
    // own boolean override it. Unrecognised rating text stays unknown.
    if let Some(text) = get(d, "Content Rating").and_then(as_string) {
        match text.trim().to_ascii_lowercase().as_str() {
            "explicit" => t.explicit = Some(true),
            "clean" => t.explicit = Some(false),
            _ => {}
        }
    }
    if let Some(Value::Boolean(value)) = d.get("Explicit") {
        t.explicit = Some(*value);
    }
    for (key, slot) in [
        ("Podcast", &mut t.media.podcast),
        ("Movie", &mut t.media.movie),
        ("Music Video", &mut t.media.music_video),
        ("TV Show", &mut t.media.tv_show),
        ("iTunesU", &mut t.media.itunes_u),
        ("Has Video", &mut t.media.has_video),
        ("Disabled", &mut t.media.disabled),
    ] {
        match d.get(key) {
            Some(Value::Boolean(value)) => *slot = Some(*value),
            Some(_) => t
                .media
                .diagnostics
                .push(format!("Invalid XML boolean: {key}")),
            None => {}
        }
    }

    if let Some(v) = get(d, "Persistent ID") {
        t.persistent_id = parse_persistent_id(v);
    }
    if let Some(v) = get(d, "Name") {
        t.name = as_string(v);
    }
    if let Some(v) = get(d, "Artist") {
        t.artist = as_string(v);
    }
    if let Some(v) = get(d, "Album") {
        t.album = as_string(v);
    }
    if let Some(v) = get(d, "Album Artist") {
        t.album_artist = as_string(v);
    }
    for (key, slot) in [
        ("Sort Name", &mut t.sort_name),
        ("Sort Artist", &mut t.sort_artist),
        ("Sort Album", &mut t.sort_album),
        ("Sort Album Artist", &mut t.sort_album_artist),
        ("Sort Composer", &mut t.sort_composer),
    ] {
        if let Some(v) = get(d, key) {
            *slot = as_string(v);
        }
    }
    if let Some(v) = get(d, "Genre") {
        t.genre = as_string(v);
    }
    if let Some(v) = get(d, "Composer") {
        t.composer = as_string(v);
    }
    if let Some(v) = get(d, "Comment") {
        t.comment = as_string(v);
    }
    if let Some(v) = get(d, "Grouping") {
        t.grouping = as_string(v);
    }
    if let Some(v) = get(d, "Track Number") {
        t.track_number = as_u32(v);
    }
    if let Some(v) = get(d, "Disc Number") {
        t.disc_number = as_u32(v);
    }
    if let Some(v) = get(d, "Year") {
        t.year = as_i64(v).map(|x| x as i32);
    }
    if let Some(v) = get(d, "Release Date") {
        t.release_date = as_string(v);
    }
    if let Some(v) = get(d, "Kind") {
        t.kind = as_string(v);
    }
    if let Some(v) = get(d, "Track Type") {
        t.track_type = as_string(v);
    }
    if let Some(v) = get(d, "Location") {
        t.path = as_string(v);
    }
    if let Some(v) = get(d, "Size") {
        t.size_bytes = as_u64(v);
    }
    if let Some(v) = get(d, "Total Time") {
        t.duration_ms = as_u64(v);
    }
    if let Some(v) = get(d, "Bit Rate") {
        t.bit_rate_kbps = as_u32(v);
    }
    if let Some(v) = get(d, "Sample Rate") {
        t.sample_rate_hz = as_u32(v);
    }
    if let Some(v) = get(d, "Channels") {
        t.channels = as_u32(v).map(|value| value.min(u16::MAX as u32) as u16);
    }
    if let Some(v) = get(d, "Bit Depth") {
        t.bit_depth = as_u32(v).map(|value| value.min(u16::MAX as u32) as u16);
    }
    if let Some(v) = get(d, "Date Added") {
        t.date_added = as_string(v);
    }
    if let Some(v) = get(d, "Date Modified") {
        t.date_modified = as_string(v);
    }
    if let Some(v) = get(d, "Play Date UTC") {
        t.play_date_utc = as_string(v);
    } else if let Some(secs) = get(d, "Play Date").and_then(as_i64) {
        // Cocoa epoch, not Unix and not the 2001 Mac epoch.
        t.play_date_utc = cocoa_epoch_to_string(secs);
    }
    if let Some(v) = get(d, "Play Count") {
        t.play_count = as_u32(v);
    }
    // The export writes the skip date under a bare `Skip Date` key, and its
    // value is UTC even though the key does not say so, unlike `Play Date UTC`.
    // A track that has never been skipped carries neither skip key at all.
    if let Some(v @ Value::Date(_)) = get(d, "Skip Date") {
        t.skip_date_utc = as_string(v);
    }
    if let Some(v) = get(d, "Skip Count") {
        t.skip_count = as_u32(v);
    }
    if let Some(v) = get(d, "Rating") {
        t.rating = as_rating(v);
    }
    t.rating_computed = get(d, "Rating Computed").and_then(as_bool);
    t.rating_updated_at = get(d, "Rating Updated At").and_then(as_u64);
    if let Some(v) = get(d, "Album Rating") {
        t.album_rating = as_rating(v);
    }
    if let Some(Value::Array(items)) = get(d, "Alternate Titles") {
        let parsed: Vec<TitleAlias> = items
            .iter()
            .filter_map(|item| match item {
                Value::Dictionary(entry) => Some(TitleAlias {
                    title: get(entry, "Title")
                        .and_then(as_string)
                        .unwrap_or_default(),
                    language: get(entry, "Language")
                        .and_then(as_string)
                        .unwrap_or_else(|| "und".into()),
                    kind: get(entry, "Kind")
                        .and_then(as_string)
                        .unwrap_or_else(|| "translation".into()),
                    source: get(entry, "Source")
                        .and_then(as_string)
                        .unwrap_or_else(|| "manual".into()),
                }),
                _ => None,
            })
            .collect();
        t.alternate_titles = normalize_title_aliases(&parsed).unwrap_or_default();
    }
    if let Some(v) = get(d, "File Folder Count") {
        t.file_folder_count = as_u32(v);
    }
    if let Some(v) = get(d, "Library Folder Count") {
        t.library_folder_count = as_u32(v);
    }
    if let Some(v) = get(d, "Artwork Count") {
        t.artwork_count = as_u32(v);
    }

    t
}

fn parse_playlist(d: &plist::Dictionary, index: u64) -> Playlist {
    let name = get(d, "Name")
        .and_then(as_string)
        .unwrap_or_else(|| format!("Playlist {}", index));
    let playlist_id = get(d, "Playlist ID")
        .and_then(as_u64)
        .map(PlaylistId)
        .unwrap_or(PlaylistId(index));
    let persistent_id = get(d, "Playlist Persistent ID")
        .and_then(|v| as_string(v).and_then(|s| u64::from_str_radix(s.trim(), 16).ok()));

    // `Playlist Items` is iTunes' cached resolution of the criteria. Without a
    // `Smart Criteria` we treat it as the authoritative explicit list.
    //
    // Each entry is its own dictionary keyed by `Track ID`, not a bare integer:
    //   <key>Playlist Items</key>
    //   <array><dict><key>Track ID</key><integer>183</integer></dict> ...</array>
    // Treating the elements as integers silently yields an empty list.
    let items: Vec<TrackId> = match get(d, "Playlist Items") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|entry| match entry {
                Value::Dictionary(m) => as_u64(m.get("Track ID")?),
                // Tolerate a bare integer in case a producer emits one.
                other => as_u64(other),
            })
            .filter(|id| *id != 0)
            .map(TrackId)
            .collect(),
        _ => Vec::new(),
    };

    let visible = get(d, "Visible").and_then(as_bool).unwrap_or(true);
    let distinguished_kind = get(d, "Distinguished Kind").and_then(as_i64);
    let pinned = get(d, "Eternal Pinned").and_then(as_bool).unwrap_or(false);

    let eternal_extension = get(d, "Eternal Smart Criteria")
        .and_then(as_string)
        .and_then(|text| serde_json::from_str::<crate::model::SmartCriteria>(&text).ok());
    let membership = if let Some(criteria) = eternal_extension {
        Membership::Smart {
            criteria,
            cached: items,
        }
    } else if get(d, "Smart Criteria").is_some() || get(d, "Smart Info").is_some() {
        Membership::Smart {
            criteria: crate::smart_import::import(
                get(d, "Smart Info")
                    .and_then(Value::as_data)
                    .unwrap_or_default(),
                get(d, "Smart Criteria")
                    .and_then(Value::as_data)
                    .unwrap_or_default(),
            ),
            cached: items,
        }
    } else {
        Membership::Explicit(items)
    };

    Playlist {
        playlist_id,
        persistent_id,
        name,
        visible,
        distinguished_kind,
        pinned,
        membership,
    }
}

/// Parse an iTunes XML library plist from disk.
pub fn import_itunes_xml(path: &std::path::Path) -> Result<Library> {
    let bytes =
        std::fs::read(path).with_context(|| format!("reading iTunes XML: {}", path.display()))?;
    let root = Value::from_reader_xml(std::io::Cursor::new(&bytes))
        .with_context(|| format!("parsing iTunes XML: {}", path.display()))?;

    let dict = match root {
        Value::Dictionary(d) => d,
        other => anyhow::bail!("expected a plist dictionary at root, got {other:?}"),
    };

    let mut library = Library::new();
    library.library_persistent_id = get(&dict, "Library Persistent ID")
        .and_then(|v| as_string(v).and_then(|s| u64::from_str_radix(s.trim(), 16).ok()));
    library.music_folder = get(&dict, "Music Folder").and_then(as_string);

    if let Some(Value::Dictionary(tracks)) = get(&dict, "Tracks") {
        for (key, value) in tracks {
            let Value::Dictionary(td) = value else {
                continue;
            };
            // Key is the sparse track id as a string; the body repeats it as an int.
            let id = td
                .get("Track ID")
                .and_then(as_u64)
                .or_else(|| key.parse::<u64>().ok())
                .map(TrackId);
            let Some(id) = id else { continue };
            library.tracks.insert(id, parse_track(id, td));
        }
    }

    if let Some(Value::Array(pls)) = get(&dict, "Playlists") {
        for (i, item) in pls.iter().enumerate() {
            let Value::Dictionary(pd) = item else {
                continue;
            };
            let p = parse_playlist(pd, i as u64);
            // Source markers are data, independent of localized/renamed titles.
            // A Music source may contain music videos, so positive track flags
            // refine the source category rather than being overwritten by it.
            let members = match &p.membership {
                Membership::Explicit(ids) => ids,
                Membership::Smart { cached, .. } => cached,
            };
            use crate::media::MediaSource;
            for (key, category) in [
                ("Music", MediaSource::Music),
                ("Movies", MediaSource::Movies),
                ("Podcasts", MediaSource::Podcasts),
                ("Audiobooks", MediaSource::Audiobooks),
                ("TV Shows", MediaSource::TvShows),
                ("iTunesU", MediaSource::ITunesU),
            ] {
                match pd.get(key) {
                    Some(Value::Boolean(true)) => {
                        for id in members {
                            if let Some(track) = library.tracks.get_mut(id) {
                                track.media.sources.insert(category);
                            }
                        }
                    }
                    Some(Value::Boolean(false)) | None => {}
                    Some(_) => {
                        for id in members {
                            if let Some(track) = library.tracks.get_mut(id) {
                                track
                                    .media
                                    .diagnostics
                                    .push(format!("Invalid source category boolean: {key}"));
                            }
                        }
                    }
                }
            }
            library.playlists.insert(p.playlist_id, p);
        }
    }

    Ok(library)
}
#[cfg(test)]
mod cocoa_tests {
    use super::{civil_from_days, cocoa_epoch_to_string, COCOA_TO_UNIX_DAYS};

    #[test]
    fn cocoa_epoch_round_trips_the_reference_value() {
        // From the reference library: Play Date 3874831448 alongside
        // Play Date UTC 2026-10-14T18:04:08Z on a UTC+4 machine.
        assert_eq!(
            cocoa_epoch_to_string(3_874_831_448).as_deref(),
            Some("2026-10-14T14:04:08Z")
        );
    }

    #[test]
    fn cocoa_epoch_origin_is_1904() {
        assert_eq!(
            cocoa_epoch_to_string(0).as_deref(),
            Some("1904-01-01T00:00:00Z")
        );
    }

    #[test]
    fn unix_epoch_maps_to_1966_in_cocoa_time() {
        // 1970-01-01 is 24107 days after 1904-01-01.
        assert_eq!(
            cocoa_epoch_to_string(COCOA_TO_UNIX_DAYS * 86_400).as_deref(),
            Some("1970-01-01T00:00:00Z")
        );
    }

    #[test]
    fn leap_day_boundaries_are_correct() {
        // 1904 and 2000 are leap years, 2100 is not, 2000-02-29 exists.
        let leap = |y: i64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        assert!(leap(1904));
        assert!(leap(2000));
        assert!(!leap(2100));
        assert!(!leap(2023));

        // 2000-02-29 is day 11016 of the Unix epoch, and 2024-02-29 day 19782.
        assert_eq!(civil_from_days(11_016).unwrap(), (2000, 2, 29));
        assert_eq!(civil_from_days(19_782).unwrap(), (2024, 2, 29));
    }

    #[test]
    fn civil_from_days_matches_known_dates() {
        assert_eq!(civil_from_days(0).unwrap(), (1970, 1, 1));
        assert_eq!(civil_from_days(19_000).unwrap(), (2022, 1, 8));
        assert_eq!(civil_from_days(-1).unwrap(), (1969, 12, 31));
    }
}

#[cfg(test)]
mod explicit_tests {
    use super::parse_track;
    use crate::model::TrackId;
    use plist::{Dictionary, Value};

    #[test]
    fn advisory_rating_parses_and_explicit_boolean_overrides() {
        let mut explicit_rating = Dictionary::new();
        explicit_rating.insert("Content Rating".into(), Value::String("Explicit".into()));
        let track = parse_track(TrackId(1), &explicit_rating);
        assert_eq!(track.explicit, Some(true));

        let mut clean_rating = Dictionary::new();
        clean_rating.insert("Content Rating".into(), Value::String("Clean".into()));
        assert_eq!(parse_track(TrackId(2), &clean_rating).explicit, Some(false));

        let mut unknown_rating = Dictionary::new();
        unknown_rating.insert("Content Rating".into(), Value::String("Inoffensive".into()));
        assert_eq!(parse_track(TrackId(3), &unknown_rating).explicit, None);

        let mut overridden = Dictionary::new();
        overridden.insert("Content Rating".into(), Value::String("Clean".into()));
        overridden.insert("Explicit".into(), Value::Boolean(true));
        assert_eq!(parse_track(TrackId(4), &overridden).explicit, Some(true));
    }
}
