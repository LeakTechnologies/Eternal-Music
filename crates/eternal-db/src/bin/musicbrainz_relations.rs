use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() -> anyhow::Result<()> {
    let mut args = env::args().skip(1);
    let mut artist = String::new();
    let mut mbid = String::new();
    let mut cache_dir = default_cache_dir();
    let mut local_only = false;
    let mut refresh = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--artist" => artist = args.next().unwrap_or_default(),
            "--mbid" => mbid = args.next().unwrap_or_default(),
            "--cache-dir" => cache_dir = PathBuf::from(args.next().unwrap_or_default()),
            "--local-only" => local_only = true,
            "--refresh" => refresh = true,
            "--help" | "-h" => {
                eprintln!("Usage: musicbrainz_relations --artist NAME | --mbid MBID [--cache-dir DIR] [--local-only] [--refresh]");
                return Ok(());
            }
            _ => {}
        }
    }
    fs::create_dir_all(&cache_dir)?;
    if mbid.is_empty() {
        if artist.is_empty() {
            anyhow::bail!("provide --artist or --mbid");
        }
        mbid = search_artist_mbid(&artist, &cache_dir, local_only, refresh)?;
        eprintln!("mbid={mbid}");
    }
    let doc = fetch_artist_relations(&mbid, &cache_dir, local_only, refresh)?;
    println!("{}", serde_json::to_string_pretty(&doc)?);
    Ok(())
}

fn default_cache_dir() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Eternal")
        .join("musicbrainz-cache")
}

fn search_artist_mbid(
    name: &str,
    cache_dir: &PathBuf,
    local_only: bool,
    refresh: bool,
) -> anyhow::Result<String> {
    let key = format!("search-artist-{}.json", sanitize(name));
    let url = format!(
        "https://musicbrainz.org/ws/2/artist/?query=artist:{}&fmt=json&limit=1",
        urlencoding(name)
    );
    let body = get_cached(
        &url,
        &cache_dir.join(key),
        cache_dir,
        local_only,
        refresh,
        "search",
    )?;
    let v: serde_json::Value = serde_json::from_str(&body)?;
    let id = v["artists"][0]["id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("artist not found in local cache/search result"))?;
    Ok(id.to_owned())
}

fn fetch_artist_relations(
    mbid: &str,
    cache_dir: &PathBuf,
    local_only: bool,
    refresh: bool,
) -> anyhow::Result<serde_json::Value> {
    let key = format!("artist-rels-{}.json", sanitize(mbid));
    let cache_file = cache_dir.join(&key);
    let source_mode = if !refresh && cache_file.is_file() {
        "local-cache"
    } else if local_only {
        "local-only-miss"
    } else {
        "musicbrainz"
    };
    let url = format!(
        "https://musicbrainz.org/ws/2/artist/{}?inc=artist-rels&fmt=json",
        mbid
    );
    let body = get_cached(
        &url,
        &cache_file,
        cache_dir,
        local_only,
        refresh,
        "artist-relations",
    )?;
    let v: serde_json::Value = serde_json::from_str(&body)?;
    let name = v["name"].as_str().unwrap_or_default();
    let mut members = Vec::new();
    let mut member_of = Vec::new();
    if let Some(rels) = v["relations"].as_array() {
        for rel in rels {
            let rel_type = rel["type"].as_str().unwrap_or_default();
            if !rel_type.eq_ignore_ascii_case("member of band") {
                continue;
            }
            let other = rel["artist"]["name"].as_str().unwrap_or_default();
            let other_id = rel["artist"]["id"].as_str().unwrap_or_default();
            let ended = rel["ended"].as_bool().unwrap_or(false);
            let begin = rel["begin"].as_str();
            let end = rel["end"].as_str();
            let direction = rel["direction"].as_str().unwrap_or_default();
            let attrs = rel["attributes"].as_array().cloned().unwrap_or_default();
            let item = serde_json::json!({
                "name": other,
                "mbid": other_id,
                "ended": ended,
                "begin": begin,
                "end": end,
                "direction": direction,
                "attributes": attrs
            });
            // MusicBrainz: on a group artist, member-of-band relations point to members (backward).
            // on a person artist, relation points to group (forward).
            if direction == "backward" {
                members.push(item);
            } else {
                member_of.push(item);
            }
        }
    }
    Ok(serde_json::json!({
        "artist": name,
        "mbid": mbid,
        "members": members,
        "member_of": member_of,
        "source": "musicbrainz",
        "source_mode": source_mode,
        "cache_file": cache_file.to_string_lossy()
    }))
}

fn get_cached(
    url: &str,
    cache_file: &PathBuf,
    cache_dir: &PathBuf,
    local_only: bool,
    refresh: bool,
    label: &str,
) -> anyhow::Result<String> {
    if !refresh && cache_file.is_file() {
        eprintln!(
            "musicbrainz {label}: using local cache {}",
            cache_file.display()
        );
        return Ok(fs::read_to_string(cache_file)?);
    }
    if local_only {
        anyhow::bail!(
            "local-only: no cached MusicBrainz data for {label} ({})",
            cache_file.display()
        );
    }
    let body = get_with_cooldown(url, cache_dir)?;
    let tmp = cache_file.with_extension("tmp");
    fs::write(&tmp, &body)?;
    let _ = fs::rename(&tmp, cache_file).or_else(|_| {
        fs::write(cache_file, &body)?;
        fs::remove_file(&tmp)
    });
    Ok(body)
}

fn get_with_cooldown(url: &str, cache_dir: &PathBuf) -> anyhow::Result<String> {
    let state_file = cache_dir.join("rate-limit.json");
    let mut attempt = 0;
    loop {
        attempt += 1;
        enforce_cooldown(&state_file)?;
        let (status, body) = curl_get(url)?;
        write_last_request(&state_file, status)?;
        if status == 200 {
            return Ok(body);
        }
        if status == 503 || status == 429 {
            let backoff = Duration::from_secs((2u64.pow(attempt.min(5))).min(60));
            write_cooldown_until(&state_file, backoff)?;
            if attempt >= 5 {
                anyhow::bail!("MusicBrainz busy (HTTP {status}) after {attempt} attempts");
            }
            eprintln!(
                "musicbrainz HTTP {status}; backing off {}s",
                backoff.as_secs()
            );
            thread::sleep(backoff);
            continue;
        }
        anyhow::bail!(
            "MusicBrainz request failed: HTTP {status}: {}",
            body.chars().take(200).collect::<String>()
        );
    }
}

fn enforce_cooldown(state_file: &PathBuf) -> anyhow::Result<()> {
    // Global minimum interval: 1.2s between requests (MusicBrainz asks for <= 1 req/sec).
    let min_interval = Duration::from_millis(1200);
    let now = now_secs();
    if let Ok(text) = fs::read_to_string(state_file) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            let last = v["last_request_unix"].as_u64().unwrap_or(0);
            let cooldown_until = v["cooldown_until_unix"].as_u64().unwrap_or(0);
            let wait_until = last
                .saturating_add(min_interval.as_secs())
                .max(cooldown_until);
            if wait_until > now {
                let wait = Duration::from_secs((wait_until - now).min(120));
                eprintln!("musicbrainz cooldown: waiting {}s", wait.as_secs());
                thread::sleep(wait);
            }
        }
    }
    Ok(())
}

fn write_last_request(state_file: &PathBuf, status: u16) -> anyhow::Result<()> {
    let mut v = read_state(state_file);
    v["last_request_unix"] = serde_json::json!(now_secs());
    v["last_status"] = serde_json::json!(status);
    if status == 200 {
        v["cooldown_until_unix"] = serde_json::json!(0);
    }
    fs::write(state_file, serde_json::to_string_pretty(&v)?)?;
    Ok(())
}

fn write_cooldown_until(state_file: &PathBuf, backoff: Duration) -> anyhow::Result<()> {
    let mut v = read_state(state_file);
    v["cooldown_until_unix"] = serde_json::json!(now_secs() + backoff.as_secs());
    fs::write(state_file, serde_json::to_string_pretty(&v)?)?;
    Ok(())
}

fn read_state(state_file: &PathBuf) -> serde_json::Value {
    fs::read_to_string(state_file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn curl_get(url: &str) -> anyhow::Result<(u16, String)> {
    let agent = format!(
        "Eternal/{} ( https://github.com/LeakTechnologies/Eternal-Music )",
        env!("CARGO_PKG_VERSION")
    );
    let out = Command::new("curl.exe")
        .args([
            "-s",
            "-L",
            "-H",
            &format!("User-Agent: {agent}"),
            "-H",
            "Accept: application/json",
            "-w",
            "\n__HTTP_STATUS__:%{http_code}",
            url,
        ])
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if let Some((body, status)) = text.rsplit_once("\n__HTTP_STATUS__:") {
        let code = status.trim().parse::<u16>().unwrap_or(0);
        Ok((code, body.to_string()))
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        anyhow::bail!("curl failed: {err}")
    }
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn urlencoding(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
