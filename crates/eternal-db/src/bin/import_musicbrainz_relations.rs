use std::env;
use std::fs;
use std::path::PathBuf;

use eternal_db::StorePaths;

fn main() -> anyhow::Result<()> {
    let mut args = env::args().skip(1);
    let mut json_path: Option<PathBuf> = None;
    let mut artist: Option<String> = None;
    let mut mbid: Option<String> = None;
    let mut cache_dir = default_cache_dir();
    let mut root = default_root();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--json" => json_path = args.next().map(PathBuf::from),
            "--artist" => artist = args.next(),
            "--mbid" => mbid = args.next(),
            "--cache-dir" => cache_dir = PathBuf::from(args.next().unwrap_or_default()),
            "--root" => root = PathBuf::from(args.next().unwrap_or_default()),
            "--help" | "-h" => {
                eprintln!("Usage: import_musicbrainz_relations (--json FILE | --artist NAME | --mbid MBID) [--cache-dir DIR] [--root ETERNAL_DATA_ROOT]");
                return Ok(());
            }
            _ => {}
        }
    }

    let json_file = if let Some(p) = json_path {
        p
    } else if let Some(mbid) = mbid.as_deref() {
        cache_dir.join(format!("artist-rels-{}.json", sanitize(mbid)))
    } else if let Some(name) = artist.as_deref() {
        // Resolve name via cached search first; no network.
        let search = cache_dir.join(format!("search-artist-{}.json", sanitize(name)));
        let search_text = fs::read_to_string(&search)
            .map_err(|_| anyhow::anyhow!("local-only: no cached search for artist '{}'; run musicbrainz_relations --artist ... first", name))?;
        let v: serde_json::Value = serde_json::from_str(&search_text)?;
        let id = v["artists"][0]["id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("cached search has no artist id for '{}'", name))?;
        cache_dir.join(format!("artist-rels-{}.json", sanitize(id)))
    } else {
        anyhow::bail!("provide --json, --artist, or --mbid");
    };

    let json_text = fs::read_to_string(&json_file)
        .map_err(|e| anyhow::anyhow!("reading {}: {e}", json_file.display()))?;
    let paths = StorePaths::under(&root);
    let stores = eternal_db::EternalStores::open(paths)?;
    let result = stores.import_musicbrainz_artist_relations(&json_text)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn default_cache_dir() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Eternal")
        .join("musicbrainz-cache")
}

fn default_root() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Eternal")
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
