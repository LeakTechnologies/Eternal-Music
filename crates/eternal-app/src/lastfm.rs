//! Read-only external artist information.
//!
//! The desktop is the provider boundary: it owns the API key, rate limit and
//! cache. The paired Android client asks the host for a profile and never needs
//! the key. Nothing here changes a library record or a music file.
//!
//! This module deliberately does not implement scrobbling. Scrobbling needs a
//! separate account authorisation and an immutable listen-event outbox.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use eternal_sync::{ArtistEvent, ArtistProfile, ArtistProfileReply, ArtistProfileSource};
use serde::{Deserialize, Serialize};

const PROVIDER: &str = "External artist provider";
const ATTRIBUTION: &str = "Artist information from an external provider";
const API_HOST: &str = "ws.audioscrobbler.com";
const API_KEY_ENV: &str = "ETERNAL_LASTFM_API_KEY";
const USER_AGENT: &str = "Eternal/0.1.29 (https://github.com/LeakTechnologies/Eternal-Music)";
const PROFILE_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const NOT_FOUND_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// The provider API is small; one request every 250 ms leaves headroom and
/// keeps a bulk artist refresh from turning into a burst.
const BETWEEN_REQUESTS: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheEntry {
    profile: Option<ArtistProfile>,
    not_found: bool,
    fetched_at_epoch_seconds: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct CacheFile {
    profiles: HashMap<String, CacheEntry>,
}

pub struct LastFmProfiles {
    api_key: Option<String>,
    cache: Mutex<HashMap<String, CacheEntry>>,
    cache_path: Option<PathBuf>,
    last_request: Mutex<Option<Instant>>,
}

impl LastFmProfiles {
    /// Whether the read-only artist profile API key is configured. This is not
    /// an account connection and does not imply scrobbling authorization.
    pub fn configured(&self) -> bool {
        self.api_key.is_some()
    }

    fn new() -> Self {
        let api_key = std::env::var(API_KEY_ENV)
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let cache_path = crate::state::config_root()
            .map(|root| root.join("Eternal").join("artist-profiles.json"));
        let cache = cache_path
            .as_deref()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<CacheFile>(&bytes).ok())
            .map(|file| file.profiles)
            .unwrap_or_default();
        Self {
            api_key,
            cache: Mutex::new(cache),
            cache_path,
            last_request: Mutex::new(None),
        }
    }

    fn wait_turn(&self) {
        let mut last = self
            .last_request
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(previous) = *last {
            let elapsed = previous.elapsed();
            if elapsed < BETWEEN_REQUESTS {
                std::thread::sleep(BETWEEN_REQUESTS - elapsed);
            }
        }
        *last = Some(Instant::now());
    }

    fn save_cache(&self) {
        let Some(path) = &self.cache_path else {
            return;
        };
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return;
            }
        }
        let file = CacheFile {
            profiles: self
                .cache
                .lock()
                .map(|cache| cache.clone())
                .unwrap_or_default(),
        };
        if let Ok(bytes) = serde_json::to_vec(&file) {
            let _ = std::fs::write(path, bytes);
        }
    }

    fn cached(&self, key: &str) -> Option<CacheEntry> {
        self.cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(key).cloned())
    }

    fn remember(&self, key: String, entry: CacheEntry) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(key, entry);
        }
        self.save_cache();
    }

    fn reply_from_entry(entry: &CacheEntry, stale: bool) -> ArtistProfileReply {
        if entry.not_found {
            return ArtistProfileReply {
                status: "not_found".to_owned(),
                profile: None,
                message: if stale {
                    "No artist information is available for this name (cached answer).".to_owned()
                } else {
                    "No artist information is available for this name.".to_owned()
                },
                attribution: ATTRIBUTION.to_owned(),
                stale,
            };
        }
        let Some(profile) = entry.profile.clone() else {
            return ArtistProfileReply {
                status: "not_found".to_owned(),
                profile: None,
                message: "The artist provider returned no information.".to_owned(),
                attribution: ATTRIBUTION.to_owned(),
                stale,
            };
        };
        ArtistProfileReply {
            status: "found".to_owned(),
            profile: Some(profile),
            message: if stale {
                "Showing cached artist information.".to_owned()
            } else {
                String::new()
            },
            attribution: ATTRIBUTION.to_owned(),
            stale,
        }
    }

    /// Upcoming events are supplementary provider data. A failed or empty
    /// lookup must not turn a valid artist profile into an error.
    fn events(&self, artist: &str, api_key: &str) -> Vec<ArtistEvent> {
        self.wait_turn();
        let path = format!(
            "/2.0/?method=artist.getEvents&artist={}&api_key={}&format=json&autocorrect=1&limit=8",
            encode(artist),
            encode(api_key)
        );
        match eternal_windows::http::get(
            API_HOST,
            &path,
            &[("User-Agent", USER_AGENT)],
            eternal_windows::http::DEFAULT_LIMIT,
        ) {
            Ok(response) if response.is_success() => parse_events_response(&response.body),
            _ => Vec::new(),
        }
    }
}

impl ArtistProfileSource for LastFmProfiles {
    fn lookup(&self, artist: &str) -> ArtistProfileReply {
        let display = artist.trim();
        if display.is_empty() {
            return ArtistProfileReply {
                status: "unavailable".to_owned(),
                message: "An artist name is required.".to_owned(),
                attribution: ATTRIBUTION.to_owned(),
                ..ArtistProfileReply::default()
            };
        }
        let key = display.to_lowercase();
        let cached = self.cached(&key);
        let now = now_epoch();
        if let Some(entry) = &cached {
            let ttl = if entry.not_found {
                NOT_FOUND_TTL
            } else {
                PROFILE_TTL
            };
            if now.saturating_sub(entry.fetched_at_epoch_seconds) < ttl.as_secs() {
                return Self::reply_from_entry(entry, false);
            }
        }

        let Some(api_key) = &self.api_key else {
            return cached.map_or_else(
                || ArtistProfileReply {
                    status: "disabled".to_owned(),
                    message: "Artist information is not configured on this desktop.".to_owned(),
                    attribution: ATTRIBUTION.to_owned(),
                    ..ArtistProfileReply::default()
                },
                |entry| Self::reply_from_entry(&entry, true),
            );
        };

        self.wait_turn();
        let path = format!(
            "/2.0/?method=artist.getInfo&artist={}&api_key={}&format=json&autocorrect=1",
            encode(display),
            encode(api_key)
        );
        let response = eternal_windows::http::get(
            API_HOST,
            &path,
            &[("User-Agent", USER_AGENT)],
            eternal_windows::http::DEFAULT_LIMIT,
        );
        let mut reply = match response {
            Ok(response) if response.is_success() => {
                parse_artist_response(&response.body, display, now)
            }
            Ok(response) => ArtistProfileReply {
                status: "unavailable".to_owned(),
                message: format!(
                    "The artist provider answered with HTTP {}.",
                    response.status
                ),
                attribution: ATTRIBUTION.to_owned(),
                ..ArtistProfileReply::default()
            },
            Err(error) => ArtistProfileReply {
                status: "unavailable".to_owned(),
                message: format!("The artist provider could not be reached: {error:#}"),
                attribution: ATTRIBUTION.to_owned(),
                ..ArtistProfileReply::default()
            },
        };
        if reply.status == "found" {
            if let Some(profile) = &mut reply.profile {
                profile.events = self.events(display, api_key);
            }
        }

        match reply.status.as_str() {
            "found" => {
                if let Some(profile) = &reply.profile {
                    self.remember(
                        key,
                        CacheEntry {
                            profile: Some(profile.clone()),
                            not_found: false,
                            fetched_at_epoch_seconds: now,
                        },
                    );
                }
                reply
            }
            "not_found" => {
                self.remember(
                    key,
                    CacheEntry {
                        profile: None,
                        not_found: true,
                        fetched_at_epoch_seconds: now,
                    },
                );
                reply
            }
            _ => cached.map_or(reply.clone(), |entry| Self::reply_from_entry(&entry, true)),
        }
    }
}

/// The process-wide provider. The cache and rate limiter must survive catalog
/// refreshes and Start/Stop sharing cycles within one desktop launch.
pub fn shared() -> Arc<LastFmProfiles> {
    static PROFILES: OnceLock<Arc<LastFmProfiles>> = OnceLock::new();
    PROFILES
        .get_or_init(|| Arc::new(LastFmProfiles::new()))
        .clone()
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            encoded.push_str(&format!("{byte:02X}"));
        }
    }
    encoded
}

/// Parse the provider's answer without doing any network I/O.
///
/// Last.fm returns provider errors inside a successful HTTP response, so the
/// body is checked before the artist object. An artist with an empty biography
/// is still a found identity; the client can say that no biography is available.
fn parse_artist_response(body: &[u8], requested: &str, now: u64) -> ArtistProfileReply {
    let root: serde_json::Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(_) => {
            return ArtistProfileReply {
                status: "unavailable".to_owned(),
                message: "The artist provider returned an unreadable response.".to_owned(),
                attribution: ATTRIBUTION.to_owned(),
                ..ArtistProfileReply::default()
            }
        }
    };
    if let Some(code) = root.get("error").and_then(serde_json::Value::as_u64) {
        let message = root
            .get("message")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("The artist provider rejected the request.")
            .to_owned();
        let status = match code {
            6 => "not_found",
            10 | 26 => "disabled",
            _ => "unavailable",
        };
        return ArtistProfileReply {
            status: status.to_owned(),
            message,
            attribution: ATTRIBUTION.to_owned(),
            ..ArtistProfileReply::default()
        };
    }
    let Some(artist) = root.get("artist").filter(|value| value.is_object()) else {
        return ArtistProfileReply {
            status: "not_found".to_owned(),
            message: "No artist information is available for this name.".to_owned(),
            attribution: ATTRIBUTION.to_owned(),
            ..ArtistProfileReply::default()
        };
    };
    let name = artist
        .get("name")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(requested)
        .trim()
        .to_owned();
    let url = artist
        .get("url")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let bio = artist
        .get("bio")
        .and_then(|bio| bio.get("summary").or_else(|| bio.get("content")))
        .and_then(serde_json::Value::as_str)
        .map(strip_html)
        .unwrap_or_default();
    let tags = named_children(artist, "tags", "tag", 10);
    let similar = named_children(artist, "similar", "artist", 8);
    let image_url = best_image_url(artist);
    ArtistProfileReply {
        status: "found".to_owned(),
        profile: Some(ArtistProfile {
            provider: PROVIDER.to_owned(),
            name,
            url,
            bio,
            tags,
            similar,
            events: Vec::new(),
            image_url,
            fetched_at_epoch_seconds: now,
        }),
        message: String::new(),
        attribution: ATTRIBUTION.to_owned(),
        stale: false,
    }
}

/// Parse only provider-supplied upcoming events. Missing fields stay empty;
/// events without a title are discarded rather than rendered as blank rows.
fn parse_events_response(body: &[u8]) -> Vec<ArtistEvent> {
    let Ok(root) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let Some(events) = root
        .pointer("/events/event")
        .and_then(serde_json::Value::as_array)
    else {
        return Vec::new();
    };
    events
        .iter()
        .filter_map(|event| {
            let title = event
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .trim();
            if title.is_empty() {
                return None;
            }
            let text = |pointer: &str| {
                event
                    .pointer(pointer)
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned()
            };
            Some(ArtistEvent {
                title: title.to_owned(),
                venue: text("/venue/name"),
                city: text("/venue/location/city"),
                country: text("/venue/location/country"),
                date: {
                    let date = text("/date");
                    if date.is_empty() {
                        text("/startDate")
                    } else {
                        date
                    }
                },
                url: text("/url"),
            })
        })
        .take(8)
        .collect()
}

/// Prefer the largest usable provider image independent of array order.
fn best_image_url(artist: &serde_json::Value) -> Option<String> {
    let mut best: Option<(u8, String)> = None;
    for image in artist
        .get("image")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
    {
        let size = image
            .get("size")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let rank = match size {
            "mega" => 4,
            "extralarge" => 3,
            "large" => 2,
            "medium" => 1,
            "small" => 0,
            _ => continue,
        };
        let url = image
            .get("#text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if url.is_empty() || url.contains("2a96cbd8b46e442fc41c2b86b821562f") {
            continue;
        }
        if best.as_ref().is_none_or(|(best_rank, _)| rank > *best_rank) {
            best = Some((rank, url.to_owned()));
        }
    }
    best.map(|(_, url)| url)
}

fn named_children(
    artist: &serde_json::Value,
    group: &str,
    child: &str,
    limit: usize,
) -> Vec<String> {
    artist
        .get(group)
        .and_then(|value| value.get(child))
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("name").and_then(serde_json::Value::as_str))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .take(limit)
        .map(str::to_owned)
        .collect()
}

/// Provider biographies contain a small amount of HTML and a "Read more" link.
/// This display-only conversion never changes stored provider data.
fn strip_html(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut in_tag = false;
    for character in value.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(character),
            _ => {}
        }
    }
    let text = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r##"{
        "artist": {
            "name": "Latyrx",
            "url": "https://www.last.fm/music/Latyrx",
            "bio": {"summary": "<p>Latyrx is <a href=\"x\">Lateef</a> and Lyrics Born.</p> Read more"},
            "tags": {"tag": [{"name": "hip-hop"}, {"name": "bay area"}]},
            "similar": {"artist": [{"name": "Blackalicious"}, {"name": "Lyrics Born"}]},
            "image": [
                {"size": "small", "#text": "small.jpg"},
                {"size": "extralarge", "#text": "large.jpg"}
            ]
        }
    }"##;

    #[test]
    fn a_profile_keeps_identity_bio_tags_similar_and_attribution() {
        let reply = parse_artist_response(FIXTURE.as_bytes(), "Latyrx", 42);
        assert_eq!(reply.status, "found");
        let profile = reply.profile.unwrap();
        assert_eq!(profile.name, "Latyrx");
        assert_eq!(profile.bio, "Latyrx is Lateef and Lyrics Born. Read more");
        assert_eq!(profile.tags, vec!["hip-hop", "bay area"]);
        assert_eq!(profile.similar, vec!["Blackalicious", "Lyrics Born"]);
        assert_eq!(profile.image_url.as_deref(), Some("large.jpg"));
        assert_eq!(profile.fetched_at_epoch_seconds, 42);
        assert_eq!(reply.attribution, ATTRIBUTION);
    }

    #[test]
    fn provider_not_found_and_invalid_key_are_distinct() {
        let not_found = parse_artist_response(
            br#"{"error":6,"message":"The artist you supplied could not be found"}"#,
            "Nobody",
            1,
        );
        assert_eq!(not_found.status, "not_found");
        let disabled =
            parse_artist_response(br#"{"error":10,"message":"Invalid API key"}"#, "Latyrx", 1);
        assert_eq!(disabled.status, "disabled");
    }

    #[test]
    fn query_values_are_encoded_and_html_is_not_displayed() {
        assert_eq!(encode("Lady Don't Tek No"), "Lady%20Don%27t%20Tek%20No");
        assert_eq!(strip_html("<b>A &amp; B</b>"), "A & B");
    }

    #[test]
    fn largest_lastfm_image_wins_regardless_of_array_order() {
        let body = r##"{"artist":{"name":"A","image":[{"size":"large","#text":"large.jpg"},{"size":"mega","#text":"mega.jpg"},{"size":"small","#text":"small.jpg"}]}}"##;
        let reply = parse_artist_response(body.as_bytes(), "A", 1);
        assert_eq!(
            reply.profile.unwrap().image_url.as_deref(),
            Some("mega.jpg")
        );
    }

    #[test]
    fn concerts_are_parsed_only_when_the_provider_returns_events() {
        let events = parse_events_response(
            br#"{"events":{"event":[{"title":"Latyrx","venue":{"name":"The Independent","location":{"city":"San Francisco","country":"United States"}},"date":"Fri, 01 Nov 2026","url":"https://www.last.fm/event/1"},{"venue":{"name":"No title"}}]}}"#,
        );
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Latyrx");
        assert_eq!(events[0].venue, "The Independent");
        assert_eq!(events[0].city, "San Francisco");
        assert_eq!(events[0].date, "Fri, 01 Nov 2026");
        assert!(parse_events_response(br#"{"events":{}}"#).is_empty());
    }

    #[test]
    fn placeholder_artist_image_is_not_forwarded() {
        let body = r##"{"artist":{"name":"A","image":[{"size":"extralarge","#text":"https://lastfm.freetls.fastly.net/i/u/300x300/2a96cbd8b46e442fc41c2b86b821562f.png"}]}}"##;
        let reply = parse_artist_response(body.as_bytes(), "A", 1);
        assert_eq!(reply.profile.unwrap().image_url, None);
    }
}
