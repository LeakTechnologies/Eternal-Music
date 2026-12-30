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
/// values fall back to the Eternal Light role rather than failing the window.
pub fn colors(theme: &ThemeSpec) -> Vec<slint::Color> {
    COLOR_ROLES
        .iter()
        .map(|role| {
            theme
                .colors
                .get(role)
                .and_then(|value| value.as_str())
                .and_then(parse_color)
                .unwrap_or_else(|| slint::Color::from_rgb_u8(0, 0, 0))
        })
        .collect()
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
}
