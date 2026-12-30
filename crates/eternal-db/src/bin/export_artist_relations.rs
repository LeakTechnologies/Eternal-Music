use std::env;
use std::fs;
use std::path::PathBuf;

use eternal_db::StorePaths;

fn main() -> anyhow::Result<()> {
    let mut args = env::args().skip(1);
    let mut root = default_root();
    let mut out: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--root" => root = PathBuf::from(args.next().unwrap_or_default()),
            "--out" => out = args.next().map(PathBuf::from),
            "--help" | "-h" => {
                eprintln!("Usage: export_artist_relations [--root ETERNAL_DATA_ROOT] [--out FILE]");
                return Ok(());
            }
            _ => {}
        }
    }
    let stores = eternal_db::EternalStores::open(StorePaths::under(&root))?;
    let relations = stores.list_all_artist_relations()?;
    let value = serde_json::json!({
        "status": "ok",
        "generated_at": now_string(),
        "relations": relations,
    });
    let text = serde_json::to_string_pretty(&value)?;
    if let Some(out) = out {
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&out, &text)?;
        eprintln!("wrote {}", out.display());
    } else {
        println!("{text}");
    }
    Ok(())
}

fn default_root() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Eternal")
}

fn now_string() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| format!("{}.{}Z", d.as_secs(), d.subsec_nanos()))
        .unwrap_or_else(|_| "0.0Z".to_owned())
}
