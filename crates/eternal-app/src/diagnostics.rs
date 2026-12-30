//! Diagnostics: one log, and one way to drive an action without a pointer.
//!
//! Two problems keep costing time in the lab. The first is that a GUI process
//! started by double-clicking its executable has no console, so anything written
//! to stderr is invisible; the second is that synthetic pointer input does not
//! reach this application's client area, so a chain that starts with a click
//! cannot be exercised at all. This module answers both: a rotating log file for
//! the first, and a list of actions to perform at startup for the second.
//!
//! Both are for diagnosis. The log is written in release builds too, because a
//! report from the operator's machine is exactly when it is needed; the startup
//! actions are debug-only, because a release build should not accept commands
//! from its environment.

use std::path::{Path, PathBuf};

/// How large the log may grow before it is rolled over once.
pub const LOG_LIMIT_BYTES: u64 = 256 * 1024;

/// One thing to do at startup, named in `ETERNAL_DEBUG_ACTIONS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Open the preferences dialog.
    OpenPreferences,
    /// Invoke the header click for a table column, as a click on it would.
    ClickHeader(i32),
    /// Open the header action sheet for a table column, which the synthetic
    /// pointer cannot reach through the table's shared touch area.
    HeaderContextPreview(i32),
    /// Start playback of the row at this index.
    PlayRow(i32),
    /// Select the row at this index and open its Get Info window.
    OpenGetInfo(i32),
    /// Select the row at this index and open the delete confirmation, without
    /// consulting a remembered choice. The dialog is what is being looked at.
    OpenDelete(i32),
    /// Open the Import / Convert panel on the file page (`false`) or the CD
    /// page (`true`), as File > Convert Audio Files or Import Audio CD does.
    OpenConversion(bool),
    /// Press the panel's start button, as a click would.
    StartConversion,
    /// Put one path into the conversion queue, as the picker or a drop would.
    QueueFile(String),
    /// Open the enlarged cover, once something is playing.
    ExpandArtwork,
    /// Run the catalogue lookup for missing metadata and artwork.
    GetMissingMetadata,
    /// Choose a Get Info tab: 0 Summary, 1 Info, 6 Artwork.
    InfoTab(i32),
    /// Show the source-list tooltip, which cannot be reached without a pointer.
    TooltipPreview,
    /// Open one of the menu bar's menus by index, as Alt and a letter does.
    OpenMenu(i32),
    /// Select a row and open the convert panel with it queued, as File >
    /// Convert Audio Files does when a song is highlighted.
    ConvertRow(i32),
    /// Open the song context menu at a fixed place, which a pointer cannot do here.
    ContextPreview(i32),
    /// Choose an entry from the open context menu, by id.
    ChooseContextEntry(String),
    /// Open the cover menu, which a pointer cannot reach here.
    CoverContextPreview,
    /// Remove the row at this index from the library only, as Edit > Remove
    /// from Library does. Debug builds only, like every action here.
    RemoveFromLibrary(i32),
    /// Add these paths as File > Add File to Library does, so an archive can be
    /// imported without a file dialog. Separated by `;`.
    AddPaths(Vec<PathBuf>),
    /// Add the paths listed one per line in this file. A path may contain a
    /// comma, which the comma-separated action syntax cannot carry safely.
    AddPathsFile(PathBuf),
    /// Open the CD page and its track menu at this row, which a pointer cannot
    /// reach here.
    DiscContext(i32),
    /// Invoke the Audio CD header click for a column, as a clock on it would.
    DiscHeader(i32),
}

/// Read the startup actions from a value of `ETERNAL_DEBUG_ACTIONS`.
///
/// The syntax is a comma-separated list: `open-preferences`, `click-header:2`,
/// `play-row:0`. An unknown or malformed entry is skipped rather than aborting
/// the list, so one typo does not silently disable the rest.
pub fn parse_actions(text: &str) -> Vec<Action> {
    let mut actions = Vec::new();
    for part in text.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if part == "open-preferences" {
            actions.push(Action::OpenPreferences);
        } else if let Some(value) = part.strip_prefix("click-header:") {
            if let Ok(column) = value.trim().parse::<i32>() {
                actions.push(Action::ClickHeader(column));
            }
        } else if let Some(value) = part.strip_prefix("header-context:") {
            if let Ok(column) = value.trim().parse::<i32>() {
                actions.push(Action::HeaderContextPreview(column));
            }
        } else if let Some(value) = part.strip_prefix("play-row:") {
            if let Ok(row) = value.trim().parse::<i32>() {
                actions.push(Action::PlayRow(row));
            }
        } else if let Some(value) = part.strip_prefix("open-get-info:") {
            if let Ok(row) = value.trim().parse::<i32>() {
                actions.push(Action::OpenGetInfo(row));
            }
        } else if let Some(value) = part.strip_prefix("open-delete:") {
            if let Ok(row) = value.trim().parse::<i32>() {
                actions.push(Action::OpenDelete(row));
            }
        } else if part == "open-convert" {
            actions.push(Action::OpenConversion(false));
        } else if part == "open-import-cd" {
            actions.push(Action::OpenConversion(true));
        } else if part == "start-import" {
            actions.push(Action::StartConversion);
        } else if let Some(value) = part.strip_prefix("add-to-queue:") {
            actions.push(Action::QueueFile(value.trim().to_owned()));
        } else if part == "expand-artwork" {
            actions.push(Action::ExpandArtwork);
        } else if part == "get-artwork" {
            actions.push(Action::GetMissingMetadata);
        } else if let Some(value) = part.strip_prefix("open-menu:") {
            if let Ok(index) = value.trim().parse::<i32>() {
                actions.push(Action::OpenMenu(index));
            }
        } else if part == "cover-context" {
            actions.push(Action::CoverContextPreview);
        } else if let Some(value) = part.strip_prefix("context-action:") {
            actions.push(Action::ChooseContextEntry(value.trim().to_owned()));
        } else if let Some(value) = part.strip_prefix("context-row:") {
            if let Ok(row) = value.trim().parse::<i32>() {
                actions.push(Action::ContextPreview(row));
            }
        } else if let Some(value) = part.strip_prefix("convert-row:") {
            if let Ok(row) = value.trim().parse::<i32>() {
                actions.push(Action::ConvertRow(row));
            }
        } else if part == "tooltip-preview" {
            actions.push(Action::TooltipPreview);
        } else if let Some(value) = part.strip_prefix("info-tab:") {
            if let Ok(tab) = value.trim().parse::<i32>() {
                actions.push(Action::InfoTab(tab));
            }
        } else if let Some(value) = part.strip_prefix("delete-from-library:") {
            if let Ok(row) = value.trim().parse::<i32>() {
                actions.push(Action::RemoveFromLibrary(row));
            }
        } else if let Some(value) = part.strip_prefix("disc-header:") {
            if let Ok(column) = value.trim().parse::<i32>() {
                actions.push(Action::DiscHeader(column));
            }
        } else if let Some(value) = part.strip_prefix("disc-context:") {
            if let Ok(row) = value.trim().parse::<i32>() {
                actions.push(Action::DiscContext(row));
            }
        } else if let Some(value) = part.strip_prefix("add-paths:") {
            // A Windows path cannot contain `;`, so it is a safe separator for
            // the one case that needs several paths at once.
            let paths: Vec<PathBuf> = value
                .split(';')
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .collect();
            if !paths.is_empty() {
                actions.push(Action::AddPaths(paths));
            }
        } else if let Some(value) = part.strip_prefix("add-paths-file:") {
            let file = value.trim();
            if !file.is_empty() {
                actions.push(Action::AddPathsFile(PathBuf::from(file)));
            }
        }
    }
    actions
}

/// The actions this launch asked for. Empty in a release build.
pub fn startup_actions() -> Vec<Action> {
    if !cfg!(debug_assertions) {
        return Vec::new();
    }
    match std::env::var("ETERNAL_DEBUG_ACTIONS") {
        Ok(text) => parse_actions(&text),
        Err(_) => Vec::new(),
    }
}

/// Append one line to the diagnostics log.
///
/// Written as `milliseconds category message`, so a phase can be attributed by
/// time and a category can be filtered without parsing prose.
pub fn log(category: &str, message: &str) {
    let Some(path) = log_path() else {
        return;
    };
    roll_over(&path);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{stamp} {category} {message}");
    }
}

/// Move the log aside once it passes the limit, keeping one previous file.
///
/// A log that grows without bound is a disk problem waiting for a long session;
/// one previous generation is enough to compare a bad run with the one before it.
fn roll_over(path: &Path) {
    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    if metadata.len() < LOG_LIMIT_BYTES {
        return;
    }
    let previous = path.with_extension("log.1");
    let _ = std::fs::remove_file(&previous);
    let _ = std::fs::rename(path, previous);
}

/// Where the log lives, beside the settings.
pub fn log_path() -> Option<PathBuf> {
    let root = crate::state::config_root()?;
    let directory = root.join("Eternal");
    std::fs::create_dir_all(&directory).ok()?;
    Some(directory.join("eternal.log"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_actions_parse_and_skip_nonsense() {
        assert_eq!(parse_actions(""), vec![]);
        assert_eq!(
            parse_actions("open-preferences, click-header:2 , header-context:5, play-row:0"),
            vec![
                Action::OpenPreferences,
                Action::ClickHeader(2),
                Action::HeaderContextPreview(5),
                Action::PlayRow(0)
            ]
        );
        // A malformed entry does not disable the ones around it.
        assert_eq!(
            parse_actions("click-header:oops,open-preferences"),
            vec![Action::OpenPreferences]
        );
        assert_eq!(parse_actions("unknown,click-header:"), vec![]);
    }

    #[test]
    fn a_log_over_the_limit_rolls_over_once() {
        let directory = std::env::temp_dir().join("eternal-diagnostics-test");
        std::fs::create_dir_all(&directory).expect("create");
        let path = directory.join("eternal.log");
        std::fs::write(&path, vec![b'x'; LOG_LIMIT_BYTES as usize + 1]).expect("write");
        let previous = path.with_extension("log.1");
        let _ = std::fs::remove_file(&previous);
        roll_over(&path);
        assert!(!path.exists(), "the full log is moved aside");
        assert!(previous.exists(), "and kept as the previous generation");
        let _ = std::fs::remove_file(&previous);
        let _ = std::fs::remove_dir(&directory);
    }

    #[test]
    fn a_small_log_is_left_alone() {
        let directory = std::env::temp_dir().join("eternal-diagnostics-test-small");
        std::fs::create_dir_all(&directory).expect("create");
        let path = directory.join("eternal.log");
        std::fs::write(&path, b"one line").expect("write");
        roll_over(&path);
        assert!(path.exists(), "a small log stays where it is");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&directory);
    }
}
