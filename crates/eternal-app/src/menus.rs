//! The menu bar's contents.
//!
//! The original lays out seven menus — File, Edit, View, Controls, Store,
//! Advanced, Help — and reaches its preferences through Edit > Preferences.
//! The entries whose features do not exist yet are listed but greyed out, so
//! the shape of the original can be seen before the features behind it are
//! written. The Settings menu is the application's own and holds the
//! preferences that do work.

use crate::theme;
use crate::ui::MenuEntry;
use slint::SharedString;

/// One entry in a menu.
pub struct Entry {
    title: &'static str,
    /// The identifier the application is told about when it is chosen.
    id: &'static str,
    /// Whether the feature behind it exists yet.
    enabled: bool,
    /// Whether it is a separator rather than a choice.
    separator: bool,
    /// The entries of a sub-menu, if it has one.
    submenu: Option<&'static [Entry]>,
}

const SEPARATOR: Entry = Entry {
    title: "",
    id: "",
    enabled: false,
    separator: true,
    submenu: None,
};

const fn item(title: &'static str, id: &'static str) -> Entry {
    Entry {
        title,
        id,
        enabled: false,
        separator: false,
        submenu: None,
    }
}

const fn working(title: &'static str, id: &'static str) -> Entry {
    Entry {
        title,
        id,
        enabled: true,
        separator: false,
        submenu: None,
    }
}

const fn sub(title: &'static str, id: &'static str, entries: &'static [Entry]) -> Entry {
    Entry {
        title,
        id,
        enabled: true,
        separator: false,
        submenu: Some(entries),
    }
}

/// The menus, in the order the original puts them.
pub const MENUS: &[(&str, &[Entry])] = &[
    (
        "File",
        &[
            item("New Playlist", "new-playlist"),
            item("New Playlist from Selection", "new-playlist-selection"),
            working("New Smart Playlist…", "new-smart-playlist"),
            working("New Library…", "new-library"),
            SEPARATOR,
            // The original separates the two import paths: a file and a folder.
            // A file may be audio or an archive; a folder is walked for both.
            working("Add File to Library…", "add-file"),
            working("Import Library XML…", "import-library"),
            working("Convert Audio Files…", "convert-files"),
            working("Import Audio CD…", "import-cd"),
            working("Add Folder to Library…", "add-folder"),
            item("Import Playlist…", "import-playlist"),
            item("Export Playlist…", "export-playlist"),
            SEPARATOR,
            working("Get Info", "get-info"),
            item("Show in Windows Explorer", "show-in-explorer"),
        ],
    ),
    (
        "Edit",
        &[
            item("Undo", "undo"),
            item("Redo", "redo"),
            SEPARATOR,
            item("Cut", "cut"),
            working("Copy", "copy"),
            item("Paste", "paste"),
            SEPARATOR,
            working("Select All", "select-all"),
            SEPARATOR,
            // The two outcomes as explicit verbs. They name what they do, so
            // they are carried out as named and never intercepted by the
            // delete confirmation's remembered choice.
            working("Remove from Library", "remove-from-library"),
            working("Move to Recycle Bin", "move-to-recycle-bin"),
            SEPARATOR,
            // The original opens its preferences here.
            working("Preferences…", "preferences"),
        ],
    ),
    (
        "View",
        &[
            item("Show Sidebar", "show-sidebar"),
            working("Show Column Headers", "show-column-headers"),
            item("Show Status Bar", "show-status-bar"),
            SEPARATOR,
            working("Show Menu Bar", "menu-bar"),
            SEPARATOR,
            item("as Icons", "as-icons"),
            working("as List", "as-list"),
            working("as Cover Flow", "as-cover-flow"),
            sub(
                "Column Browser",
                "column-browser",
                &[
                    working("Show Column Browser", "show-column-browser"),
                    working("Hide Column Browser", "hide-column-browser"),
                    SEPARATOR,
                    working("Genres", "browser-genres"),
                    working("Artists", "browser-artists"),
                    working("Albums", "browser-albums"),
                    working("Composers", "browser-composers"),
                    working("Groupings", "browser-groupings"),
                    SEPARATOR,
                    working("Group Compilations", "browser-group-compilations"),
                    working("Use Album Artists", "browser-use-album-artists"),
                ],
            ),
            sub(
                "Columns",
                "columns",
                &[
                    working("Name", "column-2"),
                    working("Time", "column-3"),
                    working("Artist", "column-4"),
                    working("Album", "column-5"),
                    working("Genre", "column-6"),
                    working("Rating", "column-7"),
                    working("Plays", "column-8"),
                    working("Album Artist", "column-9"),
                    working("Composer", "column-10"),
                    working("Year", "column-11"),
                    working("Codec", "column-12"),
                    working("Format", "column-13"),
                    working("Bitrate", "column-14"),
                    working("Sample Rate", "column-15"),
                    working("Bit Depth", "column-16"),
                    working("Channels", "column-17"),
                    working("Size", "column-18"),
                    working("Date Added", "column-19"),
                    working("Date Modified", "column-20"),
                    working("Track #", "column-21"),
                    working("Disc #", "column-22"),
                    working("Grouping", "column-23"),
                    working("Comments", "column-24"),
                    working("Compilation", "column-25"),
                    working("Skip Count", "column-26"),
                    working("Last Skipped", "column-27"),
                    working("Last Played", "column-28"),
                    working("Album Rating", "column-29"),
                    working("Location", "column-30"),
                    SEPARATOR,
                    working("Show All Columns", "show-all-columns"),
                    working("Reset Column Layout", "reset-column-layout"),
                ],
            ),
        ],
    ),
    (
        "Controls",
        &[
            working("Shuffle", "shuffle"),
            working("Repeat", "repeat"),
            working("Continue with Mix", "mix-continue"),
            SEPARATOR,
            // The reference calls this AirPlay because that was the only
            // protocol it shipped. Eternal's output routing is platform-neutral:
            // Casting, the Eternal TV app and network speakers.
            // The entry stays disabled until that work exists.
            item("Casting", "casting"),
        ],
    ),
    (
        "Store",
        &[
            item("Home", "store-home"),
            item("Back", "store-back"),
            item("Forward", "store-forward"),
            SEPARATOR,
            item("Sign In", "store-sign-in"),
        ],
    ),
    (
        "Advanced",
        &[
            working("Get Missing Artwork and Metadata", "get-artwork"),
            SEPARATOR,
            item("Open Stream…", "open-stream"),
            SEPARATOR,
            item("File Sharing", "file-sharing"),
            SEPARATOR,
            item("Report a Bug", "report-a-bug"),
            item("Get Eternal Support", "support"),
        ],
    ),
    (
        "Help",
        &[
            item("Eternal Help", "help"),
            item("Keyboard Shortcuts", "shortcuts"),
            SEPARATOR,
            item("Check for Software Updates…", "updates"),
            SEPARATOR,
            working("About Eternal", "about"),
        ],
    ),
    (
        "Settings",
        &[
            working("Show Menu Bar", "menu-bar"),
            SEPARATOR,
            sub("Appearance", "theme", &[]),
            sub(
                "Accent Colour",
                "accent",
                &[
                    working("Theme Accent", "accent-itunes"),
                    working("System Accent", "accent-system"),
                ],
            ),
            sub(
                "Interface Font",
                "font",
                &[
                    working("Roboto", "font-roboto"),
                    working("Instrument Sans", "font-instrument-sans"),
                    working("Plus Jakarta Sans", "font-plus-jakarta-sans"),
                    working("Manrope", "font-manrope"),
                    working("Creato Display", "font-creto"),
                    working("Poppins", "font-poppins"),
                    working("IBM Plex Sans", "font-ibm-plex-sans"),
                    working("Inter", "font-inter"),
                    working("Source Sans 3", "font-source-sans-3"),
                    working("IBM Plex Mono", "font-ibm-plex-mono"),
                    working("JetBrains Mono", "font-jetbrains-mono"),
                    working("Geist Mono", "font-geist-mono"),
                    working("IBM Plex Serif", "font-ibm-plex-serif"),
                    working("Segoe UI (original)", "font-segoe"),
                ],
            ),
        ],
    ),
];

/// The titles of the menus, in order.
pub fn titles() -> Vec<SharedString> {
    MENUS.iter().map(|(title, _)| (*title).into()).collect()
}

/// The entries of a menu, with the current choices ticked.
pub fn entries(
    index: usize,
    menu_bar: bool,
    accent: &str,
    font: &str,
    theme: &str,
) -> Vec<MenuEntry> {
    let Some((_, entries)) = MENUS.get(index) else {
        return Vec::new();
    };
    entries
        .iter()
        .map(|entry| to_entry(entry, menu_bar, accent, font, theme))
        .collect()
}

/// The entries of a sub-menu, with the current choice ticked.
pub fn sub_entries(
    id: &str,
    menu_bar: bool,
    accent: &str,
    font: &str,
    theme_id: &str,
) -> Vec<MenuEntry> {
    if id == "theme" {
        return theme::catalog()
            .iter()
            .map(|candidate| MenuEntry {
                title: candidate.label.clone().into(),
                id: format!("theme-{}", candidate.id).into(),
                enabled: true,
                checked: candidate.id == theme_id,
                separator: false,
                submenu: false,
            })
            .collect();
    }
    for (_, entries) in MENUS {
        for entry in entries.iter() {
            if entry.id != id {
                continue;
            }
            if let Some(sub) = entry.submenu {
                return sub
                    .iter()
                    .map(|e| to_entry(e, menu_bar, accent, font, theme_id))
                    .collect();
            }
        }
    }
    Vec::new()
}

fn to_entry(entry: &Entry, menu_bar: bool, accent: &str, font: &str, _theme: &str) -> MenuEntry {
    MenuEntry {
        title: entry.title.into(),
        id: entry.id.into(),
        enabled: entry.enabled,
        checked: match entry.id {
            "menu-bar" => menu_bar,
            "accent-itunes" => accent != "system",
            "accent-system" => accent == "system",
            "font-roboto" => font == "roboto",
            "font-instrument-sans" => font == "instrument-sans",
            "font-plus-jakarta-sans" => font == "plus-jakarta-sans",
            "font-manrope" => font == "manrope",
            "font-creto" => font == "creto",
            "font-poppins" => font == "poppins",
            "font-ibm-plex-sans" => font == "ibm-plex-sans",
            "font-inter" => font == "inter",
            "font-source-sans-3" => font == "source-sans-3",
            "font-ibm-plex-mono" => font == "ibm-plex-mono",
            "font-jetbrains-mono" => font == "jetbrains-mono",
            "font-geist-mono" => font == "geist-mono",
            "font-ibm-plex-serif" => font == "ibm-plex-serif",
            "font-segoe" => font == "segoe",
            _ => false,
        },
        separator: entry.separator,
        submenu: entry.submenu.is_some(),
    }
}

/// The menu a right click on a song offers.
///
/// Only entries that do something are listed. The reference's menu also carries
/// playlist commands; those remain absent until playlists can be edited here.
/// Play Next and Add to Queue are real queue insertions.
/// The menu a right click on an Audio CD track offers.
///
/// A CD track is not a library row: it has no file, no identity and no artwork
/// yet, so most song verbs do not apply to it. Playing reads the disc directly;
/// the rest is importing the disc and copying what the disc says about the
/// track.
pub fn disc_context_entries() -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    let mut push = |title: &str, id: &str, enabled: bool, separator: bool| {
        entries.push(MenuEntry {
            title: title.into(),
            id: id.into(),
            enabled,
            checked: false,
            separator,
            submenu: false,
        });
    };
    push("Play Track", "play", true, false);
    push("", "", false, true);
    push("Import CD\u{2026}", "import-disc", true, false);
    push("", "", false, true);
    push("Copy Track Details", "copy-disc-track", true, false);
    entries
}

/// The menu a right click on a CD in the Devices section offers.
///
/// The disc-row menu for a track assumes a track is selected. This menu is about
/// the device itself, so it can be reached before the CD page has been opened.
pub fn disc_source_context_entries() -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    let mut push = |title: &str, id: &str, enabled: bool, separator: bool| {
        entries.push(MenuEntry {
            title: title.into(),
            id: id.into(),
            enabled,
            checked: false,
            separator,
            submenu: false,
        });
    };
    push("Open CD", "open-disc", true, false);
    push("", "", false, true);
    push("Import CD\u{2026}", "import-disc", true, false);
    entries
}

/// The menu a right click on the library or a playlist in the sidebar offers.
/// It uses the same panel and grouping as every other context surface.
pub fn source_context_entries(name: &str, is_library: bool) -> Vec<MenuEntry> {
    let label = if name.trim().is_empty() {
        if is_library {
            "Library"
        } else {
            "Playlist"
        }
    } else {
        name.trim()
    };
    let mut entries: Vec<MenuEntry> = [
        (
            if is_library {
                "Play Library".to_owned()
            } else {
                format!("Play \u{201c}{label}\u{201d}")
            },
            "play-source",
        ),
        (
            if is_library {
                "Shuffle Library".to_owned()
            } else {
                format!("Shuffle \u{201c}{label}\u{201d}")
            },
            "shuffle-source",
        ),
        (
            if is_library {
                "Add Library to Queue".to_owned()
            } else {
                format!("Add \u{201c}{label}\u{201d} to Queue")
            },
            "queue-source",
        ),
    ]
    .into_iter()
    .map(|(title, id)| MenuEntry {
        title: title.into(),
        id: id.into(),
        enabled: true,
        checked: false,
        separator: false,
        submenu: false,
    })
    .collect();
    entries.push(MenuEntry {
        title: String::new().into(),
        id: String::new().into(),
        enabled: false,
        separator: true,
        ..Default::default()
    });
    if is_library {
        entries.push(MenuEntry {
            title: "New Playlist\u{2026}".into(),
            id: "new-playlist".into(),
            enabled: true,
            ..Default::default()
        });
    } else {
        entries.push(MenuEntry {
            title: "Rename Playlist\u{2026}".into(),
            id: "rename-playlist".into(),
            enabled: true,
            ..Default::default()
        });
        entries.push(MenuEntry {
            title: "Delete Playlist\u{2026}".into(),
            id: "delete-playlist".into(),
            enabled: true,
            ..Default::default()
        });
    }
    entries
}

pub fn album_context_entries(album_count: usize, song_count: usize) -> Vec<MenuEntry> {
    let mut entries: Vec<MenuEntry> = [
        ("Play Album", "play-album"),
        ("Shuffle Album", "shuffle-album"),
        ("Get Info", "album-get-info"),
        ("Identify Album\u{2026}", "identify-album"),
        ("Add to Playlist\u{2026}", "add-to-playlist"),
        ("Album Rating\u{2026}", "album-rating-menu"),
    ]
    .into_iter()
    .map(|(title, id)| MenuEntry {
        title: title.into(),
        id: id.into(),
        enabled: true,
        submenu: id == "add-to-playlist",
        ..Default::default()
    })
    .collect();
    if album_count > 0 {
        entries.push(MenuEntry {
            title: if album_count == 1 {
                "Remove Album\u{2026}".into()
            } else {
                format!("Remove {album_count} Albums\u{2026}").into()
            },
            id: "remove-selected-albums".into(),
            enabled: song_count > 0,
            separator: true,
            ..Default::default()
        });
    }
    entries
}

#[cfg(test)]
#[test]
fn album_context_exposes_only_album_actions() {
    let entries = album_context_entries(2, 12);
    assert!(entries.iter().all(|entry| entry.enabled));
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<Vec<_>>(),
        [
            "play-album",
            "shuffle-album",
            "album-get-info",
            "identify-album",
            "add-to-playlist",
            "album-rating-menu",
            "remove-selected-albums",
        ],
    );
    assert_eq!(
        entries.last().map(|entry| entry.title.as_str()),
        Some("Remove 2 Albums\u{2026}"),
    );
    assert!(entries
        .iter()
        .find(|entry| entry.id == "add-to-playlist")
        .is_some_and(|entry| entry.submenu));
}

pub fn group_context_entries(name: &str) -> Vec<MenuEntry> {
    let label = name.trim();
    let label = if label.is_empty() { "Selection" } else { label };
    [
        (format!("Play \u{201c}{label}\u{201d}"), "play-group"),
        (format!("Shuffle \u{201c}{label}\u{201d}"), "shuffle-group"),
        ("Add to Queue".to_owned(), "queue-group"),
        (String::new(), ""),
        ("Add to Playlist\u{2026}".to_owned(), "add-to-playlist"),
    ]
    .into_iter()
    .map(|(title, id)| MenuEntry {
        title: title.into(),
        enabled: !id.is_empty(),
        separator: id.is_empty(),
        submenu: id == "add-to-playlist",
        id: id.into(),
        ..Default::default()
    })
    .collect()
}

pub fn context_entries(name: &str, checked: bool, album: &str, artist: &str) -> Vec<MenuEntry> {
    let play = format!("Play \u{201c}{name}\u{201d}");
    let album = album.trim();
    let artist = artist.trim();
    let album_label = if album.is_empty() {
        "Album".to_string()
    } else {
        album.to_string()
    };
    let artist_label = if artist.is_empty() {
        "Artist".to_string()
    } else {
        artist.to_string()
    };
    let mut entries = Vec::new();
    let mut push = |title: String, id: &str, enabled: bool, separator: bool| {
        entries.push(MenuEntry {
            title: title.into(),
            id: id.into(),
            enabled,
            checked: false,
            separator,
            submenu: false,
        });
    };
    push(play, "play", true, false);
    push("Play Next".into(), "play-next", true, false);
    push("Add to Queue".into(), "add-to-queue", true, false);
    push(String::new(), "", false, true);
    push(format!("Play {album_label}"), "play-album", true, false);
    push(
        format!("Shuffle {album_label}"),
        "shuffle-album",
        true,
        false,
    );
    push(format!("Play {artist_label}"), "play-artist", true, false);
    push(
        format!("Shuffle {artist_label}"),
        "shuffle-artist",
        true,
        false,
    );
    push(String::new(), "", false, true);
    push("Get Info".into(), "get-info", true, false);
    push("Find Metadata\u{2026}".into(), "find-metadata", true, false);
    push("Rating…".into(), "rating-menu", true, false);
    push(
        "Album Rating\u{2026}".into(),
        "album-rating-menu",
        true,
        false,
    );
    push("Show in Windows Explorer".into(), "reveal", true, false);
    push(String::new(), "", false, true);
    // Not "Convert to FLAC": FLAC is the format Eternal rips and converts to
    // by default, but the panel offers the encoder, and naming one format here
    // would hide that the choice exists.
    push("Convert Song\u{2026}".into(), "convert", true, false);
    push("Get Album Artwork".into(), "artwork", true, false);
    push(String::new(), "", false, true);
    push("Copy Song Details".into(), "copy", true, false);
    push("Delete\u{2026}".into(), "delete", true, false);
    push(String::new(), "", false, true);
    push(
        if checked {
            "Untick Song".into()
        } else {
            "Tick Song".into()
        },
        "toggle-check",
        true,
        false,
    );
    drop(push);
    entries.insert(
        3,
        MenuEntry {
            title: "Add to Playlist\u{2026}".into(),
            id: "add-to-playlist".into(),
            enabled: true,
            checked: false,
            separator: false,
            submenu: true,
        },
    );
    entries
}

/// Rating picker uses explicit zero for no rating so XML clears an old value.
pub fn rating_entries(rating: Option<u8>) -> Vec<MenuEntry> {
    rating_entries_with_prefix("set-rating-", rating)
}

/// Album ratings use the same five-star scale and explicit zero for clearing.
pub fn album_rating_entries(rating: Option<u8>) -> Vec<MenuEntry> {
    rating_entries_with_prefix("set-album-rating-", rating)
}

fn rating_entries_with_prefix(prefix: &str, rating: Option<u8>) -> Vec<MenuEntry> {
    (0..=5)
        .map(|stars| MenuEntry {
            title: match stars {
                0 => "No Rating".to_owned(),
                1 => "1 star".to_owned(),
                _ => format!("{stars} stars"),
            }
            .into(),
            id: format!("{prefix}{stars}").into(),
            enabled: true,
            checked: rating.unwrap_or(0) == stars * 20,
            separator: false,
            submenu: false,
        })
        .collect()
}

#[cfg(test)]
mod appearance_tests {
    use super::*;

    #[test]
    fn appearance_submenu_checks_the_current_theme() {
        let settings = MENUS
            .iter()
            .position(|(title, _)| *title == "Settings")
            .expect("Settings menu");
        let entries = entries(settings, true, "itunes", "roboto", "eternal-dark");
        let appearance = entries
            .iter()
            .find(|entry| entry.id == "theme")
            .expect("Appearance entry");
        assert!(appearance.submenu);
        assert!(appearance.enabled);

        let sub = sub_entries("theme", true, "itunes", "roboto", "eternal-dark");
        assert_eq!(sub.len(), theme::catalog().len());
        assert!(sub.len() >= 60);
        assert_eq!(sub.iter().filter(|entry| entry.checked).count(), 1);
        assert!(
            sub.iter()
                .find(|entry| entry.id == "theme-eternal-dark")
                .expect("Eternal Dark entry")
                .checked
        );
        assert!(
            !sub.iter()
                .find(|entry| entry.id == "theme-millennium")
                .expect("Millennium entry")
                .checked
        );
    }

    #[test]
    fn font_submenu_lists_the_expanded_catalogue_and_checks_one_family() {
        let sub = sub_entries("font", true, "itunes", "manrope", "eternal-dark");
        assert_eq!(sub.len(), 14);
        let ids: Vec<&str> = sub.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(
            &ids[..5],
            [
                "font-roboto",
                "font-instrument-sans",
                "font-plus-jakarta-sans",
                "font-manrope",
                "font-creto",
            ]
        );
        assert!(ids.contains(&"font-ibm-plex-serif"));
        assert!(ids.contains(&"font-segoe"));
        assert_eq!(sub.iter().filter(|entry| entry.checked).count(), 1);
        assert!(
            sub.iter()
                .find(|entry| entry.id == "font-manrope")
                .expect("Manrope entry")
                .checked
        );
    }

    #[test]
    fn changing_the_theme_moves_the_tick() {
        let sub = sub_entries("theme", true, "itunes", "roboto", "millennium");
        assert!(
            sub.iter()
                .find(|entry| entry.id == "theme-millennium")
                .expect("Millennium entry")
                .checked
        );
        assert_eq!(sub.iter().filter(|entry| entry.checked).count(), 1);
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn group_context_offers_play_queue_and_playlist_actions() {
        let entries = group_context_entries("MEOVV");
        let ids: Vec<_> = entries.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "play-group",
                "shuffle-group",
                "queue-group",
                "",
                "add-to-playlist"
            ]
        );
        assert!(entries
            .iter()
            .find(|entry| entry.id == "add-to-playlist")
            .is_some_and(|entry| entry.submenu));
    }
}

#[cfg(test)]
mod queue_tests {
    use super::*;

    #[test]
    fn the_song_menu_offers_queue_insertion() {
        let entries = context_entries("Song", true, "", "");
        assert!(entries
            .iter()
            .any(|entry| entry.id == "play-next" && entry.enabled));
        assert!(entries
            .iter()
            .any(|entry| entry.id == "add-to-queue" && entry.enabled));
    }
}

#[cfg(test)]
mod source_tests {
    use super::*;

    #[test]
    fn playlist_source_offers_playback_and_queue_actions() {
        let entries = source_context_entries("DLB", false);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            [
                "play-source",
                "shuffle-source",
                "queue-source",
                "",
                "rename-playlist",
                "delete-playlist",
            ]
        );
        assert!(entries
            .iter()
            .filter(|entry| !entry.separator)
            .all(|entry| entry.enabled));
    }

    #[test]
    fn song_menu_puts_add_to_playlist_in_the_queue_group() {
        let entries = context_entries("Song", true, "", "");
        let ids: Vec<_> = entries.iter().map(|entry| entry.id.as_str()).collect();
        let queue = ids.iter().position(|id| *id == "add-to-queue").unwrap();
        let playlist = ids.iter().position(|id| *id == "add-to-playlist").unwrap();
        assert_eq!(playlist, queue + 1);
        assert!(entries[playlist].submenu);
    }
}

#[cfg(test)]
mod help_tests {
    use super::*;

    #[test]
    fn about_is_available_from_help() {
        let help = MENUS
            .iter()
            .position(|(title, _)| *title == "Help")
            .expect("Help menu");
        let help_entries = entries(help, true, "itunes", "roboto", "eternal-dark");
        assert!(help_entries
            .iter()
            .any(|entry| entry.id == "about" && entry.enabled));

        let advanced = MENUS
            .iter()
            .position(|(title, _)| *title == "Advanced")
            .expect("Advanced menu");
        let advanced_entries = entries(advanced, true, "itunes", "roboto", "eternal-dark");
        assert!(!advanced_entries.iter().any(|entry| entry.id == "about"));
    }
}

#[cfg(test)]
mod disc_source_tests {
    use super::*;

    #[test]
    fn a_cd_device_offers_open_and_import() {
        let entries = disc_source_context_entries();
        assert!(entries
            .iter()
            .any(|entry| entry.id == "open-disc" && entry.enabled));
        assert!(entries
            .iter()
            .any(|entry| entry.id == "import-disc" && entry.enabled));
    }
}

#[cfg(test)]
mod rating_tests {
    use super::*;
    #[test]
    fn picker_includes_clear_and_checks_only_the_current_rating() {
        let entries = rating_entries(Some(80));
        assert_eq!(entries.len(), 6);
        assert_eq!(entries[0].id, "set-rating-0");
        assert_eq!(entries.iter().filter(|entry| entry.checked).count(), 1);
        assert!(entries[4].checked);
        assert!(rating_entries(None)[0].checked);
        assert!(rating_entries(Some(0))[0].checked);
    }

    #[test]
    fn album_picker_has_its_own_ids_and_context_entry() {
        let entries = album_rating_entries(Some(60));
        assert_eq!(entries.len(), 6);
        assert_eq!(entries[0].id, "set-album-rating-0");
        assert!(entries[3].checked);
        assert!(context_entries("Song", true, "", "")
            .iter()
            .any(|entry| entry.id == "album-rating-menu"));
    }
}
