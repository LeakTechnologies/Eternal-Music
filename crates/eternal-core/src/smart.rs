//! Smart playlist evaluation (iTunes parity).
//!
//! Evaluation is intentionally total: any field the criteria does not constrain is
//! simply not tested, and an unparseable date compares as "not matching" rather than
//! panicking, because real libraries contain malformed metadata.

use crate::model::{Field, Library, Membership, Operator, Rule, SmartCriteria, Track, Value};

impl SmartCriteria {
    pub fn empty() -> Self {
        Self {
            root: Rule::All(Vec::new()),
            limit: None,
            imported: None,
        }
    }

    /// Test predicates and checked-state eligibility, without library-wide limits.
    pub fn matches(&self, track: &Track) -> bool {
        self.evaluation_issue().is_none()
            && self.match_supported(track, now_seconds()).unwrap_or(false)
    }

    /// Resolve predicates, then apply selection and limits.
    pub fn evaluate(&self, library: &Library) -> Result<Vec<crate::model::TrackId>, String> {
        self.try_evaluate_at(library, now_seconds())
    }

    /// Refuse partial/unsupported rules; callers must preserve their existing cache.
    pub fn try_evaluate_at(
        &self,
        library: &Library,
        now: i64,
    ) -> Result<Vec<crate::model::TrackId>, String> {
        self.evaluate_seeded_at(library, now, &[], fresh_seed())
    }

    /// Return admission priority, with seeded random selection for comparisons.
    /// Random-limited refresh retains eligible cached members before admissions.
    /// For other selections cache is a provisional fallback after recovered keys;
    /// refresh separately preserves positions of surviving playlist members.
    pub fn evaluate_seeded_at(
        &self,
        library: &Library,
        now: i64,
        cached: &[crate::model::TrackId],
        seed: u64,
    ) -> Result<Vec<crate::model::TrackId>, String> {
        self.evaluate_seeded_at_with_comparator(
            library,
            now,
            cached,
            seed,
            &crate::collation::ProvisionalTextComparator,
        )
    }

    /// Evaluate admission priority using the host's selection text comparator.
    /// Predicate evaluation is unchanged and has its own parity audit.
    pub fn evaluate_seeded_at_with_comparator(
        &self,
        library: &Library,
        now: i64,
        cached: &[crate::model::TrackId],
        seed: u64,
        comparator: &dyn crate::collation::TextComparator,
    ) -> Result<Vec<crate::model::TrackId>, String> {
        self.evaluate_seeded_at_with_ordering(
            library,
            now,
            cached,
            seed,
            comparator,
            Default::default(),
        )
    }

    /// Evaluate with host collation and explicit application preferences.
    /// XML cannot supply the compilation-album-sorting preference. Omitting it
    /// retains provisional compatibility behavior, not verified Album parity.
    pub fn evaluate_seeded_at_with_ordering(
        &self,
        library: &Library,
        now: i64,
        cached: &[crate::model::TrackId],
        seed: u64,
        comparator: &dyn crate::collation::TextComparator,
        preferences: crate::smart_limits::SelectionPreferences,
    ) -> Result<Vec<crate::model::TrackId>, String> {
        self.evaluate_seeded_at_with_context(
            library,
            now,
            cached,
            seed,
            comparator,
            crate::smart_limits::SelectionContext {
                preferences,
                candidate_item_ids: None,
                random_candidate_order: None,
                random_retention_order: None,
            },
        )
    }

    /// Evaluate with identities from this evaluation's native candidate source.
    pub fn evaluate_seeded_at_with_context(
        &self,
        library: &Library,
        now: i64,
        cached: &[crate::model::TrackId],
        seed: u64,
        comparator: &dyn crate::collation::TextComparator,
        context: crate::smart_limits::SelectionContext<'_>,
    ) -> Result<Vec<crate::model::TrackId>, String> {
        if let Some(reason) = self.evaluation_issue() {
            return Err(reason);
        }
        let mut resolved = Vec::new();
        for track in library.tracks.values() {
            if self
                .match_supported(track, now)
                .map_err(|reason| format!("Track {}: {reason}", track.track_id))?
            {
                resolved.push(track.track_id);
            }
        }
        match &self.limit {
            Some(limit) => limit.select(library, resolved, cached, seed, comparator, context),
            None => Ok(resolved),
        }
    }

    fn match_supported(&self, track: &Track, now: i64) -> Result<bool, String> {
        if self
            .imported
            .as_ref()
            .is_some_and(|source| source.only_checked)
        {
            match track.media.is_checked()? {
                Some(false) => return Ok(false),
                Some(true) => {}
                None => return Err("Checked state is unknown".into()),
            }
        }
        require_media_metadata(&self.root, track)?;
        Ok(eval(&self.root, track, now))
    }

    pub fn evaluation_issue(&self) -> Option<String> {
        self.validate().err()
    }

    /// Validate both imported diagnostics and the shape of every authored rule.
    ///
    /// Imported XML rules are rejected by the importer before evaluation; this
    /// additionally protects local/Eternal-authored criteria from silently
    /// evaluating as an empty match when a field, operator and operand type do
    /// not agree.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(source) = &self.imported {
            if !source.diagnostics.is_empty() {
                return Err(source.diagnostics.join("; "));
            }
        }
        validate_rule(&self.root)
    }
}

fn validate_rule(rule: &Rule) -> Result<(), String> {
    match rule {
        Rule::Condition(condition) => validate_condition(condition),
        Rule::All(rules) | Rule::Any(rules) => {
            for rule in rules {
                validate_rule(rule)?;
            }
            Ok(())
        }
        Rule::Not(rule) => validate_rule(rule),
        Rule::Playlist(id) => Err(format!("Playlist references are not supported yet: {id}")),
        Rule::ReleaseWithinMonths { months } => {
            if (1..=60).contains(months) {
                Ok(())
            } else {
                Err("Release window must be between 1 and 60 months".into())
            }
        }
        Rule::Unsupported(reason) => Err(reason.clone()),
    }
}

fn validate_condition(condition: &crate::model::Condition) -> Result<(), String> {
    use crate::model::{Condition, Field, Operator, Value};
    let Condition {
        field,
        operator,
        value,
    } = condition;
    let fail = |detail: &str| -> Result<(), String> {
        Err(format!("Invalid rule for {}: {detail}", field.itunes_key()))
    };

    let matches_string_operator = |operator: &Operator| {
        matches!(
            operator,
            Operator::Is
                | Operator::IsNot
                | Operator::Contains
                | Operator::DoesNotContain
                | Operator::BeginsWith
                | Operator::EndsWith
        )
    };
    let matches_numeric_operator = |operator: &Operator| {
        matches!(
            operator,
            Operator::Is
                | Operator::IsNot
                | Operator::LessThan
                | Operator::GreaterThan
                | Operator::InRange
        )
    };
    let matches_date_operator = |operator: &Operator| {
        matches!(
            operator,
            Operator::Is
                | Operator::IsNot
                | Operator::LessThan
                | Operator::GreaterThan
                | Operator::InRange
                | Operator::InLast
        )
    };

    match field {
        Field::Checked => {
            if !matches!(value, Value::Bool(_)) || *operator != Operator::Is {
                return fail("Checked requires a boolean IS comparison");
            }
        }
        Field::Podcast => {
            if !matches!(value, Value::Bool(_) | Value::Int(0 | 1))
                || !matches!(operator, Operator::Is | Operator::IsNot)
            {
                return fail("Podcast requires a boolean/0-1 IS or IS NOT comparison");
            }
        }
        Field::MediaKind => {
            let Value::Str(kind) = value else {
                return fail("Media Kind requires a string operand");
            };
            if crate::media::MediaKind::from_rule_name(kind).is_none()
                || !matches!(operator, Operator::Is | Operator::IsNot)
            {
                return fail("Media Kind requires a known kind and IS or IS NOT");
            }
        }
        Field::Name
        | Field::Artist
        | Field::Album
        | Field::AlbumArtist
        | Field::Genre
        | Field::Composer
        | Field::Kind
        | Field::Comment
        | Field::Grouping => {
            if !matches!(value, Value::Str(_)) || !matches_string_operator(operator) {
                return fail("text fields require a string operand and text operator");
            }
        }
        Field::TrackNumber
        | Field::DiscNumber
        | Field::Year
        | Field::Rating
        | Field::AlbumRating
        | Field::PlayCount
        | Field::PlayTime
        | Field::Size
        | Field::BitRate
        | Field::SampleRate => {
            if !matches_numeric_operator(operator) {
                return fail("numeric fields require a numeric operator");
            }
            match value {
                Value::Int(_) if *operator != Operator::InRange => {}
                Value::Range(lo, hi) if *operator == Operator::InRange && lo <= hi => {}
                _ => return fail("numeric fields require an integer or ordered range operand"),
            }
            if matches!(field, Field::Rating | Field::AlbumRating) {
                let in_rating_range = |n: i64| (0..=100).contains(&n);
                let valid = match value {
                    Value::Int(n) => in_rating_range(*n),
                    Value::Range(lo, hi) => in_rating_range(*lo) && in_rating_range(*hi),
                    _ => false,
                };
                if !valid {
                    return fail("rating operands must stay within 0..=100");
                }
            }
        }
        Field::DateAdded | Field::LastPlayed => {
            if !matches_date_operator(operator) {
                return fail("date fields require a date operator");
            }
            match value {
                Value::Int(n) if *operator != Operator::InRange => {
                    if *operator == Operator::InLast && *n < 0 {
                        return fail("relative date windows cannot be negative");
                    }
                }
                Value::Range(lo, hi) if *operator == Operator::InRange && lo <= hi => {}
                _ => return fail("date fields require an integer timestamp or ordered range"),
            }
        }
    }
    Ok(())
}

fn fresh_seed() -> u64 {
    std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), ())
}

/// Missing classification must not become a positive match through IS NOT or NOT.
fn require_media_metadata(rule: &Rule, track: &Track) -> Result<(), String> {
    match rule {
        Rule::Condition(c) => {
            let known = match c.field {
                Field::Podcast => track.media.is_podcast()?.is_some(),
                Field::MediaKind => track.media.kind()?.is_some(),
                Field::Checked => track.media.is_checked()?.is_some(),
                _ => true,
            };
            if !known {
                return Err(format!("{} is unknown", c.field.itunes_key()));
            }
        }
        Rule::All(rules) | Rule::Any(rules) => {
            for rule in rules {
                require_media_metadata(rule, track)?;
            }
        }
        Rule::Not(rule) => require_media_metadata(rule, track)?,
        _ => {}
    }
    Ok(())
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn eval(rule: &Rule, t: &Track, now: i64) -> bool {
    match rule {
        Rule::Condition(c) => eval_condition(c, t, now),
        Rule::Any(rs) => rs.iter().any(|r| eval(r, t, now)),
        Rule::All(rs) => rs.iter().all(|r| eval(r, t, now)),
        Rule::Not(r) => !eval(r, t, now),
        Rule::ReleaseWithinMonths { months } => {
            crate::freshness::effective_release_date(t.release_date.as_deref(), t.year)
                .is_some_and(|date| release_within_months(&date, now, *months))
        }
        // Rejected by evaluation_issue before traversal, even inside NOT/OR.
        Rule::Playlist(_) => false,
        Rule::Unsupported(_) => false,
    }
}

enum ReleaseDate {
    Day(i32, u32, u32),
    Month(i32, u32),
    Year(i32),
}

/// Parse ISO release dates at day, month or year precision. Partial dates are
/// handled as their whole interval: they become eligible at the interval start
/// and expire after the interval end, so metadata is never used to invent a
/// more precise date than it contains.
fn parse_release_date(value: &str) -> Option<ReleaseDate> {
    let parts: Vec<&str> = value.trim().split('-').collect();
    let year = parts.first()?.parse::<i32>().ok()?;
    if parts.first()?.len() != 4 || !(1000..=9999).contains(&year) {
        return None;
    }
    match parts.as_slice() {
        [_, month] if month.len() == 2 => {
            let month: u32 = month.parse().ok()?;
            (1..=12)
                .contains(&month)
                .then_some(ReleaseDate::Month(year, month))
        }
        [_, month, day] if month.len() == 2 && day.len() == 2 => {
            let month: u32 = month.parse().ok()?;
            let day: u32 = day.parse().ok()?;
            ((1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month))
                .then_some(ReleaseDate::Day(year, month, day))
        }
        [_] => Some(ReleaseDate::Year(year)),
        _ => None,
    }
}

pub(crate) fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = i64::from(month) + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    (year as i32, month as u32, day as u32)
}

pub fn release_within_months(value: &str, now: i64, months: u32) -> bool {
    let Some(release) = parse_release_date(value) else {
        return false;
    };
    let now_days = now.div_euclid(86_400);
    let (now_year, now_month, now_day) = civil_from_days(now_days);
    let total_months = i64::from(now_year) * 12 + i64::from(now_month) - 1 - i64::from(months);
    let cutoff_year = total_months.div_euclid(12) as i32;
    let cutoff_month = total_months.rem_euclid(12) as u32 + 1;
    let cutoff_day = now_day.min(days_in_month(cutoff_year, cutoff_month));
    let cutoff_days = days_from_civil(cutoff_year, cutoff_month, cutoff_day);
    match release {
        ReleaseDate::Day(year, month, day) => {
            let release_days = days_from_civil(year, month, day);
            release_days >= cutoff_days && release_days <= now_days
        }
        ReleaseDate::Month(year, month) => {
            let start = days_from_civil(year, month, 1);
            let end = days_from_civil(year, month, days_in_month(year, month));
            end >= cutoff_days && start <= now_days
        }
        ReleaseDate::Year(year) => {
            let start = days_from_civil(year, 1, 1);
            let end = days_from_civil(year, 12, 31);
            end >= cutoff_days && start <= now_days
        }
    }
}

/// Stable persistent identity for the built-in Fresh Releases smart playlist.
pub const FRESH_RELEASES_PERSISTENT_ID: u64 = 0x4652_4553_4836_4D01;
/// Built-in Fresh Releases covers releases from the last three calendar months.
pub const FRESH_RELEASES_MONTHS: u32 = 3;

/// Build the Eternal-native rolling release-freshness rule.
pub fn fresh_releases_criteria(months: u32) -> SmartCriteria {
    SmartCriteria {
        root: Rule::ReleaseWithinMonths {
            months: months.clamp(1, 60),
        },
        limit: None,
        imported: None,
    }
}

/// Ensure the built-in Fresh Releases smart playlist exists and carries the
/// current rolling window. Returns true when the playlist was created or its
/// criteria changed; the caller refreshes memberships afterwards.
pub fn ensure_fresh_releases_playlist(library: &mut Library, months: u32) -> bool {
    let criteria = fresh_releases_criteria(months);
    if let Some(existing) = library
        .playlists
        .values_mut()
        .find(|playlist| playlist.persistent_id == Some(FRESH_RELEASES_PERSISTENT_ID))
    {
        if let Membership::Smart {
            criteria: current, ..
        } = &mut existing.membership
        {
            if *current != criteria {
                *current = criteria;
                library.revision = library.revision.saturating_add(1);
                return true;
            }
        }
        return false;
    }
    let playlist_id = crate::model::PlaylistId(
        library
            .playlists
            .keys()
            .map(|id| id.0)
            .max()
            .unwrap_or(0)
            .saturating_add(1),
    );
    library.playlists.insert(
        playlist_id,
        crate::model::Playlist {
            playlist_id,
            persistent_id: Some(FRESH_RELEASES_PERSISTENT_ID),
            name: "Fresh Releases".into(),
            visible: true,
            distinguished_kind: None,
            pinned: false,
            membership: crate::model::Membership::Smart {
                criteria: fresh_releases_criteria(months),
                cached: Vec::new(),
            },
        },
    );
    library.revision = library.revision.saturating_add(1);
    true
}

fn eval_condition(c: &crate::model::Condition, t: &Track, now: i64) -> bool {
    match (&c.value, field_value(c.field, t)) {
        (Value::Str(needle), FieldValue::Str(hay)) => match c.operator {
            Operator::Is => eq_str(&hay, needle),
            Operator::IsNot => !eq_str(&hay, needle),
            Operator::Contains => hay.to_lowercase().contains(&needle.to_lowercase()),
            Operator::DoesNotContain => !hay.to_lowercase().contains(&needle.to_lowercase()),
            Operator::BeginsWith => hay.to_lowercase().starts_with(&needle.to_lowercase()),
            Operator::EndsWith => hay.to_lowercase().ends_with(&needle.to_lowercase()),
            _ => false,
        },
        (Value::Int(n), FieldValue::Num(v)) => match c.operator {
            Operator::Is => v == *n,
            Operator::IsNot => v != *n,
            Operator::LessThan => v < *n,
            Operator::GreaterThan => v > *n,
            Operator::InLast => *n >= 0 && v >= now.saturating_sub(*n) && v <= now,
            Operator::InRange => false,
            _ => false,
        },
        (Value::Range(lo, hi), FieldValue::Num(v)) => v >= *lo && v <= *hi,
        (Value::Bool(b), FieldValue::Num(v)) => (*b && v != 0) || (!*b && v == 0),
        // A condition on an absent field matches only "is not" style negatives.
        (_, FieldValue::Absent) => matches!(c.operator, Operator::IsNot | Operator::DoesNotContain),
        _ => false,
    }
}

/// iTunes' `Is` on strings is case-insensitive.
fn eq_str(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

enum FieldValue {
    Str(String),
    Num(i64),
    Absent,
}

fn field_value(f: Field, t: &Track) -> FieldValue {
    let n = |o: Option<u32>| match o {
        Some(x) => FieldValue::Num(x as i64),
        None => FieldValue::Absent,
    };
    match f {
        Field::Podcast => t
            .media
            .is_podcast()
            .ok()
            .flatten()
            .map(|v| FieldValue::Num(i64::from(v)))
            .unwrap_or(FieldValue::Absent),
        Field::MediaKind => t
            .media
            .kind()
            .ok()
            .flatten()
            .map(|v| FieldValue::Str(v.rule_name().into()))
            .unwrap_or(FieldValue::Absent),
        Field::Checked => t
            .media
            .is_checked()
            .ok()
            .flatten()
            .map(|v| FieldValue::Num(i64::from(v)))
            .unwrap_or(FieldValue::Absent),
        Field::Name => non_empty(t.name.as_deref()),
        Field::Artist => non_empty(t.artist.as_deref()),
        Field::Album => non_empty(t.album.as_deref()),
        Field::AlbumArtist => non_empty(t.album_artist.as_deref()),
        Field::Genre => non_empty(t.genre.as_deref()),
        Field::Composer => non_empty(t.composer.as_deref()),
        Field::Kind => non_empty(t.kind.as_deref()),
        Field::Comment => non_empty(t.comment.as_deref()),
        Field::Grouping => non_empty(t.grouping.as_deref()),
        Field::TrackNumber => n(t.track_number),
        Field::DiscNumber => n(t.disc_number),
        Field::Year => match t.year {
            Some(y) => FieldValue::Num(y as i64),
            None => FieldValue::Absent,
        },
        Field::Rating => match t.rating {
            Some(r) => FieldValue::Num(r as i64),
            None => FieldValue::Absent,
        },
        Field::AlbumRating => match t.album_rating {
            Some(r) => FieldValue::Num(r as i64),
            None => FieldValue::Absent,
        },
        Field::PlayCount => n(t.play_count),
        Field::PlayTime => match t.duration_ms {
            Some(d) => FieldValue::Num(d as i64),
            None => FieldValue::Absent,
        },
        Field::Size => match t.size_bytes {
            Some(s) => FieldValue::Num(s as i64),
            None => FieldValue::Absent,
        },
        Field::BitRate => n(t.bit_rate_kbps),
        Field::SampleRate => n(t.sample_rate_hz),
        Field::DateAdded => date_value(t.date_added.as_deref()),
        Field::LastPlayed => date_value(t.play_date_utc.as_deref()),
    }
}

fn non_empty(s: Option<&str>) -> FieldValue {
    match s {
        Some(v) if !v.is_empty() => FieldValue::Str(v.to_string()),
        _ => FieldValue::Absent,
    }
}

/// Normalize the complete timestamp, including its UTC offset.
fn date_value(s: Option<&str>) -> FieldValue {
    s.and_then(date_seconds)
        .map(FieldValue::Num)
        .unwrap_or(FieldValue::Absent)
}

pub(crate) fn date_seconds(s: &str) -> Option<i64> {
    let date = plist::Date::from_xml_format(s).ok()?;
    let time: std::time::SystemTime = date.into();
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).ok(),
        Err(e) => i64::try_from(e.duration().as_secs()).ok().map(|n| -n),
    }
}

/// Recompute supported caches, returning reasons for playlists whose caches remain intact.
pub fn refresh_smart_playlists(library: &mut Library) -> Vec<(crate::model::PlaylistId, String)> {
    refresh_smart_playlists_at(library, now_seconds())
}

/// Refresh supported playlists with one clock snapshot and report retained caches.
pub fn refresh_smart_playlists_at(
    library: &mut Library,
    now: i64,
) -> Vec<(crate::model::PlaylistId, String)> {
    refresh_smart_playlists_at_with_comparator(
        library,
        now,
        &crate::collation::ProvisionalTextComparator,
    )
}

/// Refresh using host collation, preserving the separate membership order.
pub fn refresh_smart_playlists_at_with_comparator(
    library: &mut Library,
    now: i64,
    comparator: &dyn crate::collation::TextComparator,
) -> Vec<(crate::model::PlaylistId, String)> {
    refresh_smart_playlists_at_with_ordering(library, now, comparator, Default::default())
}

/// Refresh using host collation and explicit application preferences.
pub fn refresh_smart_playlists_at_with_ordering(
    library: &mut Library,
    now: i64,
    comparator: &dyn crate::collation::TextComparator,
    preferences: crate::smart_limits::SelectionPreferences,
) -> Vec<(crate::model::PlaylistId, String)> {
    refresh_smart_playlists_at_with_context(library, now, comparator, |_| {
        crate::smart_limits::SelectionContext {
            preferences,
            candidate_item_ids: None,
            random_candidate_order: None,
            random_retention_order: None,
        }
    })
}

/// Host acquisition of the native destination selection-2 order used to budget
/// existing random members. Returning `None` keeps provisional cached-order
/// priority; returning an order that is not a permutation of the cached
/// membership retains that playlist's cache with the reported reason.
pub trait RetentionOrderProvider {
    fn random_retention_order(
        &self,
        playlist: crate::model::PlaylistId,
        cached: &[crate::model::TrackId],
    ) -> Option<Vec<crate::model::TrackId>>;
}

/// Refresh using host collation, preferences and an acquired retention order.
/// The order is collected before evaluation because refresh borrows the library
/// mutably. Acquisition remains host work; this only consumes what a provider
/// supplies and never synthesizes a substitute.
pub fn refresh_smart_playlists_at_with_retention(
    library: &mut Library,
    now: i64,
    comparator: &dyn crate::collation::TextComparator,
    preferences: crate::smart_limits::SelectionPreferences,
    provider: &dyn RetentionOrderProvider,
) -> Vec<(crate::model::PlaylistId, String)> {
    let orders: std::collections::BTreeMap<crate::model::PlaylistId, Vec<crate::model::TrackId>> =
        library
            .playlists
            .iter()
            .filter_map(|(pid, pl)| match &pl.membership {
                Membership::Smart { cached, .. } => provider
                    .random_retention_order(*pid, cached)
                    .map(|order| (*pid, order)),
                _ => None,
            })
            .collect();
    refresh_smart_playlists_at_with_context(library, now, comparator, |pid| {
        crate::smart_limits::SelectionContext {
            preferences,
            candidate_item_ids: None,
            random_candidate_order: None,
            random_retention_order: orders.get(&pid).map(Vec::as_slice),
        }
    })
}

/// Resolve candidate identities and random source order for each destination. Hosts
/// must identify the actual native source; destination item IDs are not a substitute.
pub fn refresh_smart_playlists_at_with_context<'a>(
    library: &mut Library,
    now: i64,
    comparator: &dyn crate::collation::TextComparator,
    context_for_playlist: impl Fn(crate::model::PlaylistId) -> crate::smart_limits::SelectionContext<'a>,
) -> Vec<(crate::model::PlaylistId, String)> {
    let mut updates = Vec::new();
    let mut retained = Vec::new();

    for (pid, pl) in library.playlists.iter() {
        if let Membership::Smart { criteria, cached } = &pl.membership {
            match criteria.evaluate_seeded_at_with_context(
                library,
                now,
                cached,
                fresh_seed(),
                comparator,
                context_for_playlist(*pid),
            ) {
                Ok(resolved) => {
                    // Selection priority decides admission, not the positions of
                    // retained members. The original updater removes evictions
                    // and appends admissions while leaving survivors in place.
                    let mut admitted: std::collections::BTreeSet<_> =
                        resolved.iter().copied().collect();
                    let mut items: Vec<_> = cached
                        .iter()
                        .copied()
                        .filter(|id| admitted.remove(id))
                        .collect();
                    items.extend(resolved.into_iter().filter(|id| admitted.remove(id)));
                    updates.push((*pid, items));
                }
                Err(reason) => retained.push((*pid, reason)),
            }
        }
    }

    for (pid, items) in updates {
        if let Some(pl) = library.playlists.get_mut(&pid) {
            if let Membership::Smart { cached, .. } = &mut pl.membership {
                *cached = items;
            }
        }
    }
    retained
}
