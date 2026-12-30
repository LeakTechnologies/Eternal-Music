//! XML Smart Info limits. These selection IDs are not iPod limitsort IDs.
use crate::collation::TextComparator;
use crate::model::{Library, Track, TrackId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LimitUnit {
    Items,
    Minutes,
    Hours,
    Megabytes,
    Gigabytes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Selection {
    Random,
    Name,
    Album,
    Artist,
    Genre,
    DateAdded,
    PlayCount,
    LastPlayed,
    Rating,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartLimit {
    pub amount: u32,
    pub unit: LimitUnit,
    pub selection: Selection,
    pub ascending: bool,
}

/// Application preferences are separate from library XML and text collation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SelectionPreferences {
    /// `None` retains provisional compatibility ordering. Hosts targeting
    /// iTunes parity must supply the observed compilation-album-sorting value.
    pub compilation_album_sorting: Option<bool>,
}

/// Ephemeral identities from the exact native candidate source for one evaluation.
/// They are distinct from database Track IDs and destination playlist item IDs.
#[derive(Debug, Clone, Copy, Default)]
pub struct SelectionContext<'a> {
    pub preferences: SelectionPreferences,
    pub candidate_item_ids: Option<&'a BTreeMap<TrackId, u32>>,
    /// Post-shuffle order from this evaluation's candidate source, before rule
    /// filtering. Required to replay original random admissions exactly; absence
    /// uses a provisional seeded permutation, not recovered iTunes random state.
    /// Supplied IDs must be unique, known, and cover every matching candidate.
    pub random_candidate_order: Option<&'a [TrackId]>,
    /// Native destination selection-2 order for budgeting existing random members.
    /// This is distinct from visible/cached playlist positions. When supplied,
    /// it must be a complete, unique permutation of the cached membership.
    /// Absence keeps provisional cached-order priority, not exact native parity.
    pub random_retention_order: Option<&'a [TrackId]>,
}

/// One observed or host-supplied bounded random choice, independent of its
/// timer/provider inputs. These fields are not a reproducible playlist seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomDraw {
    pub upper_bound: u32,
    pub index: u32,
}

/// Reconstruct the original pointer-array sort, including its equal-key moves.
/// The caller must supply the complete comparison relation and original input
/// order. This does not derive native album identities, collation, or sort keys.
/// Unlike a stable sort, equal items can move when a range has 17 or more items.
/// The comparator must define a consistent total order, including reflexive ties.
pub fn sort_candidate_order_by(
    input: &mut [TrackId],
    mut compare: impl FnMut(TrackId, TrackId) -> std::cmp::Ordering,
) {
    use std::cmp::Ordering::Greater;
    if input.len() < 2 {
        return;
    }
    let mut pending = vec![(0, input.len() - 1)];
    while let Some((mut low, mut high)) = pending.pop() {
        while low < high {
            if high - low < 16 {
                for next in low + 1..=high {
                    let item = input[next];
                    let mut at = next;
                    while at > low && compare(input[at - 1], item) == Greater {
                        input[at] = input[at - 1];
                        at -= 1;
                    }
                    input[at] = item;
                }
                break;
            }
            input.swap(low, low + (high - low) / 2);
            let mut left = low + 1;
            let mut right = high;
            loop {
                if right > left {
                    while compare(input[low], input[left]) == Greater {
                        left += 1;
                        if left >= right {
                            break;
                        }
                    }
                }
                if right >= left {
                    while compare(input[right], input[low]) == Greater {
                        right -= 1;
                        if right < left {
                            break;
                        }
                    }
                }
                if left >= right {
                    break;
                }
                input.swap(left, right);
                right -= 1;
                left += 1;
            }
            input.swap(low, right);
            // Original traversal defers the larger side, bounding pending ranges.
            if right - low <= high - right {
                if right + 1 < high {
                    pending.push((right + 1, high));
                }
                if right == low {
                    break;
                }
                high = right - 1;
            } else {
                if right - 1 > low {
                    pending.push((low, right - 1));
                }
                low = right + 1;
            }
        }
    }
}

/// Construct the recovered descending swap permutation over tracks or contiguous
/// groups. Supply the native pre-shuffle base order and, for the verified grouping
/// path, its opaque native group keys. Do not infer those keys from album names.
/// Within-group order is retained; other grouping and sorting options are unaudited.
/// Feed the result into `SelectionContext::random_candidate_order` before filtering.
/// This reconstructs permutation construction, not native randomness or base-order
/// acquisition. Input errors return without modifying the caller's source data.
pub fn build_random_candidate_order(
    input: &[TrackId],
    group_keys: Option<&[u32]>,
    draws: &[RandomDraw],
) -> Result<Vec<TrackId>, String> {
    if input.len() > u32::MAX as usize {
        return Err("Random source exceeds the native unsigned bound range".into());
    }
    if input
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != input.len()
    {
        return Err("Duplicate track in random source".into());
    }
    if group_keys.is_some_and(|keys| keys.len() != input.len()) {
        return Err("Random group keys must cover the source order".into());
    }
    let mut groups = Vec::new();
    let mut start = 0;
    for end in 1..=input.len() {
        if end == input.len() || group_keys.is_none_or(|keys| keys[end] != keys[end - 1]) {
            groups.push(start..end);
            start = end;
        }
    }
    if draws.len() != groups.len().saturating_sub(1) {
        return Err("Random draw count does not match the source groups".into());
    }
    for (at, draw) in (1..groups.len()).rev().zip(draws) {
        if draw.upper_bound != (at + 1) as u32 || draw.index >= draw.upper_bound {
            return Err("Invalid random draw bound or index".into());
        }
        groups.swap(at, draw.index as usize);
    }
    Ok(groups
        .into_iter()
        .flat_map(|range| input[range].iter().copied())
        .collect())
}

impl SmartLimit {
    pub fn from_info(info: &[u8]) -> Result<Option<Self>, String> {
        if info.len() != 112 || [0, 1, 2, 12, 13].iter().any(|i| info[*i] > 1) {
            return Err(
                "Invalid or truncated Smart Info: expected 112 bytes and boolean flags".into(),
            );
        }
        if info[2] == 0 {
            return Ok(None);
        } // inactive options may contain stale values
        let number = |at| u32::from_be_bytes(info[at..at + 4].try_into().unwrap());
        let unit = match info[3] {
            1 => LimitUnit::Minutes,
            2 => LimitUnit::Megabytes,
            3 => LimitUnit::Items,
            4 => LimitUnit::Hours,
            5 => LimitUnit::Gigabytes,
            other => return Err(format!("Unsupported limit unit: {other:#x}")),
        };
        let selection = match number(4) {
            2 => Selection::Random,
            5 => Selection::Name,
            6 => Selection::Album,
            7 => Selection::Artist,
            9 => Selection::Genre,
            0x15 => Selection::DateAdded,
            0x19 => Selection::PlayCount,
            0x1a => Selection::LastPlayed,
            0x1c => Selection::Rating,
            other => return Err(format!("Unsupported limit selection: {other:#x}")),
        };
        Ok(Some(Self {
            amount: number(8),
            unit,
            selection,
            // Byte 13 reverses the selection-specific default; it does not
            // express an absolute ascending flag. See the ordering REA audit.
            ascending: match selection {
                Selection::Name | Selection::Album | Selection::Artist | Selection::Genre => {
                    info[13] == 0
                }
                _ => info[13] == 1,
            },
        }))
    }

    pub(crate) fn select(
        &self,
        library: &Library,
        ids: Vec<TrackId>,
        cached: &[TrackId],
        seed: u64,
        comparator: &dyn TextComparator,
        context: SelectionContext<'_>,
    ) -> Result<Vec<TrackId>, String> {
        let preferences = context.preferences;
        let retention_order = if let Some(order) = context
            .random_retention_order
            .filter(|_| self.selection == Selection::Random)
        {
            let expected: std::collections::BTreeSet<_> = cached.iter().copied().collect();
            let mut seen = std::collections::BTreeSet::new();
            for id in order {
                if !library.tracks.contains_key(id) || !expected.contains(id) || !seen.insert(*id) {
                    return Err(format!("Track {id}: invalid random retention order"));
                }
            }
            if seen != expected {
                return Err("Incomplete random retention order".into());
            }
            order
        } else {
            cached
        };

        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut ranks = BTreeMap::new();
        for (rank, id) in cached.iter().enumerate() {
            ranks.entry(*id).or_insert(rank);
        }
        let mut selected = ids;
        if self.selection == Selection::Random {
            if let Some(order) = context.random_candidate_order {
                let mut remaining: std::collections::BTreeSet<_> = selected.into_iter().collect();
                let mut seen = std::collections::BTreeSet::new();
                selected = Vec::new();
                for id in order {
                    if !library.tracks.contains_key(id) || !seen.insert(*id) {
                        return Err(format!("Track {id}: unknown or duplicate random candidate"));
                    }
                    if remaining.remove(id) {
                        selected.push(*id);
                    }
                }
                if let Some(id) = remaining.first() {
                    return Err(format!("Track {id}: missing from random candidate order"));
                }
            } else {
                shuffle(&mut selected, seed);
            }
            // Original random-limited updates budget eligible existing members
            // before admitting from the shuffled source. A new seed must not
            // evict those members on an ordinary refresh. Exact source shuffle
            // state and explicit re-randomization remain provisional.
            let mut pending: std::collections::BTreeSet<_> = selected.iter().copied().collect();
            let mut retained: Vec<_> = retention_order
                .iter()
                .copied()
                .filter(|id| pending.remove(id))
                .collect();
            retained.extend(selected.into_iter().filter(|id| pending.remove(id)));
            selected = retained;
        } else {
            if let Some(identities) = context.candidate_item_ids {
                let mut seen = std::collections::BTreeSet::new();
                for id in &selected {
                    let identity = identities.get(id).ok_or_else(|| {
                        format!("Track {id}: missing native candidate item identity")
                    })?;
                    if *identity == 0 || !seen.insert(*identity) {
                        return Err(format!(
                            "Track {id}: invalid or duplicate native candidate item identity"
                        ));
                    }
                }
            }
            let secondary_ascending = match self.selection {
                Selection::Name | Selection::Album | Selection::Artist | Selection::Genre => {
                    self.ascending
                }
                _ => !self.ascending,
            };
            let mut keyed = Vec::with_capacity(selected.len());
            for id in selected {
                let key = self
                    .key(&library.tracks[&id], preferences)
                    .map_err(|reason| format!("Track {id}: {reason}"))?;
                let secondary = self
                    .secondary(&library.tracks[&id], preferences)
                    .map_err(|reason| format!("Track {id}: {reason}"))?;
                keyed.push((id, key, secondary));
            }
            keyed.sort_by(|(a, ak, at), (b, bk, bt)| {
                let primary = if self.ascending {
                    ak.compare(bk, comparator)
                } else {
                    bk.compare(ak, comparator)
                };
                primary
                    .then_with(|| {
                        // Text selections follow traversal direction. Numeric
                        // and date selections reverse their secondary keys
                        // inside the original comparator before traversal.
                        if secondary_ascending {
                            compare_keys(at, bt, comparator)
                        } else {
                            compare_keys(bt, at, comparator)
                        }
                    })
                    .then_with(|| match context.candidate_item_ids {
                        Some(identities) if secondary_ascending => {
                            identities[a].cmp(&identities[b])
                        }
                        Some(identities) => identities[b].cmp(&identities[a]),
                        None => std::cmp::Ordering::Equal,
                    })
                    .then_with(|| {
                        // Provisional final tie only: XML does not carry the
                        // native playlist-item ID used after these keys.
                        ranks
                            .get(a)
                            .copied()
                            .unwrap_or(usize::MAX)
                            .cmp(&ranks.get(b).copied().unwrap_or(usize::MAX))
                    })
                    .then_with(|| a.cmp(b))
            });
            selected = keyed.into_iter().map(|(id, _, _)| id).collect();
        }
        if self.unit == LimitUnit::Items {
            selected.truncate(self.amount as usize);
            return Ok(selected);
        }
        let multiplier: u128 = match self.unit {
            LimitUnit::Minutes => 60,
            LimitUnit::Hours => 3_600,
            LimitUnit::Megabytes => 1024 * 1024,
            LimitUnit::Gigabytes => 1024 * 1024 * 1024,
            LimitUnit::Items => unreachable!(),
        };
        let budget = u128::from(self.amount) * multiplier;
        // Validate every matching candidate before applying a cap. Missing metadata
        // must not silently change selection just because an early track filled it.
        let costs: Vec<_> = selected
            .iter()
            .map(|id| {
                let track = &library.tracks[id];
                let cost = match self.unit {
                    LimitUnit::Minutes | LimitUnit::Hours => track.duration_ms,
                    _ => track.size_bytes,
                }
                .ok_or_else(|| format!("Track {id}: missing metadata for {:?} limit", self.unit))?;
                // REA: iTunes 11 FUN_108ac140 divides each duration by 1000
                // before accumulation (see docs/smart-playlist-rea-audit.md).
                let cost = if matches!(self.unit, LimitUnit::Minutes | LimitUnit::Hours) {
                    cost / 1_000
                } else {
                    cost
                };
                Ok((*id, u128::from(cost)))
            })
            .collect::<Result<_, String>>()?;
        let mut result = Vec::new();
        let mut used = 0u128;
        for (id, cost) in costs {
            // iTunes keeps the ordered prefix: the first excess latches the
            // budget closed. Later smaller tracks do not fill the gap.
            used += cost;
            if used > budget {
                break;
            }
            result.push(id);
        }
        Ok(result)
    }

    fn secondary(
        &self,
        track: &Track,
        preferences: SelectionPreferences,
    ) -> Result<Vec<SortKey>, String> {
        let text_key = |selection| {
            Self {
                selection,
                ..self.clone()
            }
            .key(track, preferences)
        };
        let number = |value: Option<u32>, label: &str| {
            value
                .or(track.media.from_itunes_xml.then_some(0))
                .ok_or_else(|| format!("Missing {label} selection metadata"))
        };
        if self.selection == Selection::DateAdded {
            return Ok(vec![text_key(Selection::Name)?]);
        }
        let mut keys = Vec::new();
        if self.selection == Selection::Album && preferences.compilation_album_sorting.is_some() {
            let album_artist = track
                .sort_album_artist
                .as_deref()
                .filter(|s| !s.is_empty())
                .or(track.album_artist.as_deref());
            if album_artist.is_none() && !track.media.from_itunes_xml {
                return Err("Missing album artist selection metadata".into());
            }
            return Ok(vec![
                SortKey::Text(album_artist.unwrap_or_default().to_owned()),
                SortKey::Number(i64::from(number(track.disc_number, "disc number")?.max(1))),
                SortKey::Number(i64::from(number(track.track_number, "track number")?)),
                text_key(Selection::Artist)?,
                text_key(Selection::Name)?,
            ]);
        }
        match self.selection {
            Selection::Name
            | Selection::Genre
            | Selection::PlayCount
            | Selection::LastPlayed
            | Selection::Rating => {
                keys.push(text_key(Selection::Artist)?);
            }
            Selection::Artist => {}
            // Unknown Album preference retains provisional compatibility.
            // Rating uses the
            // effective value already exported in an XML snapshot; deriving
            // changing album-inherited ratings is outside this comparison.
            _ => return Ok(keys),
        }
        keys.extend([
            text_key(Selection::Album)?,
            SortKey::Number(i64::from(number(track.disc_number, "disc number")?.max(1))),
            SortKey::Number(i64::from(number(track.track_number, "track number")?)),
            text_key(Selection::Name)?,
        ]);
        Ok(keys)
    }

    fn key(&self, track: &Track, preferences: SelectionPreferences) -> Result<SortKey, String> {
        let native = !track.media.from_itunes_xml;
        let text = |value: Option<&str>| -> Result<SortKey, String> {
            if native && value.is_none() {
                return Err("Missing text selection metadata".into());
            }
            Ok(SortKey::Text(value.unwrap_or_default().to_owned()))
        };
        let number = |value: Option<i64>| -> Result<SortKey, String> {
            value
                .map(SortKey::Number)
                .ok_or("Missing numeric selection metadata".into())
        };
        let date = |value: &Option<String>, never: bool| -> Result<SortKey, String> {
            match value {
                Some(s) => crate::smart::date_seconds(s)
                    .map(SortKey::Number)
                    .ok_or("Invalid selection timestamp".into()),
                None if !native && never => Ok(SortKey::Number(i64::MIN)),
                None => Err("Missing selection timestamp".into()),
            }
        };
        match self.selection {
            // The original sort getter falls back to display text when its
            // override is absent or empty. Whitespace is still an override.
            Selection::Name => text(
                track
                    .sort_name
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .or(track.name.as_deref()),
            ),
            Selection::Album => {
                let album = track
                    .sort_album
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .or(track.album.as_deref());
                let key = text(album)?;
                if preferences.compilation_album_sorting == Some(true) {
                    let compilation = track
                        .media
                        .is_compilation()?
                        .ok_or("Compilation state is unknown")?;
                    let artist = if compilation {
                        String::new()
                    } else {
                        match (Self {
                            selection: Selection::Artist,
                            ..self.clone()
                        })
                        .key(track, preferences)?
                        {
                            SortKey::Text(s) => s,
                            _ => unreachable!(),
                        }
                    };
                    Ok(SortKey::Album {
                        text: album.unwrap_or_default().to_owned(),
                        compilation,
                        artist,
                    })
                } else {
                    Ok(key)
                }
            }
            Selection::Artist => text(
                track
                    .sort_artist
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .or(track.artist.as_deref()),
            ),
            Selection::Genre => text(track.genre.as_deref()),
            Selection::DateAdded => date(&track.date_added, false),
            Selection::LastPlayed => date(&track.play_date_utc, true),
            Selection::PlayCount => {
                number(track.play_count.map(i64::from).or((!native).then_some(0)))
            }
            Selection::Rating => number(track.rating.map(i64::from).or((!native).then_some(0))),
            Selection::Random => unreachable!(),
        }
    }
}

enum SortKey {
    Number(i64),
    Text(String),
    Album {
        text: String,
        compilation: bool,
        artist: String,
    },
}

impl SortKey {
    fn compare(&self, other: &Self, comparator: &dyn TextComparator) -> std::cmp::Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.cmp(b),
            (Self::Text(a), Self::Text(b)) => comparator.compare(a, b),
            (
                Self::Album {
                    text: a,
                    compilation: ac,
                    artist: aa,
                },
                Self::Album {
                    text: b,
                    compilation: bc,
                    artist: ba,
                },
            ) => comparator
                .compare(a, b)
                .then_with(|| ac.cmp(bc))
                .then_with(|| {
                    if *ac {
                        std::cmp::Ordering::Equal
                    } else {
                        comparator.compare(aa, ba)
                    }
                }),
            // Keys at each comparison position always have the same variant.
            _ => unreachable!("Mismatched selection keys"),
        }
    }
}

fn compare_keys(
    left: &[SortKey],
    right: &[SortKey],
    comparator: &dyn TextComparator,
) -> std::cmp::Ordering {
    left.iter()
        .zip(right)
        .map(|(a, b)| a.compare(b, comparator))
        .find(|order| !order.is_eq())
        .unwrap_or_else(|| left.len().cmp(&right.len()))
}

/// Seeded Fisher-Yates; SplitMix64 supplies words and rejection removes modulo bias.
fn shuffle(ids: &mut [TrackId], mut state: u64) {
    let mut next = || {
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut value = state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
        value ^ (value >> 31)
    };
    for i in (1..ids.len()).rev() {
        let bound = (i + 1) as u64;
        let threshold = bound.wrapping_neg() % bound;
        let value = loop {
            let value = next();
            if value >= threshold {
                break value;
            }
        };
        ids.swap(i, (value % bound) as usize);
    }
}
