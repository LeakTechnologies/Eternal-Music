//! Public cover lookup for the Discord presence card.
//!
//! Discord's Rich Presence image fields accept a public HTTPS image but not a
//! local file or an authenticated Eternal route. The desktop therefore asks the
//! public store for a strict artist-and-album match and hands Discord the
//! store's direct image address. The lookup is asynchronous, cached for the
//! session and only performs network work while Discord presence is enabled.

use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::{self, Receiver, Sender},
};

use crate::enrich;

type AlbumKey = (String, String);

pub struct CoverResolver {
    sender: Sender<(AlbumKey, Option<String>)>,
    receiver: Receiver<(AlbumKey, Option<String>)>,
    cache: HashMap<AlbumKey, Option<String>>,
    pending: HashSet<AlbumKey>,
}

impl CoverResolver {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            sender,
            receiver,
            cache: HashMap::new(),
            pending: HashSet::new(),
        }
    }

    /// Return a cached public cover, or start one lookup for this album.
    ///
    /// A miss is remembered for the session so a track change does not keep
    /// asking the store for the same album. At most two lookups are in flight;
    /// rapid track changes must not build an unbounded queue.
    pub fn cover_for(&mut self, artist: &str, album: &str) -> Option<String> {
        let key = album_key(artist, album)?;
        if let Some(cached) = self.cache.get(&key) {
            return cached.clone();
        }
        if self.pending.len() < 2 && self.pending.insert(key.clone()) {
            let sender = self.sender.clone();
            let artist = artist.trim().to_owned();
            let album = album.trim().to_owned();
            std::thread::spawn(move || {
                let cover = enrich::public_cover_url(&artist, &album).ok().flatten();
                crate::diagnostics::log(
                    "discord",
                    &format!(
                        "public cover for {artist} - {album}: {}",
                        if cover.is_some() { "found" } else { "none" }
                    ),
                );
                let _ = sender.send((key, cover));
            });
        }
        None
    }

    /// Drain finished lookups. The caller sends the next presence update; the
    /// cover is part of that update's deduplication key.
    pub fn poll(&mut self) {
        while let Ok((key, cover)) = self.receiver.try_recv() {
            self.pending.remove(&key);
            self.cache.insert(key, cover);
        }
    }
}

fn album_key(artist: &str, album: &str) -> Option<AlbumKey> {
    let artist = artist.trim().to_lowercase();
    let album = album.trim().to_lowercase();
    if artist.is_empty() || album.is_empty() {
        return None;
    }
    Some((album, artist))
}

#[cfg(test)]
mod tests {
    use super::album_key;

    #[test]
    fn album_keys_are_trimmed_and_case_insensitive() {
        assert_eq!(
            album_key(" AESPA ", " Lemonade "),
            Some(("lemonade".into(), "aespa".into()))
        );
        assert_eq!(album_key("", "Lemonade"), None);
        assert_eq!(album_key("aespa", ""), None);
    }
}
