//! Media classification from XML flags and category source membership, never from
//! localized codec descriptions or playlist display names.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MediaKind {
    Music,
    Movie,
    Podcast,
    Audiobook,
    MusicVideo,
    TvShow,
    ITunesU,
}

impl MediaKind {
    pub fn rule_name(self) -> &'static str {
        match self {
            Self::Music => "Music",
            Self::Movie => "Movie",
            Self::Podcast => "Podcast",
            Self::Audiobook => "Audiobook",
            Self::MusicVideo => "Music Video",
            Self::TvShow => "TV Show",
            Self::ITunesU => "iTunes U",
        }
    }

    pub fn from_rule_name(name: &str) -> Option<Self> {
        [
            Self::Music,
            Self::Movie,
            Self::Podcast,
            Self::Audiobook,
            Self::MusicVideo,
            Self::TvShow,
            Self::ITunesU,
        ]
        .into_iter()
        .find(|kind| kind.rule_name() == name)
    }

    pub fn criterion_id(self) -> u32 {
        match self {
            Self::Music => 0x1,
            Self::Movie => 0x2,
            Self::Podcast => 0x4,
            Self::Audiobook => 0x8,
            Self::MusicVideo => 0x20,
            Self::TvShow => 0x40,
            Self::ITunesU => 0x200000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MediaSource {
    Music,
    Movies,
    Podcasts,
    Audiobooks,
    TvShows,
    ITunesU,
}

/// Raw facts remain optional; sparse-XML defaults are applied by the accessors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaMetadata {
    pub from_itunes_xml: bool,
    pub podcast: Option<bool>,
    pub movie: Option<bool>,
    pub music_video: Option<bool>,
    pub tv_show: Option<bool>,
    pub itunes_u: Option<bool>,
    pub has_video: Option<bool>,
    pub disabled: Option<bool>,
    pub compilation: Option<bool>,
    // Compilation errors affect album ordering only, not media classification.
    pub compilation_diagnostic: Option<String>,
    pub sources: BTreeSet<MediaSource>,
    pub diagnostics: Vec<String>,
}

impl MediaMetadata {
    pub fn is_compilation(&self) -> Result<Option<bool>, String> {
        if let Some(reason) = &self.compilation_diagnostic {
            return Err(reason.clone());
        }
        Ok(self.compilation.or(self.from_itunes_xml.then_some(false)))
    }

    pub fn kind(&self) -> Result<Option<MediaKind>, String> {
        if !self.diagnostics.is_empty() {
            return Err(self.diagnostics.join("; "));
        }
        let explicit: BTreeSet<_> = [
            (self.podcast, MediaKind::Podcast),
            (self.movie, MediaKind::Movie),
            (self.music_video, MediaKind::MusicVideo),
            (self.tv_show, MediaKind::TvShow),
            (self.itunes_u, MediaKind::ITunesU),
        ]
        .into_iter()
        .filter_map(|(flag, kind)| (flag == Some(true)).then_some(kind))
        .collect();
        if explicit.len() > 1 || self.sources.len() > 1 {
            return Err("Conflicting media classification flags or source categories".into());
        }
        let explicit = explicit.first().copied();
        let source = self.sources.first().copied();
        let candidate = explicit.or_else(|| match source {
            Some(MediaSource::Music) if self.has_video != Some(true) => Some(MediaKind::Music),
            Some(MediaSource::Movies) => Some(MediaKind::Movie),
            Some(MediaSource::Podcasts) => Some(MediaKind::Podcast),
            Some(MediaSource::Audiobooks) => Some(MediaKind::Audiobook),
            Some(MediaSource::TvShows) => Some(MediaKind::TvShow),
            Some(MediaSource::ITunesU) => Some(MediaKind::ITunesU),
            _ => None,
        });
        if let (Some(kind), Some(source)) = (candidate, source) {
            let compatible = match source {
                MediaSource::Music => matches!(kind, MediaKind::Music | MediaKind::MusicVideo),
                MediaSource::Movies => kind == MediaKind::Movie,
                MediaSource::Podcasts => kind == MediaKind::Podcast,
                MediaSource::Audiobooks => kind == MediaKind::Audiobook,
                MediaSource::TvShows => kind == MediaKind::TvShow,
                MediaSource::ITunesU => kind == MediaKind::ITunesU,
            };
            if !compatible {
                return Err("Media flags disagree with source category".into());
            }
        }
        let contradiction = match candidate {
            Some(MediaKind::Podcast) => self.podcast == Some(false),
            Some(MediaKind::Movie) => self.movie == Some(false),
            Some(MediaKind::MusicVideo) => {
                self.music_video == Some(false) || self.has_video == Some(false)
            }
            Some(MediaKind::TvShow) => self.tv_show == Some(false) || self.has_video == Some(false),
            Some(MediaKind::ITunesU) => self.itunes_u == Some(false),
            _ => false,
        };
        if contradiction {
            return Err("Explicit negative media flag contradicts classification".into());
        }
        Ok(candidate)
    }

    pub fn is_podcast(&self) -> Result<Option<bool>, String> {
        let kind = self.kind()?;
        Ok(self
            .podcast
            .or_else(|| kind.map(|kind| kind == MediaKind::Podcast))
            .or(self.from_itunes_xml.then_some(false)))
    }

    pub fn is_checked(&self) -> Result<Option<bool>, String> {
        if !self.diagnostics.is_empty() {
            return Err(self.diagnostics.join("; "));
        }
        Ok(self
            .disabled
            .map(|disabled| !disabled)
            .or(self.from_itunes_xml.then_some(true)))
    }
}
