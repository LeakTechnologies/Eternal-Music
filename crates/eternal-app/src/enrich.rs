//! Filling in what the library does not know.
//!
//! The same open catalogue the CD import uses answers two questions about tracks
//! already in the library: which release an artist-and-album belongs to, and
//! what a track that has no album is called on the disc it came from. The cover
//! art archive supplies the picture.
//!
//! Two rules keep this from making the library worse:
//!
//! * Only *missing* fields are written. An album or year that is already there is
//!   the operator's, and a catalogue entry is not more authoritative than their
//!   own tags.
//! * A match is only trusted when there is something to check it against. A
//!   track with no artist is not named from a title alone: "Adrenalin" belongs to
//!   whoever recorded it, and guessing would put someone else's name in the
//!   library. Those tracks are counted and left alone.
//!
//! Covers are cached beside the application's other state, never written into a
//! music file. A file that already carries its own picture keeps it: the display
//! prefers the embedded image and falls back to this cache.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use serde::Deserialize;

use eternal_core::{
    metadata::{best_release, parse_release_search, ReleaseHit},
    TrackId,
};

const USER_AGENT: &str = "Eternal/0.1.0 (https://github.com/LeakTechnologies/Eternal-Music)";
/// The service asks for about one request per second. The pace is enforced
/// *per request*, not per job: a job can make two - a search and then the cover
/// - and two requests in the same instant is what earns a 503.
const BETWEEN_REQUESTS: Duration = Duration::from_millis(1_100);
/// iTunes Search allows roughly 20 requests per minute. Keep a little
/// headroom because a bulk repair can ask about every album in a library.
const BETWEEN_STORE_REQUESTS: Duration = Duration::from_millis(3_300);

/// Wait until a request is due, and claim the slot.
fn wait_for(last: &std::sync::Mutex<Option<std::time::Instant>>, interval: Duration) {
    let mut last = match last.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(previous) = *last {
        let elapsed = previous.elapsed();
        if elapsed < interval {
            std::thread::sleep(interval - elapsed);
        }
    }
    *last = Some(std::time::Instant::now());
}

fn wait_turn() {
    use std::sync::OnceLock;
    static LAST: OnceLock<std::sync::Mutex<Option<std::time::Instant>>> = OnceLock::new();
    wait_for(
        LAST.get_or_init(|| std::sync::Mutex::new(None)),
        BETWEEN_REQUESTS,
    );
}

fn wait_store_turn() {
    use std::sync::OnceLock;
    static LAST: OnceLock<std::sync::Mutex<Option<std::time::Instant>>> = OnceLock::new();
    wait_for(
        LAST.get_or_init(|| std::sync::Mutex::new(None)),
        BETWEEN_STORE_REQUESTS,
    );
}

/// What the worker reports back.
pub enum Update {
    Progress {
        done: usize,
        total: usize,
        label: String,
    },
    /// A field the library did not have.
    Filled {
        track: TrackId,
        album: Option<String>,
        year: Option<i32>,
        explicit: Option<bool>,
    },
    Finished {
        groups: usize,
        named: usize,
        filled: usize,
        covered: usize,
        skipped: usize,
        stopped: bool,
        failures: usize,
    },
}

/// What one job achieved.
struct Outcome {
    named: bool,
    filled: usize,
    covered: usize,
}

/// One album track in a lookup job.
pub struct AlbumTrack {
    pub track: TrackId,
    pub title: String,
    pub needs_cover: bool,
    pub needs_explicit: bool,
}

/// One unit of work: an album, or a single track with no album.
pub enum Job {
    /// Tracks that share a known artist and album.
    Album {
        artist: String,
        album: String,
        tracks: Vec<AlbumTrack>,
    },
    /// A track with a known artist but no album.
    Track {
        track: TrackId,
        artist: String,
        title: String,
        needs_cover: bool,
        needs_explicit: bool,
    },
}

/// Group the library into as few requests as possible.
///
/// Tracks that share an artist and an album are answered by one search and one
/// cover for the whole album. A track without an album becomes its own job. A
/// track without an artist is not a job at all: there is nothing to check a
/// match against.
pub fn plan<'a>(
    tracks: impl IntoIterator<
        Item = (
            TrackId,
            Option<&'a str>,
            Option<&'a str>,
            &'a str,
            bool,
            bool,
        ),
    >,
) -> (Vec<Job>, usize) {
    let mut albums: BTreeMap<(String, String), Vec<AlbumTrack>> = BTreeMap::new();
    let mut singles = Vec::new();
    let mut skipped = 0usize;
    for (id, artist, album, title, needs_cover, needs_explicit) in tracks {
        let Some(artist) = artist.map(str::trim).filter(|artist| !artist.is_empty()) else {
            skipped += 1;
            continue;
        };
        match album.map(str::trim).filter(|album| !album.is_empty()) {
            Some(album) => albums
                .entry((artist.to_owned(), album.to_owned()))
                .or_default()
                .push(AlbumTrack {
                    track: id,
                    title: title.to_owned(),
                    needs_cover,
                    needs_explicit,
                }),
            None => singles.push(Job::Track {
                track: id,
                artist: artist.to_owned(),
                title: title.to_owned(),
                needs_cover,
                needs_explicit,
            }),
        }
    }
    let mut jobs: Vec<Job> = albums
        .into_iter()
        .map(|((artist, album), tracks)| Job::Album {
            artist,
            album,
            tracks,
        })
        .collect();
    jobs.extend(singles);
    (jobs, skipped)
}

/// Where a fetched cover for a track lives.
pub fn cover_path(track: TrackId) -> Option<PathBuf> {
    let directory = crate::artwork::cache_directory()?;
    Some(directory.join(format!("fetched-{}.jpg", track.0)))
}

/// Run the jobs on a worker thread.
pub fn spawn(
    jobs: Vec<Job>,
    skipped: usize,
    stop: std::sync::Arc<AtomicBool>,
    sender: mpsc::Sender<Update>,
) {
    std::thread::spawn(move || {
        let total = jobs.len();
        let mut named = 0usize;
        let mut filled = 0usize;
        let mut covered = 0usize;
        let mut failures = 0usize;
        let mut stopped = false;
        for (index, job) in jobs.into_iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                stopped = true;
                break;
            }
            let label = match &job {
                Job::Album { artist, album, .. } => format!("{artist} - {album}"),
                Job::Track { title, .. } => title.clone(),
            };
            let _ = sender.send(Update::Progress {
                done: index,
                total,
                label: label.clone(),
            });
            let outcome = match &job {
                Job::Album {
                    artist,
                    album,
                    tracks,
                } => fill_album(artist, album, tracks, &sender),
                Job::Track {
                    track,
                    artist,
                    title,
                    needs_cover,
                    needs_explicit,
                } => fill_track(
                    *track,
                    artist,
                    title,
                    *needs_cover,
                    *needs_explicit,
                    &sender,
                ),
            };
            match outcome {
                Ok(outcome) => {
                    if outcome.named {
                        named += 1;
                    }
                    filled += outcome.filled;
                    covered += outcome.covered;
                }
                Err(reason) => {
                    failures += 1;
                    crate::diagnostics::log("metadata", &format!("{label}: {reason}"));
                }
            }
        }
        let _ = sender.send(Update::Finished {
            groups: total,
            named,
            filled,
            covered,
            skipped,
            stopped,
            failures,
        });
    });
}

/// Name and illustrate one album. Returns whether a release was found and how
/// many tracks were given a cover.
fn fill_album(
    artist: &str,
    album: &str,
    tracks: &[AlbumTrack],
    sender: &mpsc::Sender<Update>,
) -> Result<Outcome, String> {
    let query = format!(
        "/ws/2/release/?query={}&fmt=json&limit=5",
        encode_query(&format!("release:\"{album}\" AND artist:\"{artist}\""))
    );
    let hits = search(&query)?;
    let Some(hit) = best_release(&hits, album) else {
        let filled = fill_album_explicit(artist, album, tracks, sender);
        return Ok(Outcome {
            named: false,
            filled,
            covered: 0,
        });
    };
    let year = hit
        .date
        .as_deref()
        .and_then(|date| date.get(..4))
        .and_then(|year| year.parse::<i32>().ok());
    let mut filled = 0usize;
    for entry in tracks {
        if year.is_some() {
            let _ = sender.send(Update::Filled {
                track: entry.track,
                album: None,
                year,
                explicit: None,
            });
            filled += 1;
        }
    }
    // The search answer does not reliably say whether the archive holds a
    // picture, so it is asked for and a 404 is taken as "there is none".
    let mut covered = 0usize;
    if tracks.iter().any(|entry| entry.needs_cover) {
        if let Some(image) = fetch_cover(&hit.release_id)? {
            for entry in tracks {
                if !entry.needs_cover {
                    continue;
                }
                if let Some(path) = cover_path(entry.track) {
                    if std::fs::write(&path, &image).is_ok() {
                        covered += 1;
                    }
                }
            }
        }
    }
    // MusicBrainz identifies the release; the store search supplies the
    // advisory rating, matched strictly against artist, album and title.
    filled += fill_album_explicit(artist, album, tracks, sender);
    Ok(Outcome {
        named: true,
        filled,
        covered,
    })
}

/// Fill the advisory explicit-lyrics rating from the store for tracks whose
/// library value is unknown. Returns the number of ratings written.
fn fill_album_explicit(
    artist: &str,
    album: &str,
    tracks: &[AlbumTrack],
    sender: &mpsc::Sender<Update>,
) -> usize {
    if !tracks.iter().any(|entry| entry.needs_explicit) {
        return 0;
    }
    let Ok(results) = store_song_search(artist, album, 200) else {
        return 0;
    };
    let mut filled = 0usize;
    for entry in tracks.iter().filter(|entry| entry.needs_explicit) {
        if let Some(explicit) = explicit_from_store(&results, artist, &entry.title, Some(album)) {
            let _ = sender.send(Update::Filled {
                track: entry.track,
                album: None,
                year: None,
                explicit: Some(explicit),
            });
            filled += 1;
        }
    }
    filled
}

/// Name and illustrate one track that has no album.
fn fill_track(
    track: TrackId,
    artist: &str,
    title: &str,
    needs_cover: bool,
    needs_explicit: bool,
    sender: &mpsc::Sender<Update>,
) -> Result<Outcome, String> {
    // The advisory rating is independent of MusicBrainz: look it up first so
    // a track that is missing from the archive can still be classified.
    let explicit_filled = if needs_explicit {
        store_song_search(artist, title, 25)
            .ok()
            .and_then(|results| explicit_from_store(&results, artist, title, None))
            .map(|explicit| {
                let _ = sender.send(Update::Filled {
                    track,
                    album: None,
                    year: None,
                    explicit: Some(explicit),
                });
                true
            })
            .unwrap_or(false)
    } else {
        false
    };
    let early = |named: bool| Outcome {
        named,
        filled: usize::from(explicit_filled),
        covered: 0,
    };
    let query = format!(
        "/ws/2/recording/?query={}&fmt=json&limit=3&inc=releases+artist-credits",
        encode_query(&format!("recording:\"{title}\" AND artist:\"{artist}\""))
    );
    let response = get(&query)?;
    let value: serde_json::Value =
        serde_json::from_slice(&response).map_err(|error| format!("{error}"))?;
    let Some(recording) = value
        .get("recordings")
        .and_then(serde_json::Value::as_array)
        .and_then(|recordings| recordings.first())
    else {
        return Ok(early(false));
    };
    // The title must be the one that was searched for: a fuzzy hit on a different
    // song would put another song's album on this track.
    let found_title = recording
        .get("title")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    if !found_title.eq_ignore_ascii_case(title.trim()) {
        return Ok(early(false));
    }
    let release = recording
        .get("releases")
        .and_then(serde_json::Value::as_array)
        .and_then(|releases| releases.first());
    let album = release
        .and_then(|release| release.get("title"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let year = release
        .and_then(|release| release.get("date"))
        .and_then(serde_json::Value::as_str)
        .and_then(|date| date.get(..4))
        .and_then(|year| year.parse::<i32>().ok());
    let release_id = release
        .and_then(|release| release.get("id"))
        .and_then(serde_json::Value::as_str);
    let metadata_filled = usize::from(album.is_some() || year.is_some());
    if metadata_filled == 1 {
        let _ = sender.send(Update::Filled {
            track,
            album,
            year,
            explicit: None,
        });
    }
    let mut covered = 0usize;
    if needs_cover {
        if let Some(id) = release_id {
            if let Some(image) = fetch_cover(id)? {
                if let Some(path) = cover_path(track) {
                    if std::fs::write(&path, &image).is_ok() {
                        covered = 1;
                    }
                }
            }
        }
    }
    Ok(Outcome {
        named: true,
        filled: metadata_filled + usize::from(explicit_filled),
        covered,
    })
}

fn search(path: &str) -> Result<Vec<ReleaseHit>, String> {
    let response = get(path)?;
    parse_release_search(&response).map_err(|error| format!("{error:#}"))
}

fn get(path: &str) -> Result<Vec<u8>, String> {
    wait_turn();
    let response = eternal_windows::http::get(
        "musicbrainz.org",
        path,
        &[("User-Agent", USER_AGENT)],
        eternal_windows::http::DEFAULT_LIMIT,
    )
    .map_err(|error| format!("{error:#}"))?;
    if response.status == 503 || response.status == 429 {
        return Err("the catalogue is busy".into());
    }
    if !response.is_success() {
        return Err(format!("the catalogue answered {}", response.status));
    }
    Ok(response.body)
}

fn replacement_release<'a>(
    hits: &'a [ReleaseHit],
    artist: &str,
    album: &str,
) -> Option<&'a ReleaseHit> {
    hits.iter()
        .filter(|hit| {
            hit.title.trim().eq_ignore_ascii_case(album.trim())
                && hit.artist.trim().eq_ignore_ascii_case(artist.trim())
        })
        .max_by_key(|hit| hit.cover_art)
}

/// Explicit replacement search: official label artwork when the store has it,
/// otherwise the archive's original. The caller stages this candidate; it is
/// not proof of better quality or edition until the operator reviews it.
pub fn find_original_cover(artist: &str, album: &str) -> Result<Option<(Vec<u8>, String)>, String> {
    if artist.trim().is_empty() || album.trim().is_empty() {
        return Err("Add an artist and album before searching for artwork.".into());
    }
    let mut candidates = Vec::new();
    if let Some(official) = find_official_cover_candidate(artist, album)? {
        if square_cover(&official.0) {
            return Ok(Some(official));
        }
        candidates.push(official);
    }
    let query = format!(
        "/ws/2/release/?query={}&fmt=json&limit=5",
        encode_query(&format!("release:\"{album}\" AND artist:\"{artist}\""))
    );
    let hits = search(&query)?;
    if let Some(hit) = replacement_release(&hits, artist, album) {
        if let Some(image) = fetch_cover_size(&hit.release_id, true)? {
            let candidate = (
                image,
                format!("https://musicbrainz.org/release/{}", hit.release_id),
            );
            if square_cover(&candidate.0) {
                return Ok(Some(candidate));
            }
            candidates.push(candidate);
        }
    }
    Ok(preferred_cover(&candidates).cloned())
}

/// Prefer a square image, but keep the first usable non-square candidate
/// rather than leaving the album without artwork when none is square.
pub(crate) fn preferred_cover(candidates: &[(Vec<u8>, String)]) -> Option<&(Vec<u8>, String)> {
    candidates
        .iter()
        .find(|(bytes, _)| square_cover(bytes))
        .or_else(|| candidates.first())
}

#[derive(Debug, Deserialize)]
struct ItunesSearch {
    results: Vec<ItunesAlbum>,
}

#[derive(Debug, Deserialize)]
struct ItunesAlbum {
    #[serde(rename = "collectionName")]
    collection_name: String,
    #[serde(rename = "artistName")]
    artist_name: String,
    #[serde(rename = "collectionId")]
    collection_id: u64,
    #[serde(rename = "artworkUrl100")]
    artwork_url_100: String,
}

/// A cover released by the label to the store, at the store's largest
/// advertised rendition. Matching is deliberately strict: a wrong edition's
/// artwork is worse than leaving an existing cover alone.
fn store_album_search(artist: &str, album: &str) -> Result<Vec<ItunesAlbum>, String> {
    let term = format!("{} {}", artist.trim(), album.trim());
    let path = format!("/search?term={}&entity=album&limit=25", encode_query(&term));
    wait_store_turn();
    let response = eternal_windows::http::get(
        "itunes.apple.com",
        &path,
        &[("User-Agent", USER_AGENT)],
        eternal_windows::http::DEFAULT_LIMIT,
    )
    .map_err(|error| format!("the store search failed: {error:#}"))?;
    if !response.is_success() {
        return Err(format!("the store search answered {}", response.status));
    }
    let search: ItunesSearch = serde_json::from_slice(&response.body)
        .map_err(|error| format!("the store answer was not JSON: {error}"))?;
    Ok(search.results)
}

#[derive(Debug, Deserialize)]
struct ItunesSongSearch {
    #[serde(default)]
    results: Vec<ItunesTrack>,
}

#[derive(Debug, Clone, Deserialize)]
struct ItunesTrack {
    #[serde(rename = "trackName", default)]
    track_name: String,
    #[serde(rename = "artistName", default)]
    artist_name: String,
    #[serde(rename = "collectionName", default)]
    collection_name: Option<String>,
    #[serde(rename = "trackExplicitness", default)]
    track_explicitness: Option<String>,
    #[serde(rename = "collectionExplicitness", default)]
    collection_explicitness: Option<String>,
}

/// The store's advisory rating for a matching song. Both the track and the
/// collection rating are accepted, with the track rating preferred.
fn store_song_search(artist: &str, term: &str, limit: u32) -> Result<Vec<ItunesTrack>, String> {
    let text = format!("{} {}", artist.trim(), term.trim());
    let path = format!(
        "/search?term={}&entity=song&limit={limit}",
        encode_query(&text)
    );
    wait_store_turn();
    let response = eternal_windows::http::get(
        "itunes.apple.com",
        &path,
        &[("User-Agent", USER_AGENT)],
        eternal_windows::http::DEFAULT_LIMIT,
    )
    .map_err(|error| format!("the store search failed: {error:#}"))?;
    if !response.is_success() {
        return Err(format!("the store search answered {}", response.status));
    }
    let search: ItunesSongSearch = serde_json::from_slice(&response.body)
        .map_err(|error| format!("the store answer was not JSON: {error}"))?;
    Ok(search.results)
}

fn store_explicit_value(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "explicit" => Some(true),
        "cleaned" | "notexplicit" => Some(false),
        _ => None,
    }
}

/// Resolve an advisory rating only from a strict artist/title/album match.
/// Conflicting equally good matches stay unknown rather than guessing.
fn explicit_from_store(
    results: &[ItunesTrack],
    artist: &str,
    title: &str,
    album: Option<&str>,
) -> Option<bool> {
    let target_artist = match_key(artist);
    let target_title = match_key(title);
    if target_artist.is_empty() || target_title.is_empty() {
        return None;
    }
    let target_album = album.map(match_key).filter(|key| !key.is_empty());
    let mut candidates = Vec::new();
    for entry in results {
        if match_key(&entry.track_name) != target_title {
            continue;
        }
        let artist_key = match_key(&entry.artist_name);
        let artist_matches = artist_key == target_artist
            || (target_artist.len() >= 4 && artist_key.contains(&target_artist));
        if !artist_matches {
            continue;
        }
        let mut score = 1;
        if artist_key == target_artist {
            score += 1;
        }
        if let Some(target_album) = &target_album {
            let album_key = entry
                .collection_name
                .as_deref()
                .map(match_key)
                .unwrap_or_default();
            if album_key == *target_album {
                score += 2;
            } else if album_key.contains(target_album) {
                score += 1;
            } else {
                continue;
            }
        }
        let value = entry
            .track_explicitness
            .as_deref()
            .and_then(store_explicit_value)
            .or_else(|| {
                entry
                    .collection_explicitness
                    .as_deref()
                    .and_then(store_explicit_value)
            });
        if let Some(value) = value {
            candidates.push((score, value));
        }
    }
    let best = candidates.iter().map(|(score, _)| *score).max()?;
    let mut values = candidates
        .into_iter()
        .filter(|(score, _)| *score == best)
        .map(|(_, value)| value);
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}

fn store_artwork_url(entry: &ItunesAlbum, size: &str) -> Result<String, String> {
    let artwork = entry
        .artwork_url_100
        .replace("/100x100bb", &format!("/{size}"));
    let (host, _) = split_https_url(&artwork)
        .ok_or_else(|| "the store returned an unsupported artwork address".to_owned())?;
    if !host.ends_with(".mzstatic.com") && host != "mzstatic.com" {
        return Err("the store returned artwork from an unexpected host".into());
    }
    Ok(artwork)
}

fn matching_store_album<'a>(
    results: &'a [ItunesAlbum],
    artist: &str,
    album: &str,
) -> Option<&'a ItunesAlbum> {
    let target_artist = match_key(artist);
    let target_album = match_key(album);
    results
        .iter()
        .filter(|entry| {
            let artist_key = match_key(&entry.artist_name);
            let album_key = match_key(&entry.collection_name);
            (artist_key == target_artist || artist_key.contains(&target_artist))
                && (album_key == target_album || album_key.contains(&target_album))
        })
        .max_by_key(|entry| {
            let artist_exact = usize::from(match_key(&entry.artist_name) == target_artist);
            let album_exact = usize::from(match_key(&entry.collection_name) == target_album);
            (artist_exact, album_exact)
        })
}

/// The public rendition Discord can fetch for an album cover.
///
/// Discord resolves Rich Presence images through the media proxy, which only
/// accepts a publicly reachable HTTPS image. A local file or the authenticated
/// Eternal host cannot be used, so this asks the public store for a strict
/// artist-and-album match and returns the store's direct image address. The
/// image is not downloaded here; Discord fetches it only when the presence is
/// actually rendered.
pub fn public_cover_url(artist: &str, album: &str) -> Result<Option<String>, String> {
    if artist.trim().is_empty() || album.trim().is_empty() {
        return Ok(None);
    }
    let results = store_album_search(artist, album)?;
    let Some(candidate) = matching_store_album(&results, artist, album) else {
        return Ok(None);
    };
    let artwork = store_artwork_url(candidate, "600x600bb")?;
    if artwork.len() > 300 {
        return Err("the store artwork address is too long for Discord".into());
    }
    Ok(Some(artwork))
}

/// The label's store cover candidate for an album, without rejecting a
/// non-square image so callers can keep it as a last-resort fallback.
pub(crate) fn find_official_cover_candidate(
    artist: &str,
    album: &str,
) -> Result<Option<(Vec<u8>, String)>, String> {
    if artist.trim().is_empty() || album.trim().is_empty() {
        return Ok(None);
    }
    let results = store_album_search(artist, album)?;
    let Some(candidate) = matching_store_album(&results, artist, album) else {
        return Ok(None);
    };
    let artwork = store_artwork_url(candidate, "3000x3000bb")?;
    let (host, path) = split_https_url(&artwork)
        .ok_or_else(|| "the store returned an unsupported artwork address".to_owned())?;
    let response =
        eternal_windows::http::get(host, path, &[("User-Agent", USER_AGENT)], 24 * 1024 * 1024)
            .map_err(|error| format!("the store artwork download failed: {error:#}"))?;
    if !response.is_success() || response.body.is_empty() {
        return Err(format!(
            "the store artwork download answered {}",
            response.status
        ));
    }
    if !square_cover(&response.body) {
        crate::diagnostics::log(
            "metadata",
            &format!(
                "official cover for {artist} - {album} is not square; keeping it only as a fallback"
            ),
        );
    }
    Ok(Some((
        response.body,
        format!("https://music.apple.com/album/{}", candidate.collection_id),
    )))
}

/// Whether a fetched image is a square cover large enough to be an upgrade.
///
/// The store normally serves a square rendition, but the check is deliberately
/// at the boundary: an edition or provider that returns a booklet slice must be
/// rejected before it can replace a real album cover.
pub(crate) fn square_cover(bytes: &[u8]) -> bool {
    let Some((width, height)) = image_dimensions(bytes) else {
        return false;
    };
    width == height && width >= 500
}

fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() >= 24 {
        let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        return Some((width, height));
    }
    if !bytes.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut at = 2usize;
    while at + 9 <= bytes.len() {
        if bytes[at] != 0xff {
            at += 1;
            continue;
        }
        let marker = bytes[at + 1];
        at += 2;
        if marker == 0xd8 || marker == 0xd9 {
            continue;
        }
        if at + 2 > bytes.len() {
            return None;
        }
        let length = u16::from_be_bytes([bytes[at], bytes[at + 1]]) as usize;
        if length < 2 || at + length > bytes.len() {
            return None;
        }
        let is_sof = matches!(
            marker,
            0xc0 | 0xc1
                | 0xc2
                | 0xc3
                | 0xc5
                | 0xc6
                | 0xc7
                | 0xc9
                | 0xca
                | 0xcb
                | 0xcd
                | 0xce
                | 0xcf
        );
        if is_sof && length >= 7 {
            let height = u16::from_be_bytes([bytes[at + 3], bytes[at + 4]]) as u32;
            let width = u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]) as u32;
            return Some((width, height));
        }
        at += length;
    }
    None
}

fn match_key(value: &str) -> String {
    // Store credits spell the same act "Prince & The Revolution" and
    // "Prince and The Revolution"; punctuation and the ampersand must not turn
    // an otherwise exact album match into a miss.
    value
        .to_lowercase()
        .replace('&', "and")
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect()
}

fn split_https_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    Some((host, &url[url.len() - path.len() - 1..]))
}

/// The front cover of a release, or nothing when the archive has none.
fn fetch_cover(release_id: &str) -> Result<Option<Vec<u8>>, String> {
    fetch_cover_size(release_id, false)
}

fn fetch_cover_size(release_id: &str, original: bool) -> Result<Option<Vec<u8>>, String> {
    wait_turn();
    if release_id.is_empty()
        || !release_id
            .chars()
            .all(|character| character.is_ascii_hexdigit() || character == '-')
    {
        return Err("the release identifier is not a plain identifier".into());
    }
    let variant = if original { "front" } else { "front-500" };
    let path = format!("/release/{release_id}/{variant}");
    let response = eternal_windows::http::get(
        "coverartarchive.org",
        &path,
        &[("User-Agent", USER_AGENT)],
        if original { 32 } else { 8 } * 1024 * 1024,
    )
    .map_err(|error| format!("{error:#}"))?;
    if response.status == 404 {
        return Ok(None);
    }
    if !response.is_success() {
        return Err(format!("the cover archive answered {}", response.status));
    }
    Ok(Some(response.body))
}

/// Percent-encode a search query, which carries quotes, spaces and ampersands.
fn encode_query(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len() + 16);
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod replacement_tests {
    use super::*;
    #[test]
    fn replacement_search_requires_matching_artist_and_album() {
        let hit = ReleaseHit {
            release_id: "candidate".into(),
            title: "Album".into(),
            artist: "Artist".into(),
            date: None,
            track_count: 1,
            cover_art: true,
        };
        let hits = vec![hit];
        assert!(replacement_release(&hits, " artist ", "album").is_some());
        assert!(replacement_release(&hits, "Another artist", "Album").is_none());
        assert!(replacement_release(&hits, "Artist", "Another album").is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::{
        explicit_from_store, image_dimensions, match_key, matching_store_album, preferred_cover,
        square_cover, store_artwork_url, ItunesAlbum, ItunesTrack,
    };

    fn store_song(title: &str, artist: &str, album: &str, explicit: &str) -> ItunesTrack {
        ItunesTrack {
            track_name: title.into(),
            artist_name: artist.into(),
            collection_name: Some(album.into()),
            track_explicitness: Some(explicit.into()),
            collection_explicitness: None,
        }
    }

    #[test]
    fn store_explicit_requires_strict_identity_and_rejects_conflicts() {
        let results = vec![
            store_song("Track", "Artist", "Album", "explicit"),
            store_song("Track", "Somebody Else", "Other", "cleaned"),
            store_song("Other Track", "Artist", "Album", "notExplicit"),
        ];
        assert_eq!(
            explicit_from_store(&results, "Artist", "Track", Some("Album")),
            Some(true)
        );
        assert_eq!(
            explicit_from_store(&results, "Artist", "Other Track", Some("Album")),
            Some(false)
        );
        assert_eq!(
            explicit_from_store(&results, "Artist", "Missing", None),
            None
        );
        let conflicting = vec![
            store_song("Track", "Artist", "Album", "explicit"),
            store_song("Track", "Artist", "Album", "cleaned"),
        ];
        assert_eq!(
            explicit_from_store(&conflicting, "Artist", "Track", Some("Album")),
            None
        );
    }

    fn store_album(name: &str, artist: &str, url: &str) -> ItunesAlbum {
        ItunesAlbum {
            collection_name: name.into(),
            artist_name: artist.into(),
            collection_id: 1,
            artwork_url_100: url.into(),
        }
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes
    }

    #[test]
    fn store_credits_treat_ampersand_and_the_word_and_as_the_same_act() {
        assert_eq!(
            match_key("Prince & The Revolution"),
            match_key("Prince and The Revolution")
        );
        assert_eq!(match_key("Dua Lipa"), "dualipa");
    }

    #[test]
    fn store_matching_requires_both_artist_and_album_and_prefers_exact_names() {
        let results = vec![
            store_album(
                "Lemonade (Deluxe)",
                "aespa",
                "https://is1-ssl.mzstatic.com/image/thumb/a/100x100bb.jpg",
            ),
            store_album(
                "LEMONADE",
                "aespa",
                "https://is1-ssl.mzstatic.com/image/thumb/b/100x100bb.jpg",
            ),
        ];
        let chosen = matching_store_album(&results, "aespa", "lemonade").expect("match");
        assert_eq!(chosen.collection_name, "LEMONADE");
        assert!(matching_store_album(&results, "Kiss of Life", "LEMONADE").is_none());
    }

    #[test]
    fn store_artwork_urls_stay_on_the_store_host_and_request_the_asked_size() {
        let entry = store_album(
            "LEMONADE",
            "aespa",
            "https://is1-ssl.mzstatic.com/image/thumb/a/100x100bb.jpg",
        );
        assert_eq!(
            store_artwork_url(&entry, "600x600bb").unwrap(),
            "https://is1-ssl.mzstatic.com/image/thumb/a/600x600bb.jpg"
        );
        let bad = store_album(
            "LEMONADE",
            "aespa",
            "https://example.com/image/100x100bb.jpg",
        );
        assert!(store_artwork_url(&bad, "600x600bb").is_err());
    }

    #[test]
    fn square_cover_requires_square_dimensions_and_a_usable_size() {
        assert!(square_cover(&png(1600, 1600)));
        assert!(!square_cover(&png(247, 500)));
        assert!(!square_cover(&png(400, 400)));
        assert_eq!(image_dimensions(&png(1200, 1200)), Some((1200, 1200)));
    }

    #[test]
    fn preferred_cover_keeps_a_square_choice_but_falls_back_to_non_square() {
        let non_square = (png(1200, 1043), "archive-photo".to_owned());
        let square = (png(1200, 1200), "square-cover".to_owned());
        let candidates = vec![non_square.clone(), square.clone()];
        assert_eq!(preferred_cover(&candidates), Some(&square));
        assert_eq!(preferred_cover(&[non_square.clone()]), Some(&non_square));
        assert_eq!(preferred_cover(&[]), None);
    }
}
