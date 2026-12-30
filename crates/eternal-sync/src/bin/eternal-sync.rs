//! Development host for the Eternal Android client.
//!
//! Serves one folder so a phone can pair, browse and stream without the desktop
//! UI or a firewall rule. Pair it with `adb reverse` for the USB path:
//!
//!   eternal-sync --folder android\test-library --bind 127.0.0.1 --port 47831
//!   adb reverse tcp:47831 tcp:47831
//!
//! The phone then uses http://127.0.0.1:47831 (loopback only). For LAN testing,
//! bind 0.0.0.0 (or the LAN address) and allow the private-network firewall
//! prompt; reachable routes are served over HTTPS with the host certificate.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eternal_sync::{
    default_config_dir, local_ipv4, RatingEvent, RatingWriter, SyncLibrary, SyncServer,
};

/// Development-only rating persistence. The real desktop host applies ratings
/// to the library on its UI thread; this keeps the dev host honest across
/// restarts without mutating the iTunes XML out from under the desktop app.
struct FileRatingStore {
    path: PathBuf,
    values: Mutex<HashMap<String, u8>>,
}

impl FileRatingStore {
    fn load(path: PathBuf) -> Self {
        let values = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<HashMap<String, u8>>(&bytes).ok())
            .unwrap_or_default();
        Self {
            path,
            values: Mutex::new(values),
        }
    }

    fn apply(&self, library: &mut SyncLibrary) {
        let values = self.values.lock().unwrap();
        for (track_id, rating) in values.iter() {
            library.set_rating(track_id, Some(*rating));
        }
    }

    fn save_locked(&self, values: &HashMap<String, u8>) {
        let Ok(bytes) = serde_json::to_vec_pretty(values) else {
            return;
        };
        let temporary = self.path.with_extension("json.tmp");
        if std::fs::write(&temporary, bytes).is_ok() {
            let _ = std::fs::rename(temporary, &self.path);
        }
    }
}

impl RatingWriter for FileRatingStore {
    fn set_rating(&self, event: RatingEvent) {
        let mut values = self.values.lock().unwrap();
        match event.rating {
            Some(rating) => {
                values.insert(event.catalog_id, rating);
            }
            None => {
                values.remove(&event.catalog_id);
            }
        }
        self.save_locked(&values);
    }
}

fn main() -> anyhow::Result<()> {
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut itunes_library: Option<PathBuf> = None;
    let mut credit_overrides: Option<PathBuf> = None;
    let mut ratings: Option<PathBuf> = None;
    let mut bind = "127.0.0.1".to_owned();
    let mut port = 47831u16;
    let mut code: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--folder" => {
                if let Some(path) = args.next() {
                    folders.push(PathBuf::from(path));
                }
            }
            "--itunes-library" => {
                if let Some(path) = args.next() {
                    itunes_library = Some(PathBuf::from(path));
                }
            }
            "--credit-overrides" => {
                if let Some(path) = args.next() {
                    credit_overrides = Some(PathBuf::from(path));
                }
            }
            "--ratings" => {
                if let Some(path) = args.next() {
                    ratings = Some(PathBuf::from(path));
                }
            }
            "--bind" => {
                if let Some(value) = args.next() {
                    bind = value;
                }
            }
            "--port" => {
                if let Some(value) = args.next() {
                    port = value.parse()?;
                }
            }
            "--code" => {
                code = args.next();
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => anyhow::bail!("unknown argument {other}"),
        }
    }
    if folders.is_empty() && itunes_library.is_none() {
        print_usage();
        anyhow::bail!("--folder or --itunes-library is required");
    }
    let (mut library, source) = if let Some(path) = itunes_library {
        let imported = eternal_core::import_itunes_xml(&path)?;
        (
            SyncLibrary::from_library(&imported, "iTunes"),
            path.display().to_string(),
        )
    } else {
        (
            SyncLibrary::from_folders(&folders)?,
            folders
                .iter()
                .map(|folder| folder.display().to_string())
                .collect::<Vec<_>>()
                .join(", "),
        )
    };
    let overrides_path = credit_overrides
        .or_else(|| default_config_dir().map(|directory| directory.join("artist-credits.json")));
    if let Some(path) = overrides_path {
        let overrides = eternal_sync::load_artist_credit_overrides(&path);
        if !overrides.is_empty() {
            library.apply_artist_credit_overrides(&overrides);
            println!("Credit overrides: {} entries", overrides.len());
        }
    }
    let count = library.track_count();
    let rating_path = ratings
        .or_else(|| default_config_dir().map(|directory| directory.join("sync-ratings.json")));
    let rating_store = rating_path.map(|path| Arc::new(FileRatingStore::load(path)));
    if let Some(store) = &rating_store {
        let rated = store.values.lock().unwrap().len();
        store.apply(&mut library);
        if rated > 0 {
            println!("Ratings: {rated} stored");
        }
    }
    let server = SyncServer::start(&bind, port, library, code)?;
    if let Some(store) = rating_store {
        server.set_rating_writer(store);
    }
    let address = server.address();
    println!("Eternal sync {}", env!("CARGO_PKG_VERSION"));
    println!("Library: {source} ({count} track(s))");
    println!("Bind: {bind}:{}", address.port());
    if bind == "127.0.0.1" {
        println!(
            "USB: adb reverse tcp:{} tcp:{}",
            address.port(),
            address.port()
        );
        println!("Phone address: http://127.0.0.1:{}", address.port());
    } else {
        let host = local_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "<this-pc>".to_owned());
        println!("LAN address: https://{host}:{}", address.port());
        if let Some(fingerprint) = server.tls_fingerprint() {
            println!("Certificate SHA-256: {fingerprint}");
        }
    }
    println!("Pairing code: {}", server.pairing_code());
    println!("Paired devices persist; the pairing code is new each run. Ctrl+C stops the host.");
    server.wait();
    Ok(())
}

fn print_usage() {
    println!(
        "eternal-sync --folder PATH [--folder PATH ...] | --itunes-library PATH [--bind ADDR] [--port PORT] [--code CODE]\n\
         \n\
         --folder           audio folder to serve; repeat to merge roots\n\
         --itunes-library   iTunes Music Library.xml to serve exactly\n\
         --credit-overrides artist-credits.json to apply (default: Eternal config)\n\
         --ratings          rating store path (default: Eternal config)\n\
         --bind             address to bind; default 127.0.0.1 for adb reverse, 0.0.0.0 for LAN\n\
         --port             port; default 47831; 0 picks a free port\n\
         --code             fixed six-digit pairing code (testing only)"
    );
}
