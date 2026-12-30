use std::collections::{HashMap, VecDeque};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArtistCreditCache {
    version: u32,
    #[serde(default)]
    entries: HashMap<String, serde_json::Value>,
    #[serde(default)]
    overrides: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Candidate {
    artist: String,
    title: String,
    album: String,
    duration_ms: Option<u64>,
    retries: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Attempt {
    retries: u32,
    last_attempt_unix: u64,
    #[serde(default)]
    last_error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Progress {
    #[serde(default)]
    failed: HashMap<String, Attempt>,
    #[serde(default)]
    cancelled: Vec<String>,
    #[serde(default)]
    no_match: Vec<String>,
}

fn main() -> anyhow::Result<()> {
    let mut db = default_library_db();
    let mut credits_path = default_credits_path();
    let mut limit: usize = 25;
    let mut max_retries: u32 = 3;
    let mut cooldown_secs: u64 = 5;
    let mut dry_run = false;
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--db" => db = PathBuf::from(args.next().unwrap_or_default()),
            "--credits" => credits_path = PathBuf::from(args.next().unwrap_or_default()),
            "--limit" => {
                limit = args
                    .next()
                    .unwrap_or_else(|| "25".into())
                    .parse()
                    .unwrap_or(25)
            }
            "--max-retries" => {
                max_retries = args
                    .next()
                    .unwrap_or_else(|| "3".into())
                    .parse()
                    .unwrap_or(3)
            }
            "--cooldown-secs" => {
                cooldown_secs = args
                    .next()
                    .unwrap_or_else(|| "5".into())
                    .parse()
                    .unwrap_or(5)
            }
            "--dry-run" => dry_run = true,
            "--help" | "-h" => {
                eprintln!("Usage: enrich_artist_credits [--db LIB.db] [--credits artist-credits.json] [--limit N] [--max-retries N] [--cooldown-secs N] [--dry-run]");
                return Ok(());
            }
            _ => {}
        }
    }

    let mut cache = load_cache(&credits_path);
    let mut progress = load_progress(&credits_path);
    let conn = Connection::open(&db)?;
    let mut stmt = conn.prepare(
        "SELECT name, artist, album, duration_ms FROM tracks ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<i64>>(3)?,
        ))
    })?;

    let mut queue: VecDeque<Candidate> = VecDeque::new();
    let mut seen = std::collections::HashSet::new();
    let now = unix_now();
    for row in rows {
        let (title, artist, album, duration_ms) = row?;
        let title = title.unwrap_or_default();
        let artist = artist.unwrap_or_default();
        let album = album.unwrap_or_default();
        if title.trim().is_empty() || artist.trim().is_empty() {
            continue;
        }
        let key = credit_key(&artist, &title, &album);
        if !seen.insert(key.clone()) {
            continue;
        }
        if cache.entries.contains_key(&key) || cache.overrides.contains_key(&key) {
            continue;
        }
        if progress.cancelled.contains(&key) || progress.no_match.contains(&key) {
            continue;
        }
        if !needs_enrichment(&artist, &title) {
            continue;
        }
        if let Some(a) = progress.failed.get(&key) {
            let wait = cooldown_secs.saturating_mul(a.retries.max(1) as u64);
            if now.saturating_sub(a.last_attempt_unix) < wait {
                continue;
            }
        }
        queue.push_back(Candidate {
            artist,
            title,
            album,
            duration_ms: duration_ms.map(|v| v.max(0) as u64),
            retries: progress.failed.get(&key).map(|a| a.retries).unwrap_or(0),
        });
    }

    let total = queue.len();
    let mut processed = 0usize;
    let mut added = 0usize;
    let mut cancelled = 0usize;
    let mut no_match = 0usize;
    while let Some(mut cand) = queue.pop_front() {
        if processed >= limit {
            queue.push_front(cand);
            break;
        }
        processed += 1;
        let key = credit_key(&cand.artist, &cand.title, &cand.album);
        match lookup_one(&cand) {
            Ok(Some(value)) => {
                cache.entries.insert(key.clone(), value);
                progress.failed.remove(&key);
                added += 1;
                eprintln!("ok: {} - {}", cand.artist, cand.title);
            }
            Ok(None) => {
                progress.no_match.push(key.clone());
                no_match += 1;
                eprintln!("no match: {} - {}", cand.artist, cand.title);
            }
            Err(err) => {
                cand.retries += 1;
                progress.failed.insert(
                    key.clone(),
                    Attempt {
                        retries: cand.retries,
                        last_attempt_unix: unix_now(),
                        last_error: err.to_string(),
                    },
                );
                eprintln!(
                    "err (attempt {}/{}): {} - {} :: {}",
                    cand.retries, max_retries, cand.artist, cand.title, err
                );
                if cand.retries < max_retries {
                    thread::sleep(Duration::from_secs(cooldown_secs * cand.retries as u64));
                    queue.push_back(cand); // requeue with cooldown
                } else {
                    progress.cancelled.push(key.clone());
                    cancelled += 1;
                    eprintln!("cancelled after retries: {} - {}", cand.artist, cand.title);
                }
            }
        }
        thread::sleep(Duration::from_millis(250));
    }

    if !dry_run {
        save_cache(&credits_path, &cache)?;
        save_progress(&credits_path, &progress)?;
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "status":"ok","dry_run":dry_run,"candidates":total,"processed":processed,"added":added,"no_match":no_match,"cancelled":cancelled,"remaining":queue.len()
        }))?
    );
    Ok(())
}

fn needs_enrichment(artist: &str, title: &str) -> bool {
    let a = artist.to_lowercase();
    let t = title.to_lowercase();
    let has_feat = a.contains(" feat")
        || a.contains(" ft.")
        || a.contains(" featuring")
        || t.contains("(feat")
        || t.contains("(ft.")
        || t.contains("featuring");
    let multi = artist.contains(';')
        || artist.contains("&")
        || artist.contains(" x ")
        || artist.to_lowercase().contains(" x ");
    // enrich plain single-artist tracks (MB may reveal featured/collab credits) but skip obvious structured ones
    !has_feat && !multi
}

fn album_base_title(value: &str) -> String {
    let mut base = value.trim().to_owned();
    loop {
        let trimmed = base.trim_end();
        let Some((open, close)) = trimmed.chars().last().and_then(|last| match last {
            ')' => Some(('(', ')')),
            ']' => Some(('[', ']')),
            _ => None,
        }) else {
            break;
        };
        let Some(start) = trimmed.rfind(open) else {
            break;
        };
        let suffix = trimmed[start + 1..trimmed.len() - 1].to_ascii_lowercase();
        let edition = [
            "deluxe",
            "expanded",
            "special",
            "bonus",
            "remaster",
            "anniversary",
            "japanese",
            "target",
            "exclusive",
        ]
        .iter()
        .any(|word| suffix.contains(word));
        if !edition {
            break;
        }
        let _ = close;
        base = trimmed[..start]
            .trim_end()
            .trim_end_matches('-')
            .trim_end()
            .to_owned();
        if base.is_empty() {
            break;
        }
    }
    base
}

fn lookup_one(c: &Candidate) -> Result<Option<serde_json::Value>, String> {
    let base_album = album_base_title(&c.album);
    let query = format!(
        "recording:\"{}\" AND artist:\"{}\"{}",
        clean(&c.title),
        clean(&c.artist),
        if base_album.trim().is_empty() {
            String::new()
        } else {
            format!(" AND release:\"{}\"", clean(&base_album))
        }
    );
    let path = format!(
        "/ws/2/recording/?query={}&fmt=json&limit=5&inc=artist-credits+releases",
        urlenc(&query)
    );
    let value = eternal_sync::musicbrainz_get(&path)?;
    let recs = value
        .get("recordings")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut best: Option<(i32, serde_json::Value)> = None;
    for rec in recs {
        let rtitle = rec
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let ac = rec
            .get("artist-credit")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut credits = Vec::new();
        let mut display = String::new();
        let mut artist_names = Vec::new();
        let mut featured = false;
        for (index, item) in ac.iter().enumerate() {
            if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                let join = item
                    .get("joinphrase")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if index > 0 {
                    let previous_join = ac
                        .get(index - 1)
                        .and_then(|previous| previous.get("joinphrase"))
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_lowercase();
                    if previous_join.contains("feat") || previous_join.contains("ft") {
                        featured = true;
                    }
                }
                display.push_str(name);
                display.push_str(join);
                artist_names.push(name.to_lowercase());
                credits.push(serde_json::json!({
                    "name": name,
                    "credited_name": name,
                    "join_phrase": join,
                    "role": if featured { "featured" } else { "primary" },
                    "source": "music_brainz",
                    "artist_mbid": item.get("artist").and_then(|a|a.get("id")).and_then(|v|v.as_str())
                }));
            }
        }
        if credits.is_empty() {
            continue;
        }
        let mut score = 0i32;
        if rtitle.to_lowercase() == c.title.to_lowercase() {
            score += 3;
        } else if rtitle.to_lowercase().contains(&c.title.to_lowercase()) {
            score += 1;
        }
        if artist_names.iter().any(|n| n == &c.artist.to_lowercase()) {
            score += 3;
        }
        if display.to_lowercase().contains(&c.artist.to_lowercase()) {
            score += 1;
        }
        // release disambiguation
        let rel_match = rec
            .get("releases")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|r| r.get("title").and_then(|v| v.as_str()))
            .any(|t| album_base_title(t).to_lowercase() == base_album.to_lowercase());
        if rel_match {
            score += 2;
        }
        // duration disambiguation
        if let (Some(local), Some(remote)) =
            (c.duration_ms, rec.get("length").and_then(|v| v.as_u64()))
        {
            let diff = local.abs_diff(remote);
            if diff <= 2_000 {
                score += 2;
            } else if diff > 10_000 {
                score -= 2;
            }
        }
        let interesting = credits.len() > 1 || display.to_lowercase() != c.artist.to_lowercase();
        if !interesting {
            continue;
        }
        let val = serde_json::json!({
            "raw_artist": c.artist,
            "credits": credits,
            "display_credit": display,
            "scrobble_artist": display,
            "source": "music_brainz",
            "recording_mbid": rec.get("id").and_then(|v| v.as_str()),
            "provenance": {
                "source": "music_brainz",
                "recording_mbid": rec.get("id").and_then(|v| v.as_str()),
                "lookup_query": query,
                "fetched_at_unix": unix_now(),
                "score": score
            }
        });
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, val));
        }
    }
    Ok(best.and_then(|(score, v)| if score >= 5 { Some(v) } else { None }))
}

fn load_cache(path: &PathBuf) -> ArtistCreditCache {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(ArtistCreditCache {
            version: 1,
            entries: HashMap::new(),
            overrides: HashMap::new(),
        })
}
fn save_cache(path: &PathBuf, cache: &ArtistCreditCache) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(cache)?)?;
    Ok(())
}
fn load_progress(credits_path: &PathBuf) -> Progress {
    let p = credits_path.with_extension("enrich-progress.json");
    fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Progress {
            failed: HashMap::new(),
            cancelled: Vec::new(),
            no_match: Vec::new(),
        })
}
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
fn save_progress(credits_path: &PathBuf, progress: &Progress) -> anyhow::Result<()> {
    let p = credits_path.with_extension("enrich-progress.json");
    fs::write(p, serde_json::to_string_pretty(progress)?)?;
    Ok(())
}
fn default_library_db() -> PathBuf {
    env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Music")
        .join("Eternal")
        .join("Eternal Music Library.db")
}
fn default_credits_path() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Eternal")
        .join("artist-credits.json")
}
fn credit_key(artist: &str, title: &str, album: &str) -> String {
    format!(
        "{}\u{001f}{}\u{001f}{}",
        artist.trim().to_lowercase(),
        title.trim().to_lowercase(),
        album.trim().to_lowercase()
    )
}
fn clean(s: &str) -> String {
    s.replace('"', " ")
}
fn urlenc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                o.push(b as char)
            }
            b' ' => o.push_str("%20"),
            _ => o.push_str(&format!("%{:02X}", b)),
        }
    }
    o
}
