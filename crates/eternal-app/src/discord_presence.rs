//! Local Discord Rich Presence for the desktop player.
//!
//! This is not a bot and does not connect to the Discord gateway. It talks to
//! the Discord client already running on this PC through its local IPC pipe.
//! Track metadata stays local except for the fields explicitly published in
//! the presence card.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eternal_core::{PlayState, PlayerStatus};
use serde_json::{json, Value};

const CLIENT_ID: &str = "1575518731340349521";
const RECONNECT_INTERVAL: Duration = Duration::from_secs(15);

#[derive(PartialEq, Eq)]
struct Published {
    title: String,
    artist: String,
    album: String,
    state: PlayState,
    cover: Option<String>,
}

pub struct DiscordPresence {
    enabled: bool,
    client: Option<Ipc>,
    published: Option<Published>,
    last_connect_attempt: Option<Instant>,
    nonce: u64,
}

impl DiscordPresence {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            client: None,
            published: None,
            last_connect_attempt: None,
            nonce: 0,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        if enabled {
            self.published = None;
            self.last_connect_attempt = None;
        } else {
            self.clear();
            self.client = None;
        }
    }

    /// Publish the current player state. Repeated calls with the same track and
    /// transport state are ignored so the event loop does not spam Discord.
    pub fn update(&mut self, status: &PlayerStatus, cover_url: Option<&str>) {
        if !self.enabled {
            return;
        }
        if status.state == PlayState::Stopped || status.current_track.is_none() {
            self.clear_if_published();
            return;
        }
        let published = Published {
            title: status.title.clone(),
            artist: status.artist.clone(),
            album: status.album.clone(),
            state: status.state,
            cover: cover_url.map(str::to_owned),
        };
        if self.published.as_ref() == Some(&published) {
            return;
        }
        if self.client.is_none() && !self.try_connect() {
            return;
        }
        let activity = self.activity(status, cover_url);
        if self.send_activity(Some(activity)).is_ok() {
            crate::diagnostics::log(
                "discord",
                &format!("presence updated: {} - {}", status.artist, status.title),
            );
            self.published = Some(published);
        } else {
            self.client = None;
        }
    }

    fn activity(&self, status: &PlayerStatus, cover_url: Option<&str>) -> Value {
        let paused = status.state == PlayState::Paused;
        let state_text = if paused {
            format!("Paused \u{2014} {}", status.artist)
        } else {
            status.artist.clone()
        };
        let mut assets = json!({
            "large_text": truncate(&status.album, 128),
        });
        if let Some(url) = cover_url.filter(|url| url.starts_with("https://")) {
            assets["large_image"] = Value::String(url.to_owned());
        }
        let mut activity = json!({
            "type": 2,
            "details": truncate(&status.title, 128),
            "state": truncate(&state_text, 128),
            "assets": assets,
        });
        if let Some(duration) = status.duration_seconds.filter(|value| *value > 0.0) {
            if !paused {
                let position = status.position_seconds.clamp(0.0, duration);
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_millis() as u64)
                    .unwrap_or(0);
                let start = now.saturating_sub((position * 1000.0) as u64);
                let end = start.saturating_add((duration * 1000.0) as u64);
                activity["timestamps"] = json!({ "start": start, "end": end });
            }
        }
        activity
    }

    fn clear_if_published(&mut self) {
        if self.published.take().is_some() {
            self.clear();
        }
    }

    pub fn clear(&mut self) {
        self.published = None;
        if self.client.is_some() {
            let _ = self.send_activity(None);
        }
    }

    fn try_connect(&mut self) -> bool {
        let now = Instant::now();
        if self
            .last_connect_attempt
            .is_some_and(|last| now.duration_since(last) < RECONNECT_INTERVAL)
        {
            return false;
        }
        self.last_connect_attempt = Some(now);
        match Ipc::connect() {
            Ok(mut client) => {
                if client.handshake(CLIENT_ID).is_ok() {
                    crate::diagnostics::log("discord", "connected to local Discord IPC");
                    self.client = Some(client);
                    true
                } else {
                    false
                }
            }
            Err(_) => false,
        }
    }

    fn send_activity(&mut self, activity: Option<Value>) -> std::io::Result<()> {
        let Some(client) = self.client.as_mut() else {
            return Ok(());
        };
        self.nonce = self.nonce.wrapping_add(1);
        let payload = json!({
            "cmd": "SET_ACTIVITY",
            "args": {
                "pid": std::process::id(),
                "activity": activity,
            },
            "nonce": format!("{}-{}", std::process::id(), self.nonce),
        });
        client.send(1, &payload)
    }
}

impl Drop for DiscordPresence {
    fn drop(&mut self) {
        self.clear();
    }
}

struct Ipc {
    file: File,
}

impl Ipc {
    fn connect() -> std::io::Result<Self> {
        for index in 0..10 {
            let path = PathBuf::from(format!(r"\\.\pipe\discord-ipc-{index}"));
            if let Ok(file) = OpenOptions::new().read(true).write(true).open(path) {
                return Ok(Self { file });
            }
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Discord IPC pipe is not available",
        ))
    }

    fn handshake(&mut self, client_id: &str) -> std::io::Result<()> {
        self.send(0, &json!({ "v": 1, "client_id": client_id }))
    }

    fn send(&mut self, opcode: u32, value: &Value) -> std::io::Result<()> {
        let body = serde_json::to_vec(value)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        self.file.write_all(&opcode.to_le_bytes())?;
        self.file.write_all(&(body.len() as u32).to_le_bytes())?;
        self.file.write_all(&body)?;
        self.file.flush()
    }
}

fn truncate(value: &str, limit: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= limit {
        return trimmed.to_owned();
    }
    trimmed
        .chars()
        .take(limit.saturating_sub(1))
        .collect::<String>()
        + "\u{2026}"
}
