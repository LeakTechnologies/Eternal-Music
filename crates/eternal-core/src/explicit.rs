//! Rules-based explicit-content detection.
//!
//! This is intentionally local and explainable. It never overwrites a trusted
//! manual/source metadata value; callers should only use suggestions when the
//! current explicit status is unknown or when presenting a review hint.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplicitStatus {
    Unknown,
    Explicit,
    Clean,
    SuggestedExplicit,
    SuggestedClean,
    NeedsReview,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplicitEvidence {
    pub source: &'static str,
    pub rule: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplicitSuggestion {
    pub status: ExplicitStatus,
    pub confidence: &'static str,
    pub evidence: Vec<ExplicitEvidence>,
}

impl ExplicitSuggestion {
    pub fn unknown() -> Self {
        Self {
            status: ExplicitStatus::Unknown,
            confidence: "none",
            evidence: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ExplicitSignals<'a> {
    pub title: Option<&'a str>,
    pub album: Option<&'a str>,
    pub version: Option<&'a str>,
    pub lyrics: Option<&'a str>,
    pub metadata_explicit: Option<bool>,
}

/// Detect explicit/clean markers using trusted metadata and conservative rules.
pub fn detect_explicit(signals: ExplicitSignals<'_>) -> ExplicitSuggestion {
    if let Some(value) = signals.metadata_explicit {
        return ExplicitSuggestion {
            status: if value {
                ExplicitStatus::Explicit
            } else {
                ExplicitStatus::Clean
            },
            confidence: "trusted",
            evidence: vec![ExplicitEvidence {
                source: "metadata",
                rule: "metadata_explicit_flag",
                detail: value.to_string(),
            }],
        };
    }

    let mut evidence = Vec::new();
    let fields: [(&str, Option<&str>); 3] = [
        ("title", signals.title),
        ("album", signals.album),
        ("version", signals.version),
    ];

    let mut has_clean_marker = false;
    let mut has_explicit_marker = false;
    for (source, value) in fields {
        let Some(value) = value else { continue };
        let norm = normalize(value);
        if has_clean_phrase(&norm) {
            has_clean_marker = true;
            evidence.push(ExplicitEvidence {
                source,
                rule: "clean_version_marker",
                detail: value.to_owned(),
            });
        }
        if has_explicit_phrase(&norm) {
            has_explicit_marker = true;
            evidence.push(ExplicitEvidence {
                source,
                rule: "explicit_version_marker",
                detail: value.to_owned(),
            });
        }
    }

    if has_explicit_marker && !has_clean_marker {
        return ExplicitSuggestion {
            status: ExplicitStatus::SuggestedExplicit,
            confidence: "high",
            evidence,
        };
    }
    if has_clean_marker && !has_explicit_marker {
        return ExplicitSuggestion {
            status: ExplicitStatus::SuggestedClean,
            confidence: "high",
            evidence,
        };
    }

    if let Some(lyrics) = signals.lyrics {
        let tokens = tokenize(lyrics);
        let mut hard_hits = Vec::new();
        for token in &tokens {
            if is_hard_explicit_token(token) && !hard_hits.iter().any(|t| t == token) {
                hard_hits.push(token.clone());
            }
        }
        for phrase in HARD_EXPLICIT_PHRASES {
            let needle = normalize_phrase(phrase);
            let hay = normalize(lyrics);
            if contains_phrase(&hay, &needle) && !hard_hits.iter().any(|t| t == phrase) {
                hard_hits.push((*phrase).to_owned());
            }
        }
        if !hard_hits.is_empty() {
            for hit in hard_hits.into_iter().take(5) {
                evidence.push(ExplicitEvidence {
                    source: "lyrics",
                    rule: "hard_explicit_term",
                    detail: hit,
                });
            }
            return ExplicitSuggestion {
                status: ExplicitStatus::SuggestedExplicit,
                confidence: "high",
                evidence,
            };
        }
    }

    if !evidence.is_empty() {
        return ExplicitSuggestion {
            status: ExplicitStatus::NeedsReview,
            confidence: "low",
            evidence,
        };
    }

    ExplicitSuggestion::unknown()
}

fn normalize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in input.chars() {
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() || c == '\'' {
            out.push(c);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_owned()
}

fn normalize_phrase(input: &str) -> String {
    normalize(input)
}

fn tokenize(input: &str) -> Vec<String> {
    normalize(input)
        .split_whitespace()
        .map(|s| s.to_owned())
        .collect()
}

fn contains_phrase(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let padded_hay = format!(" {} ", haystack);
    let padded_needle = format!(" {} ", needle);
    padded_hay.contains(&padded_needle)
}

fn has_clean_phrase(norm: &str) -> bool {
    [
        "clean version",
        "clean edit",
        "radio edit",
        "edited version",
        "clean",
    ]
    .iter()
    .any(|p| contains_phrase(norm, &normalize_phrase(p)))
}

fn has_explicit_phrase(norm: &str) -> bool {
    ["explicit version", "explicit", "parental advisory"]
        .iter()
        .any(|p| contains_phrase(norm, &normalize_phrase(p)))
}

fn is_hard_explicit_token(token: &str) -> bool {
    HARD_EXPLICIT_TOKENS.iter().any(|t| *t == token)
}

// Minimal starter list; expand with reviewed, versioned rule packs.
const HARD_EXPLICIT_TOKENS: &[&str] = &[
    "fuck",
    "fucking",
    "fucked",
    "motherfucker",
    "motherfuckin",
    "motherfucking",
    "nigga",
    "niggas",
    "shit",
    "bitch",
    "bitches",
    "cunt",
    "asshole",
    "goddamn",
    "goddamned",
];

const HARD_EXPLICIT_PHRASES: &[&str] = &["fuck da police", "nigga wit a gun"];

/// Trusted manual title+artist markers (provisional; version-specific cases should move to provenance-backed metadata).
pub fn known_explicit_title_artist(title: &str, artist: &str) -> bool {
    let t = title.trim().to_lowercase();
    let a = artist.trim().to_lowercase();
    let key = format!("{t}\t{a}");
    matches!(
        key.as_str(),
        "gnarly\tkatseye"
            | "pinky up\tkatseye"
            | "unloveu\tkatseye"
            | "iconic by mistake\tkatseye"
            | "iconic by mistake\tle sserafim"
            | "iconic by mistake\tillit"
            | "saki\tle sserafim"
            | "saki (feat. aliyah's interlude)\tle sserafim"
            | "spaghetti\tle sserafim"
            | "spaghetti (feat. j-hope)\tle sserafim"
            | "no celestial\tle sserafim"
            | "extral\tjennie"
            | "kamaz\tdj blyatman"
            | "frequency\tdemi lovato"
            | "confetti\tdemi lovato"
            | "confetti.\tdemi lovato"
            | "forever young\tblackpink"
            | "forever young (japanese ver.)\tblackpink"
            | "see u later\tblackpink"
            | "see u later (japanese ver.)\tblackpink"
            | "ddu-du ddu-du (japanese ver.)\tblackpink"
            | "kill this love (japanese ver.)\tblackpink"
            | "how you like that\tblackpink"
            | "how you like that (japanese ver.)\tblackpink"
            | "pretty savage\tblackpink"
            | "pretty savage (japanese ver.)\tblackpink"
            | "typa girl\tblackpink"
            | "tally\tblackpink"
            | "hard to love\tblackpink"
            | "born again\tlisa"
            | "rockstar\tlisa"
            | "new woman\tlisa"
            | "fxck up the world\tlisa"
            | "rapunzel\tlisa"
            | "when i'm with you\tlisa"
            | "lifestyle\tlisa"
            | "fxck up the world (vixi solo version)\tlisa"
            | "rapunzel (kiki solo version)\tlisa"
            | "lalisa\tlisa"
            | "money\tlisa"
            | "like jennie\tjennie"
            | "start a war\tjennie"
            | "handlebars\tjennie"
            | "with the ie (way up)\tjennie"
            | "mantra\tjennie"
            | "love hangover\tjennie"
            | "zen\tjennie"
            | "damn right\tjennie"
            | "f.t.s.\tjennie"
            | "filter\tjennie"
            | "starlight\tjennie"
            | "less than a lover\tjennie"
            | "idgaf\tdua lipa"
            | "blow your mind (mwah)\tdua lipa"
            | "blow your mind (mwah) (acoustic)\tdua lipa"
            | "blow your mind (mwah) (acapella)\tdua lipa"
            | "pretty please\tdua lipa"
            | "good in bed\tdua lipa"
            | "these walls\tdua lipa"
            | "not my problem\tdua lipa"
            | "sweetest pie\tdua lipa"
            | "sweetest pie\tmegan thee stallion"
            | "potion\tdua lipa"
            | "potion\tcalvin harris"
            | "demeanor\tpop smoke"
            | "talk talk (remix)\tcharli xcx"
            | "nice to meet ya\tinji"
            | "nice to meet ya (feat. flyana boss)\tinji"
            | "pepsi cola\tinji"
            | "sexy 4ever\tinji"
            | "sexy 4ever (feat. nile rodgers)\tinji"
            | "rot\tinji"
            | "untz untz\tinji"
            | "u won't!\tinji"
            | "i wanna feel it all\tinji"
            | "bright ideas\tinji"
            | "hardcore\tbuzsquez"
            | "the house\tr?is?n murphy"
            | "the house\troisin murphy"
            | "dirty work (feat. flo milli)\taespa"
            | "ddi ro ri\tmeovv"
            | "seafood diet\tno na"
            | "island girl\tno na"
            | "rollerblade\tno na"
            | "work\tno na"
            | "shit mirror\tnine inch nails"
            | "play the goddamned part\tnine inch nails"
            | "all time low\tnine inch nails"
            | "something i can never have\tnine inch nails"
            | "the only time\tnine inch nails"
            | "march of the pigs\tnine inch nails"
            | "closer\tnine inch nails"
            | "ruiner\tnine inch nails"
            | "i do not want this\tnine inch nails"
            | "big man with a gun\tnine inch nails"
            | "eraser\tnine inch nails"
            | "reptile\tnine inch nails"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_explicit_wins() {
        let s = detect_explicit(ExplicitSignals {
            metadata_explicit: Some(true),
            title: Some("Anything (Clean)"),
            ..Default::default()
        });
        assert_eq!(s.status, ExplicitStatus::Explicit);
        assert_eq!(s.confidence, "trusted");
    }

    #[test]
    fn clean_marker_is_detected() {
        let s = detect_explicit(ExplicitSignals {
            title: Some("Song (Radio Edit)"),
            ..Default::default()
        });
        assert_eq!(s.status, ExplicitStatus::SuggestedClean);
    }

    #[test]
    fn explicit_lyrics_term_is_detected() {
        let s = detect_explicit(ExplicitSignals {
            lyrics: Some("I got a nigga wit a gun in my hand"),
            ..Default::default()
        });
        assert_eq!(s.status, ExplicitStatus::SuggestedExplicit);
        assert!(s.evidence.iter().any(|e| e.source == "lyrics"));
    }

    #[test]
    fn no_signal_is_unknown() {
        let s = detect_explicit(ExplicitSignals::default());
        assert_eq!(s.status, ExplicitStatus::Unknown);
    }

    #[test]
    fn clean_title_variant_is_not_marked_explicit_by_name_alone() {
        // Version wording can be evidence when explicitly clean/explicit; a title
        // difference by itself is not proof.
        let s = detect_explicit(ExplicitSignals {
            title: Some("Express Yourself"),
            album: Some("Straight Outta Compton"),
            ..Default::default()
        });
        assert_eq!(s.status, ExplicitStatus::Unknown);
    }

    #[test]
    fn explicit_marker_in_version_is_detected() {
        let s = detect_explicit(ExplicitSignals {
            title: Some("Track 1"),
            version: Some("Explicit Version"),
            ..Default::default()
        });
        assert_eq!(s.status, ExplicitStatus::SuggestedExplicit);
    }
}
