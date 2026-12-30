//! Remembering where we were between launches.
//!
//! The library XML file is the recorded canonical format
//! ([library-format-decision.md]). This module does *not* invent a second
//! library format: it remembers which library was opened and a little view
//! state, so a launch continues instead of asking for the same import again.
//!
//! Nothing here touches the user's library or music files. The state lives in a
//! per-user configuration directory and is written as a plist, matching the
//! project's existing serialization choice.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The thirty-one Songs-table widths in logical pixels: status, check, name,
/// time, artist, album, genre, rating, plays, album artist, composer, year,
/// codec, format, bitrate, sample rate, bit depth, channels, size, date added,
/// date modified, track/disc, grouping, comments, compilation, skip count,
/// last skipped, last played, album rating and location.
pub const DEFAULT_COLUMN_WIDTHS: [f32; 31] = [
    45.0, 28.0, 200.0, 59.0, 125.0, 125.0, 80.0, 79.0, 45.0, 150.0, 150.0, 50.0, 130.0, 70.0, 80.0,
    90.0, 70.0, 70.0, 80.0, 100.0, 100.0, 50.0, 50.0, 130.0, 180.0, 80.0, 70.0, 100.0, 100.0, 90.0,
    200.0,
];

/// The default visible set stays close to the reference table. Technical and
/// archival fields are available through the column menu rather than forced
/// into every window.
pub const DEFAULT_VISIBLE_COLUMNS: [i32; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

/// Every column in original order. "Show All Columns" uses this rather than
/// the default visible set.
pub const ALL_VISIBLE_COLUMNS: [i32; 31] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30,
];

/// Keep a visible-column set usable. The status and check columns are always
/// present at the front; at least one metadata column must remain. Metadata
/// order is preserved because it is the operator's column order.
pub fn normalize_visible_columns(columns: &[i32]) -> Option<Vec<i32>> {
    let mut visible: Vec<i32> = Vec::new();
    for column in columns.iter().copied() {
        if (2..31).contains(&column) && !visible.contains(&column) {
            visible.push(column);
        }
    }
    if visible.is_empty() {
        return None;
    }
    visible.insert(0, 1);
    visible.insert(0, 0);
    Some(visible)
}

/// The narrowest usable width for each Songs-table column. The status and
/// check columns stay at their reference sizes because they carry glyphs
/// rather than text; the metadata columns may still be narrowed substantially.
pub const MIN_COLUMN_WIDTHS: [f32; 31] = [
    45.0, 28.0, 120.0, 50.0, 80.0, 80.0, 60.0, 79.0, 45.0, 100.0, 100.0, 50.0, 70.0, 50.0, 60.0,
    70.0, 55.0, 55.0, 60.0, 80.0, 80.0, 45.0, 45.0, 80.0, 100.0, 60.0, 55.0, 80.0, 80.0, 70.0,
    100.0,
];

/// Keep a width vector usable. Legacy nine-, twelve- and twenty-one-value
/// vectors are extended with the new defaults, so an upgrade keeps the
/// operator's existing widths. Other wrong-length vectors are rejected rather
/// than guessed at; individual non-finite values fall back to the default width.
pub fn normalize_column_widths(widths: &[f32]) -> Option<Vec<f32>> {
    let mut widths = widths.to_vec();
    if matches!(widths.len(), 9 | 12 | 21) {
        widths.extend_from_slice(&DEFAULT_COLUMN_WIDTHS[widths.len()..]);
    }
    if widths.len() != DEFAULT_COLUMN_WIDTHS.len() {
        return None;
    }
    Some(
        widths
            .iter()
            .enumerate()
            .map(|(index, width)| {
                if width.is_finite() {
                    width.clamp(MIN_COLUMN_WIDTHS[index], 1200.0)
                } else {
                    DEFAULT_COLUMN_WIDTHS[index]
                }
            })
            .collect(),
    )
}

/// View state worth carrying across launches. Deliberately small: anything that
/// could be rebuilt from the library is not stored here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppState {
    /// The library XML last opened successfully.
    pub library: Option<PathBuf>,
    /// The selected source by name, because playlist IDs are not stable across
    /// imports of a re-exported library.
    pub source: Option<String>,
    /// Songs or Playlists; absent/unknown values retain the existing playlist UI.
    pub library_presentation: Option<String>,
    /// Whether the Playlists sidebar disclosure shows unpinned playlists.
    pub playlists_expanded: Option<bool>,
    /// Whether the Songs column browser was shown.
    pub column_browser: Option<bool>,
    /// The column the library was last sorted by, in table order: 0 is the
    /// library's own order and 2 to 8 are the sortable columns. Remembered
    /// because the operator almost always wants the same one, and having to set
    /// it on every launch is a chore the application can do without.
    pub sort_column: Option<i32>,
    /// Whether that column was ascending. Kept beside the column, because the
    /// direction is part of the same choice.
    pub sort_ascending: Option<bool>,
    /// The Songs table's column widths in logical pixels, in table order.
    /// `None` starts from the reference widths.
    pub column_widths: Option<Vec<f32>>,
    /// The visible Songs-table columns by their original indices. `None`
    /// starts with every column visible.
    pub visible_columns: Option<Vec<i32>>,
    /// The Playlists table's own widths. Playlists are a curated, ordered
    /// surface, so their column layout is remembered separately from Songs
    /// instead of inheriting a later Songs change. `None` falls back to the
    /// Songs widths.
    pub playlist_column_widths: Option<Vec<f32>>,
    /// The visible Playlists-table columns by their original indices. `None`
    /// falls back to the Songs visible set.
    pub playlist_visible_columns: Option<Vec<i32>>,
    /// Whether the table header is shown. Hiding it is a density choice for
    /// small windows; the column geometry and sorting stay in effect.
    pub show_column_headers: Option<bool>,
    /// Window size in logical pixels, excluding the frame.
    ///
    /// The logical size is the same size on any display, so a window
    /// remembered on one display is not blown up on another. The window is
    /// given it in physical pixels, which is what the window manager applies
    /// exactly.
    pub window: Option<(u32, u32)>,
    /// Where the window was, in logical pixels. A position that no longer
    /// falls on a display is moved back onto one.
    pub window_position: Option<(i32, i32)>,
    /// Whether the window was maximised when it was closed.
    ///
    /// Kept separately from the size and the place, which are the window's
    /// *normal* geometry: a maximised window reports the work area as its size,
    /// and remembering that would restore a window that is larger than the
    /// display on the next launch.
    pub maximized: Option<bool>,
    /// Whether the window was minimised when it was closed. Recorded but not
    /// acted on: a window that opens minimised looks like a failed launch.
    pub minimized: Option<bool>,
    /// The frame rectangle in physical pixels: x, y, width, height. The frame,
    /// not the client area, because the frame is what the window manager places.
    pub window_frame: Option<(i32, i32, u32, u32)>,
    /// The device name of the display the frame was measured on, e.g.
    /// `\\.\DISPLAY1`. A name survives re-ordering; an index does not.
    pub window_display: Option<String>,
    /// The dpi of that display, so the rectangle can be converted rather than
    /// reinterpreted on a display with a different scale.
    pub window_dpi: Option<u32>,
    /// The work area of that display, so a snapped window can be recognised as a
    /// fraction of a screen instead of a pixel count.
    pub window_work: Option<(i32, i32, u32, u32)>,
    /// How much the window's frame adds around its client area: width and height.
    ///
    /// The frame is what the window manager places and what must fit inside the
    /// work area; the client area is what the toolkit sizes. Mixing the two hides
    /// a strip of the window behind the taskbar, so the difference is recorded
    /// rather than assumed.
    pub window_border: Option<(i32, i32)>,
    /// Whether the menu bar is shown. `None` means the default, which is shown.
    pub menu_bar: Option<bool>,
    /// Whether a release year is appended to album titles. `None` keeps the
    /// established behaviour, which is shown.
    pub show_album_year: Option<bool>,
    /// Display billing for featured artists: `None`/`feat.` canonical, or
    /// `ft.`. Never changes stored roles, joins or raw tags.
    pub feature_billing: Option<String>,
    /// Whether the current song is published to the local Discord client.
    pub discord_presence: Option<bool>,
    /// Which colour field the Albums view uses: `selected` follows the selected
    /// album cover, `theme` keeps a quieter theme-derived field. `None` is the
    /// selected-album default.
    pub album_lava: Option<String>,
    /// Which accent tone the widgets are tinted with: `None` is the reference
    /// tone, `Some("system")` asks for the platform's own.
    pub accent: Option<String>,
    pub sync_name: Option<String>,
    pub sync_auto_start: Option<bool>,
    /// Whether the explicit LAN listener is enabled. It is separate from
    /// whether that listener is currently active.
    pub sync_lan: Option<bool>,
    /// Which interface family is used: `None` is the default face.
    pub font: Option<String>,
    /// Seasonal player background: `off`, `christmas`, `december` or `always`.
    pub winter_frost: Option<String>,
    /// The stable appearance identifier. `None` is a new installation, which
    /// starts on Eternal Light; a state file written before themes existed is
    /// migrated to Millennium so an update does not silently restyle the
    /// window.
    pub theme: Option<String>,
    /// What deleting a song does once the operator has said "Don't ask again":
    /// `None` asks, `Some("library")` removes it from the library only, and
    /// `Some("recycle")` also moves the file to the Recycle Bin.
    ///
    /// The preference is what makes the Delete key a single action rather than
    /// a question every time. An explicit Edit-menu verb is never intercepted by
    /// it: the menu names the outcome, so it is carried out as named.
    pub delete_kind: Option<String>,
    /// The folder the last conversion wrote to.
    ///
    /// Restored so a repeat conversion is not set up again from an empty field.
    /// It is a folder the operator chose, not a media folder the application
    /// picked, so replacing it is their decision and not ours.
    pub conversion_destination: Option<PathBuf>,
    /// The encoder the last conversion used, in the panel's own order.
    ///
    /// Stored as the index rather than the encoder's name because the panel and
    /// the core share the order; a value the panel cannot offer is dropped on
    /// load rather than trusted.
    pub conversion_encoder: Option<i32>,
    /// Whether the last conversion or import added its output to the library.
    pub conversion_add: Option<bool>,
    /// The encoder settings the last run used, as indices into the lists that
    /// encoder offers. Kept separately because the lists differ per format: a
    /// value is only meaningful beside the format it was chosen for, and it is
    /// clamped to the current list on load rather than trusted.
    pub conversion_bit_rate: Option<i32>,
    pub conversion_sample_rate: Option<i32>,
    /// 0 automatic, 1 mono, 2 stereo.
    pub conversion_channels: Option<i32>,
    /// Files added with File > Add File to Library.
    ///
    /// These are paths, not a second library: the library file itself is never
    /// rewritten. They are re-probed on the next launch and merged with
    /// whatever library XML is open.
    pub added_files: Vec<PathBuf>,
}

impl AppState {
    pub fn sync_library_name(&self) -> String {
        self.sync_name.clone().unwrap_or_else(|| {
            let user = std::env::var("USERNAME")
                .or_else(|_| std::env::var("USER"))
                .unwrap_or_default();
            if !user.trim().is_empty()
                && !["user", "admin", "administrator", "root"]
                    .contains(&user.to_lowercase().as_str())
            {
                return format!("{}'s Library", user.trim());
            }
            std::env::var("COMPUTERNAME")
                .or_else(|_| std::env::var("HOSTNAME"))
                .unwrap_or_else(|_| "Desktop".to_owned())
        })
    }

    /// Whether the menu bar should be shown. The default is shown.
    pub fn menu_bar_shown(&self) -> bool {
        self.menu_bar.unwrap_or(true)
    }

    /// Whether release years should be shown after album titles. The default is
    /// shown so an existing library keeps its current labels.
    pub fn show_album_year(&self) -> bool {
        self.show_album_year.unwrap_or(true)
    }

    /// Featured-artist display billing. The canonical default is `feat.`.
    pub fn feature_billing_marker(&self) -> &str {
        match self.feature_billing.as_deref().map(str::trim) {
            Some("ft.") | Some("ft") | Some("FT.") | Some("FT") => "ft.",
            _ => "feat.",
        }
    }

    /// The Albums background mode. Unknown values fall back to the selected
    /// album, not to an arbitrary theme.
    pub fn album_lava_choice(&self) -> &str {
        match self.album_lava.as_deref() {
            Some("theme") => "theme",
            _ => "selected",
        }
    }

    pub fn winter_frost_choice(&self) -> &str {
        match self.winter_frost.as_deref() {
            Some("christmas") => "christmas",
            Some("december") => "december",
            Some("always") => "always",
            _ => "off",
        }
    }

    /// The accent tone to use: `None` is the reference tone, `Some` is the
    /// platform's own.
    pub fn accent_choice(&self) -> Option<&str> {
        self.accent.as_deref()
    }

    /// The interface family to use: `None` is the default face.
    pub fn font_choice(&self) -> Option<&str> {
        self.font.as_deref()
    }

    /// The remembered appearance. `None` means this state predates themes and
    /// the caller should apply the new-install default.
    pub fn theme_choice(&self) -> Option<&str> {
        self.theme.as_deref()
    }

    /// Load the state, or an empty one. A missing or unreadable file is not an
    /// error worth interrupting a launch for.
    pub fn load() -> Self {
        match state_path() {
            Some(path) => Self::load_from(&path),
            None => Self::default(),
        }
    }

    pub fn save_checked(&self) -> anyhow::Result<()> {
        let path =
            state_path().ok_or_else(|| anyhow::anyhow!("No configuration directory available"))?;
        self.save_to(&path)
    }

    pub fn save(&self) {
        if let Some(path) = state_path() {
            if let Err(error) = self.save_to(&path) {
                eprintln!("eternal: could not save window state: {error}");
            }
        }
    }

    pub fn load_from(path: &Path) -> Self {
        /// Read four integers that together describe a rectangle or work area.
        fn quad(
            dict: &plist::Dictionary,
            x_key: &str,
            y_key: &str,
            width_key: &str,
            height_key: &str,
        ) -> Option<(i32, i32, u32, u32)> {
            let number = |key: &str| dict.get(key).and_then(|value| value.as_signed_integer());
            let x = number(x_key).and_then(|v| i32::try_from(v).ok())?;
            let y = number(y_key).and_then(|v| i32::try_from(v).ok())?;
            let width = number(width_key).and_then(|v| u32::try_from(v).ok())?;
            let height = number(height_key).and_then(|v| u32::try_from(v).ok())?;
            Some((x, y, width, height))
        }
        let Ok(value) = plist::Value::from_file(path) else {
            return Self::default();
        };
        let Some(dict) = value.as_dictionary() else {
            return Self::default();
        };
        let text = |key: &str| {
            dict.get(key)
                .and_then(|value| value.as_string())
                .map(str::to_owned)
        };
        Self {
            library: text("Last Library").map(PathBuf::from),
            source: text("Selected Source"),
            library_presentation: text("Library Presentation"),
            playlists_expanded: dict
                .get("Playlists Expanded")
                .and_then(|value| value.as_boolean()),
            column_browser: dict
                .get("Column Browser")
                .and_then(|value| value.as_boolean()),
            sort_column: dict
                .get("Library Sort Column")
                .and_then(|value| value.as_signed_integer())
                .and_then(|v| i32::try_from(v).ok()),
            sort_ascending: dict
                .get("Library Sort Ascending")
                .and_then(|value| value.as_boolean()),
            column_widths: dict
                .get("Library Column Widths")
                .and_then(|value| value.as_array())
                .and_then(|values| {
                    let widths: Vec<f32> = values
                        .iter()
                        .filter_map(|value| {
                            value
                                .as_real()
                                .or_else(|| value.as_signed_integer().map(|value| value as f64))
                                .map(|value| value as f32)
                        })
                        .collect();
                    normalize_column_widths(&widths)
                }),
            visible_columns: dict
                .get("Library Visible Columns")
                .and_then(|value| value.as_array())
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|value| value.as_signed_integer())
                        .filter_map(|value| i32::try_from(value).ok())
                        .collect::<Vec<_>>()
                })
                .and_then(|columns| normalize_visible_columns(&columns)),
            playlist_column_widths: dict
                .get("Playlist Column Widths")
                .and_then(|value| value.as_array())
                .and_then(|values| {
                    let widths: Vec<f32> = values
                        .iter()
                        .filter_map(|value| {
                            value
                                .as_real()
                                .or_else(|| value.as_signed_integer().map(|value| value as f64))
                                .map(|value| value as f32)
                        })
                        .collect();
                    normalize_column_widths(&widths)
                }),
            playlist_visible_columns: dict
                .get("Playlist Visible Columns")
                .and_then(|value| value.as_array())
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|value| value.as_signed_integer())
                        .filter_map(|value| i32::try_from(value).ok())
                        .collect::<Vec<_>>()
                })
                .and_then(|columns| normalize_visible_columns(&columns)),
            show_column_headers: dict
                .get("Show Column Headers")
                .and_then(|value| value.as_boolean()),
            menu_bar: dict.get("Menu Bar").and_then(|value| value.as_boolean()),
            show_album_year: dict
                .get("Show Album Year")
                .and_then(|value| value.as_boolean()),
            feature_billing: text("Feature Billing"),
            discord_presence: dict
                .get("Discord Presence")
                .and_then(|value| value.as_boolean()),
            album_lava: text("Album Lava"),
            winter_frost: text("Winter Frost"),
            accent: text("Accent Tone"),
            sync_name: text("Sync Library Name"),
            sync_auto_start: dict
                .get("Sync Auto Start")
                .and_then(|value| value.as_boolean()),
            sync_lan: dict
                .get("Sync LAN Sharing")
                .and_then(|value| value.as_boolean()),
            font: text("Interface Font"),
            theme: text("Theme"),
            delete_kind: text("Delete Kind"),
            conversion_destination: text("Conversion Destination").map(PathBuf::from),
            conversion_encoder: dict
                .get("Conversion Encoder")
                .and_then(|value| value.as_signed_integer())
                .and_then(|v| i32::try_from(v).ok()),
            conversion_add: dict
                .get("Conversion Adds To Library")
                .and_then(|value| value.as_boolean()),
            conversion_bit_rate: dict
                .get("Conversion Bit Rate")
                .and_then(|value| value.as_signed_integer())
                .and_then(|v| i32::try_from(v).ok()),
            conversion_sample_rate: dict
                .get("Conversion Sample Rate")
                .and_then(|value| value.as_signed_integer())
                .and_then(|v| i32::try_from(v).ok()),
            conversion_channels: dict
                .get("Conversion Channels")
                .and_then(|value| value.as_signed_integer())
                .and_then(|v| i32::try_from(v).ok()),
            added_files: dict
                .get("Added Files")
                .and_then(|value| value.as_array())
                .map(|array| {
                    array
                        .iter()
                        .filter_map(|value| value.as_string())
                        .map(PathBuf::from)
                        .collect()
                })
                .unwrap_or_default(),
            window: match (dict.get("Window Width"), dict.get("Window Height")) {
                (Some(width), Some(height)) => {
                    let width = width
                        .as_signed_integer()
                        .and_then(|v| u32::try_from(v).ok());
                    let height = height
                        .as_signed_integer()
                        .and_then(|v| u32::try_from(v).ok());
                    width.zip(height)
                }
                _ => None,
            },
            window_position: match (dict.get("Window X"), dict.get("Window Y")) {
                (Some(x), Some(y)) => {
                    let x = x.as_signed_integer().and_then(|v| i32::try_from(v).ok());
                    let y = y.as_signed_integer().and_then(|v| i32::try_from(v).ok());
                    x.zip(y)
                }
                _ => None,
            },
            maximized: dict
                .get("Window Maximized")
                .and_then(|value| value.as_boolean()),
            minimized: dict
                .get("Window Minimized")
                .and_then(|value| value.as_boolean()),
            window_frame: quad(
                dict,
                "Window Frame X",
                "Window Frame Y",
                "Window Frame Width",
                "Window Frame Height",
            ),
            window_display: text("Window Display"),
            window_dpi: dict
                .get("Window Dpi")
                .and_then(|value| value.as_signed_integer())
                .and_then(|v| u32::try_from(v).ok()),
            window_work: quad(
                dict,
                "Window Work X",
                "Window Work Y",
                "Window Work Width",
                "Window Work Height",
            ),
            window_border: match (
                dict.get("Window Border Width"),
                dict.get("Window Border Height"),
            ) {
                (Some(width), Some(height)) => {
                    let width = width
                        .as_signed_integer()
                        .and_then(|v| i32::try_from(v).ok());
                    let height = height
                        .as_signed_integer()
                        .and_then(|v| i32::try_from(v).ok());
                    width.zip(height)
                }
                _ => None,
            },
        }
    }

    pub fn save_to(&self, path: &Path) -> anyhow::Result<()> {
        let mut dict = plist::Dictionary::new();
        if let Some(library) = &self.library {
            dict.insert(
                "Last Library".into(),
                plist::Value::String(library.to_string_lossy().into_owned()),
            );
        }
        if let Some(source) = &self.source {
            dict.insert(
                "Selected Source".into(),
                plist::Value::String(source.clone()),
            );
        }
        if let Some(column) = self.sort_column {
            dict.insert(
                "Library Sort Column".into(),
                plist::Value::from(i64::from(column)),
            );
        }
        if let Some(ascending) = self.sort_ascending {
            dict.insert(
                "Library Sort Ascending".into(),
                plist::Value::Boolean(ascending),
            );
        }
        if let Some(widths) = &self.column_widths {
            dict.insert(
                "Library Column Widths".into(),
                plist::Value::Array(
                    widths
                        .iter()
                        .map(|width| plist::Value::from(f64::from(*width)))
                        .collect(),
                ),
            );
        }
        if let Some(columns) = &self.visible_columns {
            dict.insert(
                "Library Visible Columns".into(),
                plist::Value::Array(
                    columns
                        .iter()
                        .map(|column| plist::Value::from(i64::from(*column)))
                        .collect(),
                ),
            );
        }
        if let Some(widths) = &self.playlist_column_widths {
            dict.insert(
                "Playlist Column Widths".into(),
                plist::Value::Array(
                    widths
                        .iter()
                        .map(|width| plist::Value::from(f64::from(*width)))
                        .collect(),
                ),
            );
        }
        if let Some(columns) = &self.playlist_visible_columns {
            dict.insert(
                "Playlist Visible Columns".into(),
                plist::Value::Array(
                    columns
                        .iter()
                        .map(|column| plist::Value::from(i64::from(*column)))
                        .collect(),
                ),
            );
        }
        if let Some(shown) = self.show_column_headers {
            dict.insert("Show Column Headers".into(), plist::Value::Boolean(shown));
        }
        if let Some(presentation) = &self.library_presentation {
            dict.insert(
                "Library Presentation".into(),
                plist::Value::String(presentation.clone()),
            );
        }
        if let Some(expanded) = self.playlists_expanded {
            dict.insert("Playlists Expanded".into(), plist::Value::Boolean(expanded));
        }
        if let Some(column_browser) = self.column_browser {
            dict.insert(
                "Column Browser".into(),
                plist::Value::Boolean(column_browser),
            );
        }
        if let Some((width, height)) = self.window {
            dict.insert("Window Width".into(), plist::Value::from(i64::from(width)));
            dict.insert(
                "Window Height".into(),
                plist::Value::from(i64::from(height)),
            );
        }
        if let Some((x, y)) = self.window_position {
            dict.insert("Window X".into(), plist::Value::from(i64::from(x)));
            dict.insert("Window Y".into(), plist::Value::from(i64::from(y)));
        }
        if let Some(maximized) = self.maximized {
            dict.insert("Window Maximized".into(), plist::Value::Boolean(maximized));
        }
        if let Some(minimized) = self.minimized {
            dict.insert("Window Minimized".into(), plist::Value::Boolean(minimized));
        }
        if let Some((x, y, width, height)) = self.window_frame {
            dict.insert("Window Frame X".into(), plist::Value::from(i64::from(x)));
            dict.insert("Window Frame Y".into(), plist::Value::from(i64::from(y)));
            dict.insert(
                "Window Frame Width".into(),
                plist::Value::from(i64::from(width)),
            );
            dict.insert(
                "Window Frame Height".into(),
                plist::Value::from(i64::from(height)),
            );
        }
        if let Some(display) = &self.window_display {
            dict.insert(
                "Window Display".into(),
                plist::Value::String(display.clone()),
            );
        }
        if let Some(dpi) = self.window_dpi {
            dict.insert("Window Dpi".into(), plist::Value::from(i64::from(dpi)));
        }
        if let Some((x, y, width, height)) = self.window_work {
            dict.insert("Window Work X".into(), plist::Value::from(i64::from(x)));
            dict.insert("Window Work Y".into(), plist::Value::from(i64::from(y)));
            dict.insert(
                "Window Work Width".into(),
                plist::Value::from(i64::from(width)),
            );
            dict.insert(
                "Window Work Height".into(),
                plist::Value::from(i64::from(height)),
            );
        }
        if let Some((width, height)) = self.window_border {
            dict.insert(
                "Window Border Width".into(),
                plist::Value::from(i64::from(width)),
            );
            dict.insert(
                "Window Border Height".into(),
                plist::Value::from(i64::from(height)),
            );
        }
        if let Some(shown) = self.menu_bar {
            dict.insert("Menu Bar".into(), plist::Value::Boolean(shown));
        }
        if let Some(shown) = self.show_album_year {
            dict.insert("Show Album Year".into(), plist::Value::Boolean(shown));
        }
        if let Some(mode) = &self.feature_billing {
            dict.insert("Feature Billing".into(), plist::Value::String(mode.clone()));
        }
        if let Some(shown) = self.discord_presence {
            dict.insert("Discord Presence".into(), plist::Value::Boolean(shown));
        }
        if let Some(mode) = &self.album_lava {
            dict.insert("Album Lava".into(), plist::Value::String(mode.clone()));
        }
        if let Some(mode) = &self.winter_frost {
            dict.insert("Winter Frost".into(), plist::Value::String(mode.clone()));
        }
        if let Some(enabled) = self.sync_auto_start {
            dict.insert("Sync Auto Start".into(), plist::Value::Boolean(enabled));
        }
        if let Some(enabled) = self.sync_lan {
            dict.insert("Sync LAN Sharing".into(), plist::Value::Boolean(enabled));
        }
        if let Some(name) = &self.sync_name {
            dict.insert(
                "Sync Library Name".into(),
                plist::Value::String(name.clone()),
            );
        }
        if let Some(accent) = &self.accent {
            dict.insert("Accent Tone".into(), plist::Value::String(accent.clone()));
        }
        if let Some(font) = &self.font {
            dict.insert("Interface Font".into(), plist::Value::String(font.clone()));
        }
        if let Some(theme) = &self.theme {
            dict.insert("Theme".into(), plist::Value::String(theme.clone()));
        }
        if let Some(kind) = &self.delete_kind {
            dict.insert("Delete Kind".into(), plist::Value::String(kind.clone()));
        }
        if let Some(destination) = &self.conversion_destination {
            dict.insert(
                "Conversion Destination".into(),
                plist::Value::String(destination.to_string_lossy().into_owned()),
            );
        }
        if let Some(encoder) = self.conversion_encoder {
            dict.insert(
                "Conversion Encoder".into(),
                plist::Value::from(i64::from(encoder)),
            );
        }
        if let Some(add) = self.conversion_add {
            dict.insert(
                "Conversion Adds To Library".into(),
                plist::Value::Boolean(add),
            );
        }
        for (key, value) in [
            ("Conversion Bit Rate", self.conversion_bit_rate),
            ("Conversion Sample Rate", self.conversion_sample_rate),
            ("Conversion Channels", self.conversion_channels),
        ] {
            if let Some(value) = value {
                dict.insert(key.into(), plist::Value::from(i64::from(value)));
            }
        }
        if !self.added_files.is_empty() {
            dict.insert(
                "Added Files".into(),
                plist::Value::Array(
                    self.added_files
                        .iter()
                        .map(|file| plist::Value::String(file.to_string_lossy().into_owned()))
                        .collect(),
                ),
            );
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Written beside the file and renamed over it, so a crash mid-write
        // cannot leave a half-written state: the library path, the font choice
        // and the geometry all live in this one file.
        let temporary = path.with_extension("plist.tmp");
        plist::Value::Dictionary(dict)
            .to_file_xml(&temporary)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        std::fs::rename(&temporary, path).map_err(|error| anyhow::anyhow!("{error}"))
    }
}

/// The platform's per-user configuration directory, below an Eternal folder.
fn state_path() -> Option<PathBuf> {
    Some(config_root()?.join("Eternal").join("state.plist"))
}

/// A stable identity for this installation, separate from its mutable
/// network addresses. It is created once and reused across launches; the
/// pairing token still authenticates a device, while this id lets a paired
/// client recognize the same host after its route changes.
pub(crate) fn host_id() -> String {
    let Some(path) = config_root().map(|root| root.join("Eternal").join("host-id")) else {
        return generated_host_id();
    };
    if let Ok(value) = std::fs::read_to_string(&path) {
        let value = value.trim();
        if !value.is_empty() {
            return value.to_owned();
        }
    }
    let value = generated_host_id();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
        let _ = std::fs::write(path, format!("{value}\n"));
    }
    value
}

/// The key a paired client uses to authenticate the host's route
/// advertisements. It is created once, stays on this machine, and is sent only
/// during secure pairing.
pub(crate) fn route_key() -> String {
    let Some(path) = config_root().map(|root| root.join("Eternal").join("route-key")) else {
        return generated_host_id();
    };
    if let Ok(value) = std::fs::read_to_string(&path) {
        let value = value.trim();
        if !value.is_empty() {
            return value.to_owned();
        }
    }
    let value = generated_host_id();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
        let _ = std::fs::write(path, format!("{value}\n"));
    }
    value
}

fn generated_host_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!("{:x}-{:x}", nanos, std::process::id())
}

#[cfg(windows)]
pub(crate) fn config_root() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

#[cfg(not(windows))]
pub(crate) fn config_root() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eternal-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn state_round_trips_through_the_plist() {
        let path = temp_file("round-trip.plist");
        let state = AppState {
            library: Some(PathBuf::from(r"C:\Example\Music\iTunes Music Library.xml")),
            source: Some("Recently Added".into()),
            library_presentation: Some("songs".into()),
            playlists_expanded: Some(true),
            column_browser: Some(true),
            sort_column: Some(4),
            sort_ascending: Some(true),
            column_widths: Some(vec![
                45.0, 28.0, 220.0, 59.0, 140.0, 125.0, 80.0, 79.0, 45.0, 150.0, 150.0, 50.0, 130.0,
                70.0, 80.0, 90.0, 70.0, 70.0, 80.0, 100.0, 100.0, 50.0, 50.0, 130.0, 180.0, 80.0,
                70.0, 100.0, 100.0, 90.0, 200.0,
            ]),
            visible_columns: Some(vec![0, 1, 2, 4, 5, 6, 7, 8, 9, 11, 14, 19, 21, 25]),
            playlist_column_widths: Some(vec![
                45.0, 28.0, 260.0, 59.0, 150.0, 125.0, 80.0, 79.0, 45.0, 160.0, 140.0, 50.0, 130.0,
                70.0, 80.0, 90.0, 70.0, 70.0, 80.0, 100.0, 100.0, 50.0, 50.0, 130.0, 180.0, 80.0,
                70.0, 100.0, 100.0, 90.0, 200.0,
            ]),
            playlist_visible_columns: Some(vec![0, 1, 2, 3, 4, 5, 8, 9, 12, 14, 21, 30]),
            show_column_headers: Some(false),
            window: Some((2560, 1440)),
            window_position: Some((120, 80)),
            maximized: Some(false),
            minimized: Some(false),
            window_frame: Some((-11, -11, 2582, 1390)),
            window_display: Some(r"\\.\DISPLAY1".into()),
            window_dpi: Some(144),
            window_work: Some((0, 0, 2560, 1400)),
            window_border: Some((22, 56)),
            menu_bar: Some(false),
            show_album_year: Some(false),
            feature_billing: Some("ft.".into()),
            discord_presence: Some(false),
            album_lava: Some("theme".into()),
            winter_frost: Some("december".into()),
            accent: Some("system".into()),
            sync_name: Some("Eternal Library".into()),
            sync_auto_start: Some(true),
            sync_lan: Some(true),
            font: Some("segoe".into()),
            theme: Some("eternal-dark".into()),
            delete_kind: Some("recycle".into()),
            conversion_destination: Some(PathBuf::from(r"C:\Example\Music\Eternal\Converted")),
            conversion_encoder: Some(5),
            conversion_add: Some(false),
            conversion_bit_rate: Some(10),
            conversion_sample_rate: Some(0),
            conversion_channels: Some(2),
            added_files: vec![
                PathBuf::from(r"C:\Example\Music\added.flac"),
                PathBuf::from(r"C:\Example\Music\another.mp3"),
            ],
        };
        state.save_to(&path).expect("saves");
        assert_eq!(AppState::load_from(&path), state, "every field survives");
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn visible_columns_keep_the_status_columns_and_at_least_one_metadata_column() {
        assert_eq!(
            normalize_visible_columns(&[2, 4, 4]),
            Some(vec![0, 1, 2, 4])
        );
        assert_eq!(
            normalize_visible_columns(&[5, 2, 9, 11]),
            Some(vec![0, 1, 5, 2, 9, 11]),
            "metadata order is the operator's order"
        );
        assert_eq!(normalize_visible_columns(&[0, 1]), None);
        assert_eq!(
            normalize_visible_columns(&[-1, 0, 1, 31]),
            None,
            "no metadata survives an invalid list"
        );
    }

    #[test]
    fn column_widths_reject_bad_shapes_and_clamp_narrow_values() {
        assert_eq!(normalize_column_widths(&[1.0; 8]), None);
        let widths = normalize_column_widths(&[10.0; 31]).expect("thirty-one widths are accepted");
        assert_eq!(widths, MIN_COLUMN_WIDTHS.to_vec());
        let non_finite = normalize_column_widths(&[
            f32::NAN,
            28.0,
            200.0,
            59.0,
            125.0,
            125.0,
            80.0,
            79.0,
            45.0,
            150.0,
            150.0,
            50.0,
        ])
        .expect("a non-finite width does not discard the row");
        assert_eq!(non_finite[0], DEFAULT_COLUMN_WIDTHS[0]);
    }

    #[test]
    fn legacy_nine_column_widths_are_extended_not_rejected() {
        let widths =
            normalize_column_widths(&[45.0, 28.0, 220.0, 59.0, 140.0, 125.0, 80.0, 79.0, 45.0])
                .expect("legacy widths are accepted");
        assert_eq!(widths.len(), DEFAULT_COLUMN_WIDTHS.len());
        assert_eq!(widths[2], 220.0);
        assert_eq!(widths[9], DEFAULT_COLUMN_WIDTHS[9]);
    }

    #[test]
    fn the_preferences_have_sensible_defaults() {
        let state = AppState::default();
        assert!(state.menu_bar_shown(), "the menu bar is shown by default");
        assert!(
            state.show_album_year(),
            "release years are shown by default"
        );
        assert_eq!(
            state.feature_billing_marker(),
            "feat.",
            "featured billing defaults to the canonical feat. marker"
        );
        assert_eq!(
            state.album_lava_choice(),
            "selected",
            "the selected-album field is the default"
        );
        assert!(
            state.accent_choice().is_none(),
            "the reference accent is the default"
        );
        assert!(
            state.font_choice().is_none(),
            "the default face is the default"
        );
        assert!(
            state.theme_choice().is_none(),
            "a new installation has no saved appearance"
        );
        assert!(
            state.playlists_expanded.is_none(),
            "the Playlists disclosure starts from its default state"
        );
    }

    #[test]
    fn a_stored_menu_bar_choice_is_remembered() {
        let path = temp_file("menu-bar.plist");
        AppState {
            menu_bar: Some(false),
            ..Default::default()
        }
        .save_to(&path)
        .expect("saves");
        let loaded = AppState::load_from(&path);
        assert!(!loaded.menu_bar_shown(), "a hidden menu bar stays hidden");
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn the_delete_choice_asks_until_it_is_remembered() {
        let path = temp_file("delete-kind.plist");
        assert!(
            AppState::default().delete_kind.is_none(),
            "nothing is assumed before the operator chooses"
        );
        AppState {
            delete_kind: Some("library".into()),
            ..Default::default()
        }
        .save_to(&path)
        .expect("saves");
        assert_eq!(
            AppState::load_from(&path).delete_kind.as_deref(),
            Some("library"),
            "the answer to 'don't ask again' survives a relaunch"
        );
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn a_pre_theme_state_file_uses_the_default_appearance() {
        let path = temp_file("pre-theme.plist");
        let mut dict = plist::Dictionary::new();
        dict.insert("Menu Bar".into(), plist::Value::Boolean(false));
        plist::Value::Dictionary(dict)
            .to_file_xml(&path)
            .expect("writes");
        let loaded = AppState::load_from(&path);
        assert_eq!(loaded.theme_choice(), None);
        assert!(!loaded.menu_bar_shown(), "the old choice still applies");
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn a_missing_state_file_is_empty_not_an_error() {
        let path = temp_file("does-not-exist.plist");
        assert_eq!(AppState::load_from(&path), AppState::default());
    }

    #[test]
    fn an_empty_state_does_not_claim_a_library() {
        let path = temp_file("empty.plist");
        AppState::default().save_to(&path).expect("saves");
        let loaded = AppState::load_from(&path);
        assert!(loaded.library.is_none(), "no library is remembered");
        assert!(loaded.source.is_none());
        assert!(loaded.window.is_none());
        std::fs::remove_file(path).ok();
    }
}
