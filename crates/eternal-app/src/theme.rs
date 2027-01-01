//! Stable appearance identifiers and the shared theme catalogue.
//!
//! The catalogue is generated from Juna Terminal's published terminal palettes
//! and mapped to Eternal's semantic roles. Keeping it as data lets the desktop,
//! phone and TV add appearances without asking the Slint compiler to emit a
//! static palette for every theme.

use serde::Deserialize;
use std::sync::OnceLock;

/// New installations start on Eternal's own light appearance.
pub const DEFAULT_NEW: &str = "eternal-light";

/// One semantic colour role, in the order the desktop window consumes.
pub const COLOR_ROLES: [&str; 36] = [
    "chrome",
    "sidebar",
    "ink",
    "divider",
    "canvas",
    "chrome_top",
    "player_bar_top",
    "player_bar_bottom",
    "navigation",
    "lcd_top",
    "lcd_bottom",
    "lcd_border",
    "lcd_wordmark",
    "lcd_wordmark_highlight",
    "secondary_ink",
    "muted_ink",
    "caution_background",
    "caution_hover",
    "caution_pressed",
    "caution_border",
    "caution_ink",
    "disabled_ink",
    "caption_ink",
    "status",
    "status_ink",
    "accent",
    "accent_ink",
    "success_ink",
    "danger_ink",
    "selection",
    "selection_ink",
    "stripe",
    "sidebar_selection",
    "tooltip_background",
    "tooltip_border",
    "tooltip_ink",
];

#[derive(Debug, Clone, Deserialize)]
pub struct ThemeSpec {
    pub id: String,
    pub label: String,
    pub dark: bool,
    pub colors: serde_json::Value,
}

/// Every appearance this build knows how to apply.
pub fn catalog() -> &'static [ThemeSpec] {
    static CATALOG: OnceLock<Vec<ThemeSpec>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../../assets/themes/catalog.json"))
                .unwrap_or_default()
        })
        .as_slice()
}

/// Resolve an identifier from preferences or a future sync record.
///
/// Unknown values fall back to the new-install appearance rather than leaving
/// the Slint palette in an undefined state.
pub fn normalize(id: &str) -> &'static str {
    catalog()
        .iter()
        .find(|theme| theme.id == id)
        .map(|theme| theme.id.as_str())
        .unwrap_or(DEFAULT_NEW)
}

pub fn spec(id: &str) -> Option<&'static ThemeSpec> {
    catalog().iter().find(|theme| theme.id == id)
}

/// The 36 semantic colours, in `COLOR_ROLES` order. Missing or malformed
/// values fall back to black before the accessibility pass normalises text
/// roles. Imported terminal palettes keep their identity, but every role that
/// carries text is lifted toward the dark or light end only as far as needed
/// to stay readable on the surfaces where the desktop actually paints it.
pub fn colors(theme: &ThemeSpec) -> Vec<slint::Color> {
    let mut resolved: Vec<slint::Color> = COLOR_ROLES
        .iter()
        .map(|role| {
            theme
                .colors
                .get(role)
                .and_then(|value| value.as_str())
                .and_then(parse_color)
                .unwrap_or_else(|| slint::Color::from_rgb_u8(0, 0, 0))
        })
        .collect();
    normalize_accessible(&mut resolved);
    resolved
}

const TEXT_SURFACES: [&str; 9] = [
    "canvas",
    "sidebar",
    "chrome",
    "chrome_top",
    "navigation",
    "stripe",
    "sidebar_selection",
    "player_bar_top",
    "player_bar_bottom",
];

const ACCENT_SURFACES: [&str; 8] = [
    "canvas",
    "sidebar",
    "chrome",
    "chrome_top",
    "navigation",
    "sidebar_selection",
    "player_bar_top",
    "player_bar_bottom",
];

const STATUS_SURFACES: [&str; 4] = ["canvas", "sidebar", "chrome_top", "status"];

const AA_NORMAL: f32 = 4.5;
// Leave room for 8-bit compositing and theme round-trips after the guard.
const AA_HEADROOM: f32 = AA_NORMAL + 0.1;

fn role_index(role: &str) -> Option<usize> {
    COLOR_ROLES.iter().position(|candidate| *candidate == role)
}

fn role_color(colors: &[slint::Color], role: &str) -> slint::Color {
    role_index(role)
        .and_then(|index| colors.get(index).copied())
        .unwrap_or_else(|| slint::Color::from_rgb_u8(0, 0, 0))
}

fn set_role_color(colors: &mut [slint::Color], role: &str, value: slint::Color) {
    if let Some(index) = role_index(role) {
        if let Some(slot) = colors.get_mut(index) {
            *slot = value;
        }
    }
}

fn normalize_accessible(colors: &mut [slint::Color]) {
    let surfaces: Vec<slint::Color> = TEXT_SURFACES
        .iter()
        .map(|role| role_color(colors, role))
        .collect();
    for role in ["ink", "secondary_ink", "muted_ink", "caption_ink"] {
        let fitted = fit_foreground(role_color(colors, role), &surfaces, AA_HEADROOM);
        set_role_color(colors, role, fitted);
    }

    // Accent is also used as text/icon ink on window surfaces, not only as a
    // fill. Fit it before deriving the ink that sits on top of the fill.
    let accent_surfaces: Vec<slint::Color> = ACCENT_SURFACES
        .iter()
        .map(|role| role_color(colors, role))
        .collect();
    let accent = fit_foreground(role_color(colors, "accent"), &accent_surfaces, AA_HEADROOM);
    set_role_color(colors, "accent", accent);
    let accent_ink = fit_foreground(
        role_color(colors, "accent_ink"),
        std::slice::from_ref(&accent),
        AA_HEADROOM,
    );
    set_role_color(colors, "accent_ink", accent_ink);

    // The idle player wordmark is text on the recessed LCD gradient, not on
    // the main window surfaces. Fit it against both gradient endpoints so an
    // imported terminal palette cannot leave the wordmark unreadable.
    let lcd_surfaces = vec![
        role_color(colors, "lcd_top"),
        role_color(colors, "lcd_bottom"),
    ];
    set_role_color(
        colors,
        "lcd_wordmark",
        fit_foreground(
            role_color(colors, "lcd_wordmark"),
            &lcd_surfaces,
            AA_HEADROOM,
        ),
    );

    for (role, backgrounds) in [
        ("selection_ink", vec!["selection"]),
        ("status_ink", vec!["status"]),
        (
            "caution_ink",
            vec!["caution_background", "caution_hover", "caution_pressed"],
        ),
        ("success_ink", STATUS_SURFACES.to_vec()),
        ("danger_ink", STATUS_SURFACES.to_vec()),
        ("tooltip_ink", vec!["tooltip_background"]),
    ] {
        let resolved: Vec<slint::Color> = backgrounds
            .iter()
            .map(|background| role_color(colors, background))
            .collect();
        let fitted = fit_foreground(role_color(colors, role), &resolved, AA_HEADROOM);
        set_role_color(colors, role, fitted);
    }
}

/// Keep the original colour when it already passes. Otherwise mix toward
/// black or white — whichever needs the smaller move — until every paired
/// background clears the target ratio.
fn fit_foreground(
    foreground: slint::Color,
    backgrounds: &[slint::Color],
    min_ratio: f32,
) -> slint::Color {
    if backgrounds.is_empty() || passes_contrast(foreground, backgrounds, min_ratio) {
        return foreground;
    }
    let black = slint::Color::from_rgb_u8(0, 0, 0);
    let white = slint::Color::from_rgb_u8(255, 255, 255);
    let dark = fit_toward(foreground, black, backgrounds, min_ratio);
    let light = fit_toward(foreground, white, backgrounds, min_ratio);
    match (dark, light) {
        (Some((dark_amount, dark_colour)), Some((light_amount, light_colour))) => {
            if dark_amount <= light_amount {
                dark_colour
            } else {
                light_colour
            }
        }
        (Some((_, colour)), None) | (None, Some((_, colour))) => colour,
        (None, None) => foreground,
    }
}

fn fit_toward(
    foreground: slint::Color,
    target: slint::Color,
    backgrounds: &[slint::Color],
    min_ratio: f32,
) -> Option<(f32, slint::Color)> {
    let end = mix_color(foreground, target, 1.0);
    if !passes_contrast(end, backgrounds, min_ratio) {
        return None;
    }
    let mut low = 0.0f32;
    let mut high = 1.0f32;
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        let candidate = mix_color(foreground, target, mid);
        if passes_contrast(candidate, backgrounds, min_ratio) {
            high = mid;
        } else {
            low = mid;
        }
    }
    Some((high, mix_color(foreground, target, high)))
}

fn mix_color(from: slint::Color, to: slint::Color, amount: f32) -> slint::Color {
    let mix = |left: u8, right: u8| -> u8 {
        (left as f32 + (right as f32 - left as f32) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    slint::Color::from_rgb_u8(
        mix(from.red(), to.red()),
        mix(from.green(), to.green()),
        mix(from.blue(), to.blue()),
    )
}

fn passes_contrast(foreground: slint::Color, backgrounds: &[slint::Color], min_ratio: f32) -> bool {
    let foreground_luminance = relative_luminance(foreground);
    backgrounds.iter().all(|background| {
        contrast_from_luminance(foreground_luminance, relative_luminance(*background)) >= min_ratio
    })
}

fn relative_luminance(colour: slint::Color) -> f32 {
    let channel = |value: u8| {
        let value = value as f32 / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(colour.red())
        + 0.7152 * channel(colour.green())
        + 0.0722 * channel(colour.blue())
}

fn contrast_from_luminance(left: f32, right: f32) -> f32 {
    (left.max(right) + 0.05) / (left.min(right) + 0.05)
}

fn parse_color(value: &str) -> Option<slint::Color> {
    let digits = value.trim().trim_start_matches('#');
    let nibble = |index: usize| -> Option<u8> {
        let text = digits.get(index..index + 2)?;
        u8::from_str_radix(text, 16).ok()
    };
    match digits.len() {
        6 => Some(slint::Color::from_rgb_u8(
            nibble(0)?,
            nibble(2)?,
            nibble(4)?,
        )),
        8 => Some(slint::Color::from_argb_u8(
            nibble(6)?,
            nibble(0)?,
            nibble(2)?,
            nibble(4)?,
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_public_identifiers_are_stable() {
        assert_eq!(DEFAULT_NEW, "eternal-light");
        assert!(spec("eternal-dark").is_some());
        assert!(spec("catppuccin-mocha").is_some());
    }

    #[test]
    fn the_catalogue_contains_every_juna_theme() {
        assert_eq!(
            catalog()
                .iter()
                .filter(|theme| theme.id != "eternal-light"
                    && theme.id != "eternal-dark"
                    && theme.id != "millennium"
                    && theme.id != "gruvbox"
                    && theme.id != "solarized-light")
                .count(),
            60
        );
        assert!(catalog().iter().any(|theme| theme.id == "dracula"));
        assert!(catalog().iter().any(|theme| theme.id == "rose-pine-dawn"));
        assert!(catalog()
            .iter()
            .any(|theme| theme.id == "github-light-default"));
    }

    #[test]
    fn every_catalogue_entry_has_all_semantic_colours() {
        for theme in catalog() {
            assert_eq!(
                colors(theme).len(),
                COLOR_ROLES.len(),
                "{} must provide every role",
                theme.id
            );
        }
    }

    #[test]
    fn unknown_or_missing_names_fall_back_predictably() {
        assert_eq!(normalize("eternal-light"), "eternal-light");
        assert_eq!(normalize("eternal-dark"), "eternal-dark");
        assert_eq!(normalize("millennium"), "millennium");
        assert_eq!(normalize("catppuccin-mocha"), "catppuccin-mocha");
        assert_eq!(normalize("future-theme"), DEFAULT_NEW);
        assert_eq!(normalize(""), DEFAULT_NEW);
    }

    #[test]
    fn catalogue_themes_keep_semantic_text_contrast_at_or_above_aa() {
        let contrast = |left: slint::Color, right: slint::Color| {
            contrast_from_luminance(relative_luminance(left), relative_luminance(right))
        };
        let pairs = [
            ("ink", "canvas"),
            ("ink", "sidebar"),
            ("ink", "chrome"),
            ("ink", "chrome_top"),
            ("ink", "navigation"),
            ("ink", "stripe"),
            ("ink", "sidebar_selection"),
            ("ink", "player_bar_top"),
            ("ink", "player_bar_bottom"),
            ("secondary_ink", "canvas"),
            ("secondary_ink", "sidebar"),
            ("secondary_ink", "chrome_top"),
            ("secondary_ink", "sidebar_selection"),
            ("secondary_ink", "player_bar_top"),
            ("secondary_ink", "player_bar_bottom"),
            ("muted_ink", "canvas"),
            ("muted_ink", "sidebar"),
            ("muted_ink", "chrome_top"),
            ("muted_ink", "navigation"),
            ("muted_ink", "stripe"),
            ("muted_ink", "sidebar_selection"),
            ("muted_ink", "player_bar_top"),
            ("muted_ink", "player_bar_bottom"),
            ("caption_ink", "canvas"),
            ("caption_ink", "sidebar"),
            ("caption_ink", "chrome_top"),
            ("caption_ink", "sidebar_selection"),
            ("caption_ink", "player_bar_top"),
            ("caption_ink", "player_bar_bottom"),
            ("accent", "canvas"),
            ("accent", "sidebar"),
            ("accent", "chrome_top"),
            ("accent", "navigation"),
            ("accent", "player_bar_top"),
            ("accent_ink", "accent"),
            ("selection_ink", "selection"),
            ("status_ink", "status"),
            ("lcd_wordmark", "lcd_top"),
            ("lcd_wordmark", "lcd_bottom"),
            ("caution_ink", "caution_background"),
            ("caution_ink", "caution_hover"),
            ("caution_ink", "caution_pressed"),
            ("success_ink", "canvas"),
            ("success_ink", "sidebar"),
            ("success_ink", "chrome_top"),
            ("success_ink", "status"),
            ("danger_ink", "canvas"),
            ("danger_ink", "sidebar"),
            ("danger_ink", "chrome_top"),
            ("danger_ink", "status"),
            ("tooltip_ink", "tooltip_background"),
        ];
        for theme in catalog() {
            let colors = colors(theme);
            let color = |role: &str| {
                role_index(role)
                    .and_then(|index| colors.get(index).copied())
                    .unwrap_or_else(|| panic!("{} is missing {role}", theme.id))
            };
            for (foreground, background) in pairs {
                let ratio = contrast(color(foreground), color(background));
                assert!(
                    ratio >= AA_NORMAL,
                    "{}: {foreground} on {background} is {ratio:.2}:1",
                    theme.id
                );
            }
        }
    }

    #[test]
    fn core_slint_palettes_match_the_shared_catalogue() {
        let ui = include_str!("../ui/theme.slint");
        for (id, palette) in [
            ("eternal-light", "EternalLightPalette"),
            ("eternal-dark", "EternalDarkPalette"),
            ("millennium", "MillenniumPalette"),
            ("catppuccin-mocha", "CatppuccinMochaPalette"),
        ] {
            let header = format!("global {palette}");
            let start = ui
                .find(&header)
                .unwrap_or_else(|| panic!("{palette} missing from theme.slint"));
            let block = &ui[start..];
            let block = &block[..block.find("\n}").expect("palette block end")];
            let theme = spec(id).expect("core theme exists");
            for line in block.lines() {
                let Some(rest) = line.trim().strip_prefix("out property <color> ") else {
                    continue;
                };
                let Some((role, value)) = rest.split_once(':') else {
                    continue;
                };
                let role = role.trim().replace('-', "_");
                let Some(expected) = theme.colors.get(&role).and_then(|v| v.as_str()) else {
                    continue;
                };
                let actual = value.trim().trim_end_matches(';').to_ascii_lowercase();
                assert_eq!(
                    actual,
                    expected.to_ascii_lowercase(),
                    "{id}.{role} drifted between theme.slint and catalog.json"
                );
            }
        }
    }

    #[test]
    fn accessible_normalisation_keeps_palettes_that_already_pass() {
        let theme = spec("eternal-light").expect("core theme exists");
        let original = theme
            .colors
            .get("canvas")
            .and_then(|value| value.as_str())
            .and_then(parse_color)
            .expect("canvas colour");
        let resolved = colors(theme);
        assert_eq!(
            role_color(&resolved, "canvas"),
            original,
            "surface identity should not be rewritten by the ink pass"
        );
    }
}

#[cfg(test)]
mod ui_guard_tests {
    use std::path::Path;

    fn ui_source(name: &str) -> String {
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui").join(name))
            .unwrap_or_else(|error| panic!("could not read {name}: {error}"))
    }

    #[test]
    fn desktop_ui_has_no_text_below_ten_pixels() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
        for entry in std::fs::read_dir(&directory).expect("UI directory") {
            let path = entry.expect("UI file").path();
            if path.extension().and_then(|value| value.to_str()) != Some("slint") {
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let source = std::fs::read_to_string(&path).expect("UI source");
            for (index, line) in source.lines().enumerate() {
                let Some(position) = line.find("font-size:") else {
                    continue;
                };
                let value = line[position + "font-size:".len()..].trim_start();
                let digits: String = value.chars().take_while(char::is_ascii_digit).collect();
                if digits.is_empty() || !value[digits.len()..].starts_with("px") {
                    continue;
                }
                let size: u32 = digits.parse().unwrap_or(0);
                assert!(
                    size >= 10,
                    "{name}:{} uses a fixed {size}px font; 10px is the floor",
                    index + 1
                );
            }
        }
    }

    #[test]
    fn player_and_menu_targets_stay_comfortable_and_text_scaled() {
        let transport = ui_source("transport-button.slint");
        assert!(transport.contains("width: 64px;"));
        assert!(transport.contains("height: 32px;"));
        assert!(transport.matches("height: 32px;").count() >= 2);

        let context = ui_source("context-sheet.slint");
        assert!(context.contains(
            "height: entry.separator ? 9px : 32px + 12px * (Math.max(1.0, Tokens.text-scale) - 1.0);"
        ));
        assert!(context.contains("accessible-label: entry.title;"));
        assert!(context.contains("accessible-action-default =>"));

        let menu = ui_source("menu-bar.slint");
        assert!(menu.contains(
            "height: entry.separator ? 9px : 28px + 10px * (Math.max(1.0, Tokens.text-scale) - 1.0);"
        ));
        assert!(menu.contains("accessible-label: entry.title;"));
    }

    #[test]
    fn primary_surfaces_scale_with_the_system_text_size() {
        let theme = ui_source("theme.slint");
        assert!(theme.contains("in-out property <float> text-scale: 1.0;"));
        assert!(
            theme.contains("row-height: 28px + 12px * (Math.max(1.0, Tokens.text-scale) - 1.0);")
        );
        assert!(theme.contains(
            "table-header-height: 28px + 10px * (Math.max(1.0, Tokens.text-scale) - 1.0);"
        ));

        for file in [
            "app-window.slint",
            "menu-bar.slint",
            "context-sheet.slint",
            "source-list.slint",
            "column-browser.slint",
            "group-browser.slint",
            "album-grid.slint",
            "playlist-hero.slint",
            "library-view-bar.slint",
        ] {
            assert!(
                ui_source(file).contains("Tokens.text-scale"),
                "{file} must follow the shared text-scale token"
            );
        }
    }

    #[test]
    fn instrument_sans_is_the_default_interface_family() {
        let theme = ui_source("theme.slint");
        assert!(theme.contains("out property <string> font-family: \"Instrument Sans\";"));
        assert!(theme.contains("out property <string> display-family: \"Instrument Sans\";"));
        let about = ui_source("about.slint");
        assert!(about.contains("in property <string> interface-font: \"Instrument Sans\";"));
        assert!(about.contains("../assets/fonts/InstrumentSans-Regular.ttf"));
    }

    #[test]
    fn desktop_connect_status_follows_text_scale() {
        let app = ui_source("app-window.slint");
        assert!(app.contains("width: 112px + 44px * (Math.max(1.0, Tokens.text-scale) - 1.0);"));
        assert!(app.contains("height: 28px + 8px * (Math.max(1.0, Tokens.text-scale) - 1.0);"));
    }

    #[test]
    fn context_and_menu_rows_expose_default_actions() {
        for (file, expected) in [
            ("context-sheet.slint", "accessible-label: entry.title;"),
            ("menu-bar.slint", "accessible-label: entry.title;"),
        ] {
            let source = ui_source(file);
            assert!(source.contains(expected), "{file} lost its row label");
            assert!(
                source.matches("accessible-action-default").count() >= 1,
                "{file} lost its row default action"
            );
        }
    }
}
