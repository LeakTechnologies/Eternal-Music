use std::env;

fn main() -> anyhow::Result<()> {
    let mut artist = String::new();
    let mut title = String::new();
    let mut album = String::new();
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--artist" => artist = args.next().unwrap_or_default(),
            "--title" => title = args.next().unwrap_or_default(),
            "--album" => album = args.next().unwrap_or_default(),
            "--help" | "-h" => {
                eprintln!("Usage: lookup_credits --artist NAME --title TITLE [--album ALBUM]");
                return Ok(());
            }
            _ => {}
        }
    }
    if artist.trim().is_empty() || title.trim().is_empty() {
        eprintln!("--artist and --title are required");
        std::process::exit(2);
    }
    let query = format!(
        "recording:\"{}\" AND artist:\"{}\"{}",
        title.replace('"', " "),
        artist.replace('"', " "),
        if album.trim().is_empty() {
            String::new()
        } else {
            format!(" AND release:\"{}\"", album.replace('"', " "))
        }
    );
    let path = format!(
        "/ws/2/recording/?query={}&fmt=json&limit=5&inc=artist-credits+releases",
        urlenc(&query)
    );
    let value = eternal_sync::musicbrainz_get(&path).map_err(|e| anyhow::anyhow!(e))?;
    let recs = value
        .get("recordings")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for rec in recs {
        let id = rec.get("id").and_then(|v| v.as_str()).unwrap_or_default();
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
        for item in ac {
            if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                let join = item
                    .get("joinphrase")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                display.push_str(name);
                display.push_str(join);
                credits.push(serde_json::json!({"name":name,"join_phrase":join,"mbid":item.get("artist").and_then(|a|a.get("id")).and_then(|v|v.as_str())}));
            } else if let Some(s) = item.as_str() {
                display.push_str(s);
            }
        }
        out.push(serde_json::json!({"mbid":id,"title":rtitle,"display_credit":display,"credits":credits}));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(
            &serde_json::json!({"status":"ok","query":query,"results":out})
        )?
    );
    Ok(())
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
