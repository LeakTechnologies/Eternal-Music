//! Lyrics documents and local LRC parsing.
//!
//! This module deliberately has no provider client. Local embedded/sidecar
//! lyrics and provider replies are normalized into the same document so the
//! desktop, phone and TV can use one timing model. The lyric text remains a
//! private local asset; this type does not imply a redistribution licence.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One performer declared by a Lyricsfile vocalist entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsPerformer {
    pub id: String,
    pub name: String,
    /// `person`, `group` or `other`.
    #[serde(default, alias = "type")]
    pub kind: String,
    /// Optional group performer id for a member of a multi-group song.
    #[serde(default, alias = "group", skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
}

/// One timed lyric word. Performer ids override the containing line when set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsWord {
    pub start_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub performer_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsLine {
    pub start_ms: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<LyricsWord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub performer_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

/// A private lyrics document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsDocument {
    /// `local-lrc`, `lrclib` or `manual`.
    pub source: String,
    pub synced: bool,
    pub instrumental: bool,
    pub plain: String,
    pub lines: Vec<LyricsLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub performers: Vec<LyricsPerformer>,
    #[serde(default)]
    pub offset_ms: i64,
    #[serde(default)]
    pub provider_id: Option<i64>,
    #[serde(default)]
    pub attribution: String,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

impl LyricsDocument {
    pub fn is_empty(&self) -> bool {
        self.instrumental || (self.plain.trim().is_empty() && self.lines.is_empty())
    }
}

/// A private performer overlay for one provider lyric document.
///
/// It deliberately carries no lyric text or colours. Line and word indices
/// attach attribution to the provider document; the provider remains the text
/// and timing source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsCoding {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub provider_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// Provenance of the annotation (`manual`, `colorcodedlyrics`, `anri`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Rights state for this private annotation (`user-created`,
    /// `private-reference`, `permission`, `licensed`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights: Option<String>,
    /// Human-readable attribution for a licensed or permitted source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
    /// Date the annotation was retrieved or reviewed (`YYYY-MM-DD`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrieved_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub performers: Vec<LyricsPerformer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<LyricsCodingLine>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsCodingLine {
    pub index: usize,
    /// A private correction for the displayed text at this line. The provider
    /// timing and all performer assignments remain intact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub performer_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<LyricsCodingWord>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsCodingWord {
    pub index: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub performer_ids: Vec<String>,
}

/// Apply a performer overlay to a provider document.
///
/// The provider id, line count and all line/word indices are checked before
/// any mutation. A mismatched reference or a stale index is rejected rather
/// than attaching attribution to the wrong lyric.
pub fn apply_lyrics_coding(
    document: &mut LyricsDocument,
    coding: &LyricsCoding,
) -> anyhow::Result<()> {
    if let Some(provider_id) = coding.provider_id {
        if document.provider_id != Some(provider_id) {
            anyhow::bail!(
                "lyrics coding references provider id {provider_id}, but the document is {:?}",
                document.provider_id
            );
        }
    }
    if let Some(line_count) = coding.line_count {
        if document.lines.len() != line_count {
            anyhow::bail!(
                "lyrics coding expects {line_count} lines, but the document has {}",
                document.lines.len()
            );
        }
    }

    for performer in &coding.performers {
        if let Some(existing) = document
            .performers
            .iter_mut()
            .find(|existing| existing.id == performer.id)
        {
            existing.name = performer.name.clone();
            existing.kind = performer.kind.clone();
            existing.group_id = performer.group_id.clone();
        } else {
            document.performers.push(performer.clone());
        }
    }

    let mut seen_lines = std::collections::HashSet::new();
    let mut text_changed = false;
    for entry in &coding.lines {
        if !seen_lines.insert(entry.index) {
            anyhow::bail!("lyrics coding repeats line index {}", entry.index);
        }
        let line = document
            .lines
            .get_mut(entry.index)
            .ok_or_else(|| anyhow::anyhow!("lyrics coding line {} is out of range", entry.index))?;
        if let Some(text) = &entry.text {
            line.text = text.clone();
            // Old word texts cannot describe the replacement.
            line.words.clear();
            text_changed = true;
        }
        line.performer_ids = entry.performer_ids.clone();
        line.role = entry.role.clone();

        let mut seen_words = std::collections::HashSet::new();
        for word_entry in &entry.words {
            if !seen_words.insert(word_entry.index) {
                anyhow::bail!(
                    "lyrics coding repeats word index {} on line {}",
                    word_entry.index,
                    entry.index
                );
            }
            let word = line.words.get_mut(word_entry.index).ok_or_else(|| {
                anyhow::anyhow!(
                    "lyrics coding word {} is out of range on line {}",
                    word_entry.index,
                    entry.index
                )
            })?;
            word.performer_ids = word_entry.performer_ids.clone();
        }
    }
    if text_changed {
        document.plain = document
            .lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
    }
    Ok(())
}

/// Parse LRC text. Metadata tags are ignored; an `[offset:...]` tag is applied
/// to every timestamp. If the file contains no timestamps it becomes a plain
/// document rather than a broken synchronized one.
pub fn parse_lrc(source: &str, attribution: &str, text: &str) -> LyricsDocument {
    let mut timed: Vec<LyricsLine> = Vec::new();
    let mut plain_lines: Vec<String> = Vec::new();
    let mut offset_ms: i64 = 0;

    for raw in text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
    {
        let mut rest = raw.trim();
        let mut timestamps: Vec<u64> = Vec::new();
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else {
                break;
            };
            let tag = &stripped[..end];
            if let Some(stamp) = parse_timestamp(tag) {
                timestamps.push(stamp);
            } else if let Some(value) = tag.strip_prefix("offset:") {
                offset_ms = value.trim().parse::<i64>().unwrap_or(0);
            }
            rest = stripped[end + 1..].trim_start();
        }
        let line = rest.trim();
        if line.is_empty() {
            continue;
        }
        if timestamps.is_empty() {
            plain_lines.push(line.to_owned());
        } else {
            for start in timestamps {
                timed.push(LyricsLine {
                    start_ms: start,
                    text: line.to_owned(),
                    ..LyricsLine::default()
                });
            }
        }
    }

    if timed.is_empty() {
        return LyricsDocument {
            source: source.to_owned(),
            plain: plain_lines.join("\n").trim().to_owned(),
            attribution: attribution.to_owned(),
            offset_ms,
            ..LyricsDocument::default()
        };
    }

    for line in &mut timed {
        let adjusted = line.start_ms as i64 + offset_ms;
        line.start_ms = adjusted.max(0) as u64;
    }
    timed.sort_by_key(|line| line.start_ms);
    let plain = timed
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    LyricsDocument {
        source: source.to_owned(),
        synced: true,
        plain,
        lines: timed,
        offset_ms,
        attribution: attribution.to_owned(),
        ..LyricsDocument::default()
    }
}

/// Parse the word-timed subset of LRCLIB's Lyricsfile YAML.
///
/// The provider uses a stable shape for `lines`/`words`; the metadata and plain
/// blocks are ignored because the line list carries the renderable timing. A
/// malformed document is rejected so the caller can fall back to line LRC.
pub fn parse_lyricsfile(source: &str, attribution: &str, text: &str) -> Option<LyricsDocument> {
    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        metadata: Option<FileMetadata>,
        #[serde(default)]
        lines: Vec<FileLine>,
        #[serde(default)]
        plain: Option<String>,
    }
    #[derive(Deserialize)]
    struct FileMetadata {
        #[serde(default)]
        vocalists: Option<Vec<FileVocalist>>,
    }
    #[derive(Deserialize)]
    struct FileVocalist {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default, rename = "type")]
        kind: Option<String>,
        #[serde(default, alias = "group_id")]
        group: Option<String>,
    }
    #[derive(Deserialize)]
    struct FileLine {
        #[serde(default)]
        text: String,
        #[serde(default)]
        start_ms: u64,
        #[serde(default)]
        end_ms: Option<u64>,
        #[serde(default)]
        words: Vec<FileWord>,
        #[serde(default)]
        vocalist: Option<FileVocalistRef>,
        #[serde(default)]
        role: Option<String>,
    }
    #[derive(Deserialize)]
    struct FileWord {
        #[serde(default)]
        text: String,
        #[serde(default)]
        start_ms: u64,
        #[serde(default)]
        end_ms: Option<u64>,
        #[serde(default)]
        vocalist: Option<FileVocalistRef>,
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum FileVocalistRef {
        One(String),
        Many(Vec<String>),
    }

    impl FileVocalistRef {
        fn ids(&self) -> Vec<String> {
            match self {
                Self::One(id) => vec![id.clone()],
                Self::Many(ids) => ids.clone(),
            }
        }
    }

    let file: File = serde_yaml::from_str(text).ok()?;
    let plain_fallback = file.plain.unwrap_or_default();
    let mut performers = Vec::new();
    if let Some(vocalists) = file.metadata.and_then(|metadata| metadata.vocalists) {
        for vocalist in vocalists {
            add_performer(
                &mut performers,
                &vocalist.id,
                &vocalist.name,
                vocalist.kind.as_deref(),
                vocalist.group.as_deref(),
            );
        }
    }

    let mut lines = Vec::new();
    for line in file.lines {
        if line.text.trim().is_empty() && line.words.is_empty() {
            continue;
        }
        let performer_ids = line
            .vocalist
            .as_ref()
            .map(|vocalist| resolve_performer_ids(vocalist.ids(), &mut performers))
            .unwrap_or_default();
        let mut words = Vec::new();
        for word in line.words {
            if word.text.is_empty() {
                continue;
            }
            let word_performer_ids = word
                .vocalist
                .as_ref()
                .map(|vocalist| resolve_performer_ids(vocalist.ids(), &mut performers))
                .unwrap_or_default();
            words.push(LyricsWord {
                start_ms: word.start_ms,
                end_ms: word.end_ms.or(line.end_ms),
                text: word.text,
                performer_ids: word_performer_ids,
            });
        }
        lines.push(LyricsLine {
            start_ms: line.start_ms,
            text: line.text,
            words,
            performer_ids,
            role: line.role,
        });
    }
    if lines.is_empty() {
        return (!plain_fallback.trim().is_empty())
            .then(|| plain_document(source, attribution, &plain_fallback));
    }
    lines.sort_by_key(|line| line.start_ms);
    let plain = lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    Some(LyricsDocument {
        source: source.to_owned(),
        synced: true,
        plain,
        lines,
        performers,
        offset_ms: 0,
        attribution: attribution.to_owned(),
        ..LyricsDocument::default()
    })
}

fn add_performer(
    performers: &mut Vec<LyricsPerformer>,
    id: &str,
    name: &str,
    kind: Option<&str>,
    group_id: Option<&str>,
) {
    let id = id.trim();
    if id.is_empty() || performers.iter().any(|performer| performer.id == id) {
        return;
    }
    performers.push(LyricsPerformer {
        id: id.to_owned(),
        name: if name.trim().is_empty() {
            id.to_owned()
        } else {
            name.trim().to_owned()
        },
        kind: kind
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("person")
            .to_owned(),
        group_id: group_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
    });
}

fn resolve_performer_ids(ids: Vec<String>, performers: &mut Vec<LyricsPerformer>) -> Vec<String> {
    let mut resolved = Vec::new();
    for id in ids {
        let id = id.trim();
        if id.is_empty() || resolved.iter().any(|existing| existing == id) {
            continue;
        }
        add_performer(performers, id, id, None, None);
        resolved.push(id.to_owned());
    }
    resolved
}

/// Build a plain document from a provider or manual text value.
pub fn plain_document(source: &str, attribution: &str, text: &str) -> LyricsDocument {
    LyricsDocument {
        source: source.to_owned(),
        plain: text.trim().to_owned(),
        attribution: attribution.to_owned(),
        ..LyricsDocument::default()
    }
}

/// Read a private performer overlay from a YAML file.
pub fn read_lyrics_coding(path: &Path) -> anyhow::Result<LyricsCoding> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| anyhow::anyhow!("reading {}: {error}", path.display()))?;
    serde_yaml::from_str(&text)
        .map_err(|error| anyhow::anyhow!("parsing {}: {error}", path.display()))
}

/// Find a private `.lyrics.coding.yaml` overlay next to an audio file.
pub fn coding_for(audio_path: &Path) -> Option<PathBuf> {
    let stem = audio_path.file_stem()?.to_str()?;
    let parent = audio_path.parent()?;
    for name in [
        format!("{stem}.lyrics.coding.yaml"),
        format!("{stem}.lyricsfile.coding.yaml"),
    ] {
        let candidate = parent.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Find a full local Lyricsfile next to an audio file. This is the format for
/// user-authored timing, translations and performer attribution; unlike a
/// coding overlay, it does not require a provider document to exist first.
pub fn lyricsfile_for(audio_path: &Path) -> Option<PathBuf> {
    let stem = audio_path.file_stem()?.to_str()?;
    let parent = audio_path.parent()?;
    for name in [
        format!("{stem}.lyricsfile.yaml"),
        format!("{stem}.lyricsfile.yml"),
        format!("{stem}.lyrics.yaml"),
        format!("{stem}.lyrics.yml"),
        format!("{stem}.lyricsfile"),
    ] {
        let candidate = parent.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Find a sidecar lyric file next to an audio file. `.lrc` is preferred over
/// `.txt`; matching is case-insensitive so a Windows export and a Linux copy
/// behave the same.
pub fn sidecar_for(audio_path: &Path) -> Option<PathBuf> {
    let stem = audio_path.file_stem()?.to_str()?;
    let parent = audio_path.parent()?;
    let mut lrc = None;
    let mut txt = None;
    let entries = std::fs::read_dir(parent).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name_stem) = path.file_stem().and_then(|value| value.to_str()) else {
            continue;
        };
        if !name_stem.eq_ignore_ascii_case(stem) {
            continue;
        }
        let Some(ext) = path.extension().and_then(|value| value.to_str()) else {
            continue;
        };
        if ext.eq_ignore_ascii_case("lrc") {
            lrc = Some(path);
        } else if ext.eq_ignore_ascii_case("txt") {
            txt = Some(path);
        }
    }
    lrc.or(txt)
}

fn parse_timestamp(value: &str) -> Option<u64> {
    let parts: Vec<&str> = value.trim().split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [minutes, seconds] => (0, minutes.parse::<u64>().ok()?, *seconds),
        [hours, minutes, seconds] => (
            hours.parse::<u64>().ok()?,
            minutes.parse::<u64>().ok()?,
            *seconds,
        ),
        _ => return None,
    };
    let seconds = seconds.replace(',', ".");
    let (whole, fraction) = seconds.split_once('.').unwrap_or((&seconds, ""));
    let whole = whole.parse::<u64>().ok()?;
    let mut millis = 0u64;
    for (index, character) in fraction.chars().take(3).enumerate() {
        let digit = character.to_digit(10)? as u64;
        millis += digit * 10u64.pow(2 - index as u32);
    }
    Some(((hours * 60 + minutes) * 60 + whole) * 1000 + millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyricsfile_preserves_word_timing() {
        let source = r#"version: '1.0'
metadata:
  title: Example
lines:
- text: Stay until the morning
  start_ms: 4200
  end_ms: 6800
  words:
  - text: 'Stay '
    start_ms: 4200
    end_ms: 4800
  - text: 'until '
    start_ms: 4800
    end_ms: 5400
  - text: 'the '
    start_ms: 5400
    end_ms: 5750
  - text: morning
    start_ms: 5750
    end_ms: 6800
plain: |
  Stay until the morning
"#;
        let document = parse_lyricsfile("lrclib", "LRCLIB", source).expect("valid lyricsfile");
        assert_eq!(document.lines.len(), 1);
        assert_eq!(document.lines[0].start_ms, 4200);
        assert_eq!(document.lines[0].words.len(), 4);
        assert_eq!(document.lines[0].words[0].text, "Stay ");
        assert_eq!(document.lines[0].words[0].end_ms, Some(4800));
        assert_eq!(document.lines[0].words[3].start_ms, 5750);
    }

    #[test]
    fn lyrics_coding_applies_groups_lines_and_word_overrides() {
        let mut document = LyricsDocument {
            source: "lrclib".to_owned(),
            provider_id: Some(35963928),
            synced: true,
            lines: vec![LyricsLine {
                start_ms: 1000,
                text: "Synthetic line".to_owned(),
                words: vec![
                    LyricsWord {
                        start_ms: 1000,
                        text: "Synthetic ".to_owned(),
                        ..LyricsWord::default()
                    },
                    LyricsWord {
                        start_ms: 1500,
                        text: "line".to_owned(),
                        ..LyricsWord::default()
                    },
                ],
                ..LyricsLine::default()
            }],
            ..LyricsDocument::default()
        };
        let coding = LyricsCoding {
            version: "1".to_owned(),
            provider: "lrclib".to_owned(),
            provider_id: Some(35963928),
            line_count: Some(1),
            performers: vec![
                LyricsPerformer {
                    id: "group".to_owned(),
                    name: "Group".to_owned(),
                    kind: "group".to_owned(),
                    group_id: None,
                },
                LyricsPerformer {
                    id: "a".to_owned(),
                    name: "Member A".to_owned(),
                    kind: "person".to_owned(),
                    group_id: Some("group".to_owned()),
                },
                LyricsPerformer {
                    id: "b".to_owned(),
                    name: "Member B".to_owned(),
                    kind: "person".to_owned(),
                    group_id: Some("group".to_owned()),
                },
            ],
            lines: vec![LyricsCodingLine {
                index: 0,
                text: None,
                performer_ids: vec!["a".to_owned(), "b".to_owned()],
                role: Some("lead".to_owned()),
                words: vec![LyricsCodingWord {
                    index: 0,
                    performer_ids: vec!["a".to_owned()],
                }],
            }],
            ..LyricsCoding::default()
        };
        apply_lyrics_coding(&mut document, &coding).unwrap();
        assert_eq!(document.performers.len(), 3);
        assert_eq!(document.lines[0].performer_ids, vec!["a", "b"]);
        assert_eq!(document.lines[0].role.as_deref(), Some("lead"));
        assert_eq!(document.lines[0].words[0].performer_ids, vec!["a"]);
        assert!(document.lines[0].words[1].performer_ids.is_empty());
    }

    #[test]
    fn coding_overlay_accepts_type_and_group_aliases() {
        let coding: LyricsCoding = serde_yaml::from_str(
            "performers:\n\
             - { id: group, name: Group, type: group }\n\
             - { id: member, name: Member, group: group }\n\
             lines: []\n",
        )
        .unwrap();
        assert_eq!(coding.performers[0].kind, "group");
        assert_eq!(coding.performers[1].group_id.as_deref(), Some("group"));
    }

    #[test]
    fn coding_overlay_keeps_private_source_and_rights_metadata() {
        let coding: LyricsCoding = serde_yaml::from_str(
            "source: anri\nrights: private-reference\nattribution: Anri\nretrieved_at: 2026-11-20\nlines: []\n",
        )
        .unwrap();
        assert_eq!(coding.source.as_deref(), Some("anri"));
        assert_eq!(coding.rights.as_deref(), Some("private-reference"));
        assert_eq!(coding.attribution.as_deref(), Some("Anri"));
        assert_eq!(coding.retrieved_at.as_deref(), Some("2026-11-20"));
    }

    #[test]
    fn lyrics_coding_can_correct_a_private_alternate_version_line() {
        let mut document = LyricsDocument {
            provider_id: Some(7),
            synced: true,
            plain: "Provider line".to_owned(),
            lines: vec![LyricsLine {
                text: "Provider line".to_owned(),
                words: vec![LyricsWord {
                    text: "Provider line".to_owned(),
                    ..LyricsWord::default()
                }],
                ..LyricsLine::default()
            }],
            ..LyricsDocument::default()
        };
        let coding = LyricsCoding {
            provider_id: Some(7),
            line_count: Some(1),
            lines: vec![LyricsCodingLine {
                index: 0,
                text: Some("Local alternate line".to_owned()),
                ..LyricsCodingLine::default()
            }],
            ..LyricsCoding::default()
        };
        apply_lyrics_coding(&mut document, &coding).unwrap();
        assert_eq!(document.lines[0].text, "Local alternate line");
        assert!(document.lines[0].words.is_empty());
        assert_eq!(document.plain, "Local alternate line");
    }

    #[test]
    fn lyrics_coding_rejects_a_stale_provider_or_line_range() {
        let mut document = LyricsDocument {
            provider_id: Some(1),
            lines: vec![LyricsLine::default()],
            ..LyricsDocument::default()
        };
        let wrong_provider = LyricsCoding {
            provider_id: Some(2),
            ..LyricsCoding::default()
        };
        assert!(apply_lyrics_coding(&mut document, &wrong_provider).is_err());

        let wrong_line = LyricsCoding {
            lines: vec![LyricsCodingLine {
                index: 3,
                ..LyricsCodingLine::default()
            }],
            ..LyricsCoding::default()
        };
        assert!(apply_lyrics_coding(&mut document, &wrong_line).is_err());
    }

    #[test]
    fn lyricsfile_plain_only_becomes_plain_document() {
        let source = r#"version: '1.0'
metadata:
  title: Example
  artist: Example Artist
plain: |
  First line
  Second line
"#;
        let document = parse_lyricsfile("lrclib", "LRCLIB", source).expect("plain lyricsfile");
        assert!(!document.synced);
        assert!(document.lines.is_empty());
        assert_eq!(document.plain, "First line\nSecond line");
    }

    #[test]
    fn lyricsfile_line_timing_without_words_is_kept() {
        let source = r#"version: '1.0'
metadata:
  title: Example
  artist: Example Artist
lines:
- text: A line without word timing
  start_ms: 1200
"#;
        let document = parse_lyricsfile("lrclib", "LRCLIB", source).expect("line lyricsfile");
        assert!(document.synced);
        assert_eq!(document.lines.len(), 1);
        assert_eq!(document.lines[0].start_ms, 1200);
        assert!(document.lines[0].words.is_empty());
    }

    #[test]
    fn lyricsfile_maps_vocalists_to_lines_and_words() {
        let source = r#"version: '1.0'
metadata:
  title: Example
  artist: Example Artist
  vocalists:
    - id: ada
      name: Ada Vale
      type: person
    - id: rio
      name: Rio March
      type: person
    - id: both
      name: Ada Vale & Rio March
      type: group
lines:
- text: Meet me halfway there
  start_ms: 24000
  end_ms: 29000
  vocalist: both
  role: lead
  words:
    - text: 'Meet '
      start_ms: 24000
      vocalist: ada
    - text: 'me halfway there'
      start_ms: 25000
      vocalist: rio
- text: (halfway there)
  start_ms: 27000
  end_ms: 29500
  vocalist: ada
  role: background
"#;
        let document = parse_lyricsfile("lrclib", "LRCLIB", source).expect("vocalist lyricsfile");
        assert_eq!(document.performers.len(), 3);
        assert_eq!(document.performers[0].name, "Ada Vale");
        assert_eq!(document.performers[2].kind, "group");
        assert_eq!(document.lines[0].performer_ids, vec!["both"]);
        assert_eq!(document.lines[0].role.as_deref(), Some("lead"));
        assert_eq!(document.lines[0].words[0].performer_ids, vec!["ada"]);
        assert_eq!(document.lines[0].words[1].performer_ids, vec!["rio"]);
        assert_eq!(document.lines[1].role.as_deref(), Some("background"));
    }

    #[test]
    fn lyricsfile_keeps_group_membership_and_harmony_subsets() {
        let source = r#"version: '1.0'
metadata:
  title: Multi-group example
  artist: Group One, Group Two
  vocalists:
    - id: group-one
      name: Group One
      type: group
    - id: member-a
      name: Member A
      type: person
      group: group-one
    - id: member-b
      name: Member B
      type: person
      group: group-one
    - id: group-two
      name: Group Two
      type: group
    - id: member-c
      name: Member C
      type: person
      group: group-two
lines:
- text: A small harmony
  start_ms: 1000
  vocalist: [member-a, member-c]
  role: lead
"#;
        let document = parse_lyricsfile("lrclib", "LRCLIB", source).expect("group lyricsfile");
        assert_eq!(document.performers.len(), 5);
        assert_eq!(
            document.performers[1].group_id.as_deref(),
            Some("group-one")
        );
        assert_eq!(
            document.performers[4].group_id.as_deref(),
            Some("group-two")
        );
        assert_eq!(
            document.lines[0].performer_ids,
            vec!["member-a", "member-c"]
        );
        assert_eq!(document.lines[0].performer_ids.len(), 2);
    }

    #[test]
    fn lyricsfile_handles_fourteen_members_in_three_groups() {
        let source = r#"version: '1.0'
metadata:
  title: Synthetic ensemble
  artist: LE SSERAFIM, ILLIT, KATSEYE
  vocalists:
    - { id: lsf, name: LE SSERAFIM, type: group }
    - { id: sakura, name: Sakura, group: lsf }
    - { id: chaewon, name: Chaewon, group: lsf }
    - { id: yunjin, name: Yunjin, group: lsf }
    - { id: kazuha, name: Kazuha, group: lsf }
    - { id: eunchae, name: Eunchae, group: lsf }
    - { id: illit, name: ILLIT, type: group }
    - { id: yunah, name: Yunah, group: illit }
    - { id: minju, name: Minju, group: illit }
    - { id: wonhee, name: Wonhee, group: illit }
    - { id: iroha, name: Iroha, group: illit }
    - { id: katseye, name: KATSEYE, type: group }
    - { id: sophia, name: Sophia, group: katseye }
    - { id: daniela, name: Daniela, group: katseye }
    - { id: lara, name: Lara, group: katseye }
    - { id: megan, name: Megan, group: katseye }
    - { id: yoonchae, name: Yoonchae, group: katseye }
lines:
  - text: Synthetic harmony
    start_ms: 1000
    vocalist: [sakura, yunah]
  - text: Synthetic group line
    start_ms: 3000
    vocalist: lsf
  - text: Synthetic trio
    start_ms: 5000
    vocalist: [sophia, daniela, lara]
"#;
        let document = parse_lyricsfile("lrclib", "LRCLIB", source).expect("ensemble");
        let members = document
            .performers
            .iter()
            .filter(|performer| performer.kind != "group")
            .count();
        assert_eq!(members, 14);
        assert_eq!(document.performers.len(), 17);
        assert_eq!(document.lines[0].performer_ids, vec!["sakura", "yunah"]);
        assert_eq!(document.lines[1].performer_ids, vec!["lsf"]);
        assert_eq!(
            document.lines[2].performer_ids,
            vec!["sophia", "daniela", "lara"]
        );
        assert_eq!(
            document
                .performers
                .iter()
                .find(|performer| performer.id == "yoonchae")
                .and_then(|performer| performer.group_id.as_deref()),
            Some("katseye")
        );
    }

    #[test]
    fn lyricsfile_creates_an_ad_hoc_performer_for_an_undeclared_id() {
        let source = r#"version: '1.0'
metadata:
  title: Example
  artist: Example Artist
lines:
- text: One line
  start_ms: 1000
  vocalist: mystery
"#;
        let document = parse_lyricsfile("lrclib", "LRCLIB", source).expect("vocalist lyricsfile");
        assert_eq!(document.performers.len(), 1);
        assert_eq!(document.performers[0].id, "mystery");
        assert_eq!(document.performers[0].name, "mystery");
        assert_eq!(document.lines[0].performer_ids, vec!["mystery"]);
    }

    #[test]
    fn lrc_parses_timestamps_and_multiple_lines() {
        let document = parse_lrc(
            "local-lrc",
            "Local lyrics",
            "[ar:A]\n[00:01.20]One\n[00:02.345][00:04.00]Two\n",
        );
        assert!(document.synced);
        assert_eq!(document.lines.len(), 3);
        assert_eq!(document.lines[0].start_ms, 1200);
        assert_eq!(document.lines[1].start_ms, 2345);
        assert_eq!(document.lines[2].text, "Two");
        assert_eq!(document.source, "local-lrc");
    }

    #[test]
    fn lrc_offset_is_applied_and_clamped() {
        let document = parse_lrc(
            "local-lrc",
            "Local lyrics",
            "[offset:-500]\n[00:00.20]Start\n",
        );
        assert_eq!(document.lines[0].start_ms, 0);
        let document = parse_lrc(
            "local-lrc",
            "Local lyrics",
            "[offset:250]\n[00:01.00]Late\n",
        );
        assert_eq!(document.lines[0].start_ms, 1250);
    }

    #[test]
    fn untimed_text_becomes_plain_lyrics() {
        let document = parse_lrc("local-lrc", "Local lyrics", "First line\nSecond line");
        assert!(!document.synced);
        assert!(document.lines.is_empty());
        assert_eq!(document.plain, "First line\nSecond line");
    }

    #[test]
    fn sidecar_prefers_lrc_and_is_case_insensitive() {
        let root = std::env::temp_dir().join(format!(
            "eternal-lyrics-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let audio = root.join("Track.flac");
        std::fs::write(&audio, b"audio").unwrap();
        std::fs::write(root.join("track.TXT"), b"plain").unwrap();
        std::fs::write(root.join("TRACK.LRC"), b"[00:01.00]line").unwrap();
        assert_eq!(sidecar_for(&audio), Some(root.join("TRACK.LRC")));
        std::fs::remove_dir_all(root).ok();
    }
}
