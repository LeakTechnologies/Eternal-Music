//! Local-first mix selection.
//!
//! A mix extends a queue with candidates from the current library only. The
//! selector never performs network I/O or mutates metadata; callers supply an
//! already-filtered track pool and decide whether a candidate can be played on
//! the current surface.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// One playable-track fact used by mix selection.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MixTrack {
    pub track_id: u64,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub rating: Option<u8>,
    #[serde(default)]
    pub play_count: u32,
    #[serde(default)]
    pub skip_count: u32,
    #[serde(default)]
    pub explicit: bool,
    #[serde(default = "default_available")]
    pub available: bool,
}

fn default_available() -> bool {
    true
}

/// One mix request. `seed_tracks` are the songs/list currently playing or just
/// ended; `exclude` includes the current queue and recently played history.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MixRequest {
    #[serde(default)]
    pub seed_tracks: Vec<u64>,
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub exclude: Vec<u64>,
    #[serde(default)]
    pub exclude_explicit: bool,
    #[serde(default)]
    pub seed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MixPick {
    pub track_id: u64,
    pub score: f64,
    pub reasons: Vec<String>,
}

struct SeedProfile {
    artists: HashSet<String>,
    genres: HashSet<String>,
    albums: HashSet<String>,
    years: Vec<i32>,
}

fn normalized(value: &str) -> String {
    value.trim().to_lowercase()
}

fn artist_names(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(normalized)
        .filter(|name| !name.is_empty())
        .collect()
}

fn seed_profile(tracks: &HashMap<u64, &MixTrack>, seed_ids: &[u64]) -> SeedProfile {
    let mut profile = SeedProfile {
        artists: HashSet::new(),
        genres: HashSet::new(),
        albums: HashSet::new(),
        years: Vec::new(),
    };
    for id in seed_ids {
        let Some(track) = tracks.get(id) else {
            continue;
        };
        profile.artists.extend(artist_names(&track.artist));
        if let Some(genre) = track
            .genre
            .as_deref()
            .map(normalized)
            .filter(|g| !g.is_empty())
        {
            profile.genres.insert(genre);
        }
        let album = normalized(&track.album);
        if !album.is_empty() {
            profile.albums.insert(album);
        }
        if let Some(year) = track.year.filter(|year| *year > 0) {
            profile.years.push(year);
        }
    }
    profile
}

fn score_candidate(track: &MixTrack, profile: &SeedProfile) -> (f64, Vec<String>) {
    let mut score = 0.0_f64;
    let mut reasons = Vec::new();

    let shared_artists = artist_names(&track.artist)
        .into_iter()
        .filter(|name| profile.artists.contains(name))
        .count();
    if shared_artists > 0 {
        score += 4.0 + (shared_artists.saturating_sub(1).min(2) as f64) * 0.5;
        reasons.push("shared artist".to_owned());
    }

    if let Some(genre) = track.genre.as_deref().map(normalized) {
        if !genre.is_empty() && profile.genres.contains(&genre) {
            score += 3.0;
            reasons.push("shared genre".to_owned());
        }
    }

    let album = normalized(&track.album);
    if !album.is_empty() && profile.albums.contains(&album) {
        score += 1.5;
        reasons.push("same album".to_owned());
    }

    if let (Some(year), false) = (
        track.year.filter(|year| *year > 0),
        profile.years.is_empty(),
    ) {
        let nearest = profile
            .years
            .iter()
            .map(|seed_year| (seed_year - year).abs())
            .min()
            .unwrap_or(99);
        let proximity = (1.5 - (nearest.min(15) as f64 / 10.0)).max(0.0);
        if proximity > 0.0 {
            score += proximity;
            reasons.push("nearby era".to_owned());
        }
    }

    if let Some(rating) = track.rating {
        if rating > 0 {
            score += (rating.min(100) as f64 / 100.0) * 3.0;
            reasons.push("rated".to_owned());
        }
    }
    if track.play_count > 0 {
        let familiarity = ((track.play_count as f64 + 1.0).ln() / 8.0).min(1.2);
        score += familiarity;
        reasons.push("familiar".to_owned());
    }
    if track.skip_count > 0 {
        let penalty = (track.skip_count as f64 * 0.75).min(3.0);
        score -= penalty;
        reasons.push("skip penalty".to_owned());
    }

    (score, reasons)
}

fn noise(seed: u64, track_id: u64) -> f64 {
    let mut value = seed
        .wrapping_add(track_id.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^= value >> 31;
    (value >> 11) as f64 / ((1_u64 << 53) as f64)
}

/// Select up to `request.count` continuation tracks. Selection is deterministic
/// for one request and seed, and enforces artist/album diversity before relaxing
/// the caps only if the library is too small to fill the batch.
pub fn select_mix(tracks: &[MixTrack], request: &MixRequest) -> Vec<MixPick> {
    let count = request.count.min(100);
    if count == 0 {
        return Vec::new();
    }
    let excluded: HashSet<u64> = request
        .exclude
        .iter()
        .copied()
        .chain(request.seed_tracks.iter().copied())
        .collect();
    let by_id = tracks
        .iter()
        .filter(|track| track.available)
        .map(|track| (track.track_id, track))
        .collect::<HashMap<_, _>>();
    let profile = seed_profile(&by_id, &request.seed_tracks);

    let mut scored: Vec<(MixPick, String, String)> = tracks
        .iter()
        .filter(|track| {
            track.available
                && !excluded.contains(&track.track_id)
                && !(request.exclude_explicit && track.explicit)
        })
        .map(|track| {
            let (base_score, reasons) = score_candidate(track, &profile);
            let score = base_score + noise(request.seed, track.track_id) * 1.5;
            (
                MixPick {
                    track_id: track.track_id,
                    score,
                    reasons,
                },
                normalized(&track.artist),
                normalized(&track.album),
            )
        })
        .collect();
    scored.sort_by(|left, right| {
        right
            .0
            .score
            .partial_cmp(&left.0.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.0.track_id.cmp(&right.0.track_id))
    });

    let max_artist = if count >= 6 { 2 } else { 1 };
    let mut artist_counts: HashMap<String, usize> = HashMap::new();
    let mut album_counts: HashMap<String, usize> = HashMap::new();
    let mut picks = Vec::with_capacity(count);
    let mut picked_ids = HashSet::new();

    for allow_repeat in [false, true] {
        for (pick, artist, album) in &scored {
            if picks.len() >= count {
                break;
            }
            if picked_ids.contains(&pick.track_id) {
                continue;
            }
            if !allow_repeat {
                if artist_counts.get(artist).copied().unwrap_or(0) >= max_artist {
                    continue;
                }
                if album_counts.get(album).copied().unwrap_or(0) >= 1 {
                    continue;
                }
            }
            artist_counts
                .entry(artist.clone())
                .and_modify(|value| *value += 1)
                .or_insert(1);
            album_counts
                .entry(album.clone())
                .and_modify(|value| *value += 1)
                .or_insert(1);
            picked_ids.insert(pick.track_id);
            picks.push(MixPick {
                track_id: pick.track_id,
                score: pick.score,
                reasons: pick.reasons.clone(),
            });
        }
        if picks.len() >= count {
            break;
        }
    }
    picks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u64, artist: &str, album: &str, genre: &str) -> MixTrack {
        MixTrack {
            track_id: id,
            artist: artist.to_owned(),
            album: album.to_owned(),
            genre: Some(genre.to_owned()),
            available: true,
            ..MixTrack::default()
        }
    }

    #[test]
    fn shared_artist_and_genre_rank_above_unrelated_tracks() {
        let tracks = vec![
            track(1, "Seed Artist", "Seed Album", "Pop"),
            track(2, "Seed Artist", "Other", "Pop"),
            track(3, "Neighbor", "Different", "Pop"),
            track(4, "Stranger", "Elsewhere", "Metal"),
        ];
        let picks = select_mix(
            &tracks,
            &MixRequest {
                seed_tracks: vec![1],
                count: 2,
                seed: 7,
                ..MixRequest::default()
            },
        );
        assert_eq!(picks.len(), 2);
        assert!(picks.iter().any(|pick| pick.track_id == 2));
        assert!(picks.iter().any(|pick| pick.track_id == 3));
        assert!(picks
            .iter()
            .find(|pick| pick.track_id == 2)
            .unwrap()
            .reasons
            .contains(&"shared artist".to_owned()));
    }

    #[test]
    fn exclusion_explicit_unavailable_and_seed_are_hard_filters() {
        let mut explicit = track(5, "Seed Artist", "Other", "Pop");
        explicit.explicit = true;
        let mut unavailable = track(6, "Seed Artist", "Other", "Pop");
        unavailable.available = false;
        let tracks = vec![
            track(1, "Seed Artist", "Seed Album", "Pop"),
            track(2, "Seed Artist", "Other", "Pop"),
            explicit,
            unavailable,
        ];
        let picks = select_mix(
            &tracks,
            &MixRequest {
                seed_tracks: vec![1],
                exclude: vec![2],
                count: 10,
                exclude_explicit: true,
                seed: 1,
            },
        );
        assert!(picks.is_empty());
    }

    #[test]
    fn selection_is_deterministic_and_has_no_duplicates() {
        let tracks = (1..=12)
            .map(|id| {
                track(
                    id,
                    &format!("Artist {}", id % 4),
                    &format!("Album {}", id % 3),
                    "Pop",
                )
            })
            .collect::<Vec<_>>();
        let request = MixRequest {
            seed_tracks: vec![1, 2],
            count: 8,
            seed: 42,
            ..MixRequest::default()
        };
        let first = select_mix(&tracks, &request);
        let second = select_mix(&tracks, &request);
        assert_eq!(first, second);
        let mut ids = first.iter().map(|pick| pick.track_id).collect::<Vec<_>>();
        let len = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), len);
        assert!(!ids.contains(&1) && !ids.contains(&2));
        assert!(len <= 8);
    }

    #[test]
    fn small_libraries_relax_diversity_to_fill_the_batch() {
        let tracks = vec![
            track(1, "Seed", "A", "Pop"),
            track(2, "Same", "B", "Pop"),
            track(3, "Same", "B", "Pop"),
            track(4, "Same", "B", "Pop"),
        ];
        let picks = select_mix(
            &tracks,
            &MixRequest {
                seed_tracks: vec![1],
                count: 3,
                seed: 3,
                ..MixRequest::default()
            },
        );
        assert_eq!(picks.len(), 3);
    }

    #[test]
    fn featured_credit_separator_is_understood_without_displaying_it() {
        let tracks = vec![
            track(1, "Lead", "Seed Album", "Pop"),
            track(2, "Lead; Guest", "Other", "Pop"),
            track(3, "Nobody", "Elsewhere", "Metal"),
        ];
        let picks = select_mix(
            &tracks,
            &MixRequest {
                seed_tracks: vec![1],
                count: 1,
                seed: 5,
                ..MixRequest::default()
            },
        );
        assert_eq!(picks[0].track_id, 2);
    }
}
