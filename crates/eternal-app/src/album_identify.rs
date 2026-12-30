use serde_json::Value;

#[derive(Debug, Clone)]
pub struct ReleaseCandidate {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub release_date: Option<String>,
    pub track_count: Option<u32>,
    pub score: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct TrackProposal {
    pub track_id: eternal_core::model::TrackId,
    pub current_title: String,
    pub current_artist: String,
    pub current_album: String,
    pub current_track_number: Option<u32>,
    pub proposed_title: String,
    pub proposed_artist: String,
    pub proposed_album: String,
    pub proposed_album_artist: String,
    pub proposed_track_number: Option<u32>,
    pub proposed_disc_number: Option<u32>,
    pub proposed_year: Option<i32>,
    pub proposed_release_date: Option<String>,
    pub recording_mbid: String,
    pub release_mbid: String,
}

fn clean(s: &str) -> String {
    s.replace('"', " ").trim().to_string()
}

fn enc(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            ' ' => "+".to_string(),
            _ => format!("%{:02X}", c as u32),
        })
        .collect()
}

pub fn search_releases(album: &str, artist: &str) -> Result<Vec<ReleaseCandidate>, String> {
    let query = match (album.trim().is_empty(), artist.trim().is_empty()) {
        (false, false) => format!(
            "release:\"{}\" AND artist:\"{}\"",
            clean(album),
            clean(artist)
        ),
        (false, true) => format!("release:\"{}\"", clean(album)),
        (true, false) => format!("artist:\"{}\"", clean(artist)),
        (true, true) => return Err("No album or artist to search for.".into()),
    };
    let path = format!("/ws/2/release?query={}&fmt=json&limit=8", enc(&query));
    let body = eternal_sync::musicbrainz_get(&path)?;
    let releases = body
        .get("releases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for rel in releases {
        let id = rel
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if id.is_empty() {
            continue;
        }
        let title = rel
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let artist = rel
            .get("artist-credit")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|p| {
                        p.get("name").and_then(Value::as_str).or_else(|| {
                            p.get("artist")
                                .and_then(|x| x.get("name"))
                                .and_then(Value::as_str)
                        })
                    })
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        let release_date = rel
            .get("date")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|date| !date.is_empty())
            .map(str::to_owned);
        let year = release_date
            .as_deref()
            .and_then(|d| d.get(0..4))
            .and_then(|y| y.parse::<i32>().ok());
        let track_count = rel
            .get("track-count")
            .and_then(Value::as_u64)
            .map(|n| n as u32);
        let score = rel.get("score").and_then(Value::as_i64);
        out.push(ReleaseCandidate {
            id,
            title,
            artist,
            year,
            release_date,
            track_count,
            score,
        });
    }
    Ok(out)
}

pub fn fetch_release_tracks(
    release_mbid: &str,
) -> Result<
    (
        String,
        String,
        Option<i32>,
        Option<String>,
        Vec<(
            Option<u32>,
            Option<u32>,
            String,
            String,
            String,
            Option<u64>,
        )>,
    ),
    String,
> {
    let path = format!(
        "/ws/2/release/{}?inc=recordings+artist-credits&fmt=json",
        enc(release_mbid)
    );
    let body = eternal_sync::musicbrainz_get(&path)?;
    let title = body
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let artist = body
        .get("artist-credit")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    p.get("name").and_then(Value::as_str).or_else(|| {
                        p.get("artist")
                            .and_then(|x| x.get("name"))
                            .and_then(Value::as_str)
                    })
                })
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    let release_date = body
        .get("date")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|date| !date.is_empty())
        .map(str::to_owned);
    let year = release_date
        .as_deref()
        .and_then(|d| d.get(0..4))
        .and_then(|y| y.parse::<i32>().ok());
    let mut tracks = Vec::new();
    let media = body
        .get("media")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for (disc_idx, medium) in media.iter().enumerate() {
        let disc = medium
            .get("position")
            .and_then(Value::as_u64)
            .map(|n| n as u32)
            .or(Some((disc_idx + 1) as u32));
        let medium_tracks = medium
            .get("tracks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for t in medium_tracks {
            let track_no = t.get("position").and_then(Value::as_u64).map(|n| n as u32);
            let rec = t.get("recording").cloned().unwrap_or(Value::Null);
            let rec_title = rec
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let rec_artist = rec
                .get("artist-credit")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|p| {
                            p.get("name").and_then(Value::as_str).or_else(|| {
                                p.get("artist")
                                    .and_then(|x| x.get("name"))
                                    .and_then(Value::as_str)
                            })
                        })
                        .collect::<Vec<_>>()
                        .join("")
                })
                .unwrap_or_else(|| artist.clone());
            let rec_id = rec
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let duration_ms = t
                .get("length")
                .and_then(Value::as_u64)
                .or_else(|| rec.get("length").and_then(Value::as_u64));
            tracks.push((disc, track_no, rec_title, rec_artist, rec_id, duration_ms));
        }
    }
    Ok((title, artist, year, release_date, tracks))
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn parse_leading_number(name: &str) -> Option<u32> {
    let bytes = name.trim().as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    let n: u32 = name[..i].parse().ok()?;
    let rest = name[i..].trim_start();
    if rest.starts_with('-') || rest.starts_with('.') || rest.starts_with(' ') || rest.is_empty() {
        Some(n)
    } else {
        None
    }
}

pub fn build_proposals(
    tracks: &[eternal_core::model::Track],
    release_mbid: &str,
    release_title: &str,
    release_artist: &str,
    release_year: Option<i32>,
    release_date: Option<&str>,
    release_tracks: &[(
        Option<u32>,
        Option<u32>,
        String,
        String,
        String,
        Option<u64>,
    )],
) -> Vec<TrackProposal> {
    let mut used = vec![false; release_tracks.len()];
    let mut out = Vec::new();
    for t in tracks {
        let t_title = t.name.clone().unwrap_or_default();
        let t_artist = t.artist.clone().unwrap_or_default();
        let t_album = t.album.clone().unwrap_or_default();
        let mut chosen: Option<usize> = None;
        // 1) disc+track number
        let track_no = t.track_number.or_else(|| parse_leading_number(&t_title));
        if let Some(tn) = track_no {
            for (i, (disc, no, _, _, _, _)) in release_tracks.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let disc_ok = t.disc_number.is_none() || *disc == t.disc_number || *disc == Some(1);
                if disc_ok && *no == Some(tn) {
                    chosen = Some(i);
                    break;
                }
            }
        }
        // 2) normalized title
        if chosen.is_none() {
            let nt = norm(&t_title);
            if !nt.is_empty() {
                for (i, (_, _, title, _, _, _)) in release_tracks.iter().enumerate() {
                    if used[i] {
                        continue;
                    }
                    if norm(title) == nt {
                        chosen = Some(i);
                        break;
                    }
                }
            }
        }
        // 3) duration proximity (within 2s)
        if chosen.is_none() {
            if let Some(td) = t.duration_ms {
                for (i, (_, _, _, _, _, rd)) in release_tracks.iter().enumerate() {
                    if used[i] {
                        continue;
                    }
                    if let Some(rd) = rd {
                        let diff = if td > *rd { td - *rd } else { *rd - td };
                        if diff <= 2_000 {
                            chosen = Some(i);
                            break;
                        }
                    }
                }
            }
        }
        let Some(i) = chosen else {
            continue;
        };
        used[i] = true;
        let (disc, no, rec_title, rec_artist, rec_id, _) = &release_tracks[i];
        out.push(TrackProposal {
            track_id: t.track_id,
            current_title: t_title,
            current_artist: t_artist,
            current_album: t_album,
            current_track_number: t.track_number,
            proposed_title: rec_title.clone(),
            proposed_artist: rec_artist.clone(),
            proposed_album: release_title.to_string(),
            proposed_album_artist: release_artist.to_string(),
            proposed_track_number: *no,
            proposed_disc_number: *disc,
            proposed_year: release_year,
            proposed_release_date: release_date.map(str::to_owned),
            recording_mbid: rec_id.clone(),
            release_mbid: release_mbid.to_string(),
        });
    }
    out
}

#[derive(Debug, Clone)]
pub struct RecordingCandidate {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub year: Option<i32>,
    pub release_date: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub duration_ms: Option<u64>,
}

pub fn search_recordings(title: &str, artist: &str) -> Result<Vec<RecordingCandidate>, String> {
    let query = match (title.trim().is_empty(), artist.trim().is_empty()) {
        (false, false) => format!(
            "recording:\"{}\" AND artist:\"{}\"",
            clean(title),
            clean(artist)
        ),
        (false, true) => format!("recording:\"{}\"", clean(title)),
        (true, false) => format!("artist:\"{}\"", clean(artist)),
        (true, true) => return Err("No title or artist to search for.".into()),
    };
    let path = format!(
        "/ws/2/recording?query={}&fmt=json&limit=8&inc=releases+artist-credits",
        enc(&query)
    );
    let body = eternal_sync::musicbrainz_get(&path)?;
    let recs = body
        .get("recordings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for rec in recs {
        let id = rec
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if id.is_empty() {
            continue;
        }
        let title = rec
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let artist = rec
            .get("artist-credit")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|p| {
                        p.get("name").and_then(Value::as_str).or_else(|| {
                            p.get("artist")
                                .and_then(|x| x.get("name"))
                                .and_then(Value::as_str)
                        })
                    })
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        let duration_ms = rec.get("length").and_then(Value::as_u64);
        let rel = rec
            .get("releases")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .cloned()
            .unwrap_or(Value::Null);
        let album = rel
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let album_artist = rel
            .get("artist-credit")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|p| {
                        p.get("name").and_then(Value::as_str).or_else(|| {
                            p.get("artist")
                                .and_then(|x| x.get("name"))
                                .and_then(Value::as_str)
                        })
                    })
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_else(|| artist.clone());
        let release_date = rel
            .get("date")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|date| !date.is_empty())
            .map(str::to_owned);
        let year = release_date
            .as_deref()
            .and_then(|d| d.get(0..4))
            .and_then(|y| y.parse::<i32>().ok());
        let (track_number, disc_number) = rel
            .get("media")
            .and_then(Value::as_array)
            .and_then(|m| m.first())
            .map(|m| {
                let disc = m.get("position").and_then(Value::as_u64).map(|n| n as u32);
                let tn = m
                    .get("track")
                    .and_then(Value::as_array)
                    .and_then(|t| t.first())
                    .and_then(|t| t.get("number"))
                    .and_then(Value::as_str)
                    .and_then(|n| n.parse::<u32>().ok())
                    .or_else(|| {
                        m.get("track-offset")
                            .and_then(Value::as_u64)
                            .map(|n| (n + 1) as u32)
                    });
                (tn, disc)
            })
            .unwrap_or((None, None));
        out.push(RecordingCandidate {
            id,
            title,
            artist,
            album,
            album_artist,
            year,
            release_date,
            track_number,
            disc_number,
            duration_ms,
        });
    }
    Ok(out)
}
