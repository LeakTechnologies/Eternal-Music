//! Local-clock freshness windows for badges and the timed New & Popular
//! highlight. `date_added` comes from import / XML and release metadata may be
//! a full day, month or year. Partial dates use their whole interval and never
//! invent a more precise day than the metadata contains.

/// New library additions stay marked NEW for two weeks.
pub const NEW_ADDITION_DAYS: i64 = 14;
/// A new release is highlighted or badged for three rolling calendar months.
pub const NEW_RELEASE_MONTHS: u32 = 3;

/// Normalize a trusted metadata date to ISO `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
/// Full timestamps and common tag spellings are accepted; malformed calendar
/// values are rejected rather than clamped or guessed.
pub fn normalize_release_date(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches('\0').trim();
    if raw.is_empty() {
        return None;
    }
    for token in raw.split([';', ',']) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        if let Some(normalized) = parse_date_token(token) {
            return Some(normalized);
        }
    }
    None
}

fn parse_date_token(token: &str) -> Option<String> {
    let bytes = token.as_bytes();
    // Compact numeric forms such as YYYYMMDD (some taggers write 20250729).
    if bytes.len() >= 8 && bytes[..8].iter().all(u8::is_ascii_digit) {
        let year: i32 = token.get(0..4)?.parse().ok()?;
        let month: u32 = token.get(4..6)?.parse().ok()?;
        let day: u32 = token.get(6..8)?.parse().ok()?;
        return valid_calendar_date(year, month, day)
            .then(|| format!("{year:04}-{month:02}-{day:02}"));
    }
    let date_part = token
        .split(['T', 't', ' '])
        .next()
        .unwrap_or_default()
        .trim();
    let parts: Vec<&str> = date_part.split('-').collect();
    match parts.as_slice() {
        [year] if year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()) => {
            let year: i32 = year.parse().ok()?;
            (1000..=9999).contains(&year).then(|| format!("{year:04}"))
        }
        [year, month] if year.len() == 4 && month.len() == 2 => {
            let year: i32 = year.parse().ok()?;
            let month: u32 = month.parse().ok()?;
            ((1000..=9999).contains(&year) && (1..=12).contains(&month))
                .then(|| format!("{year:04}-{month:02}"))
        }
        [year, month, day] if year.len() == 4 && month.len() == 2 && day.len() == 2 => {
            let year: i32 = year.parse().ok()?;
            let month: u32 = month.parse().ok()?;
            let day: u32 = day.parse().ok()?;
            valid_calendar_date(year, month, day).then(|| format!("{year:04}-{month:02}-{day:02}"))
        }
        _ => None,
    }
}

fn valid_calendar_date(year: i32, month: u32, day: u32) -> bool {
    (1000..=9999).contains(&year) && day >= 1 && day <= crate::smart::days_in_month(year, month)
}

/// Whether a normalized release date carries a complete calendar day.
pub fn is_full_release_date(value: &str) -> bool {
    value.len() == 10 && value.as_bytes()[4] == b'-' && value.as_bytes()[7] == b'-'
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// True when a track/album was added to the library within the NEW window.
pub fn is_new_addition(date_added: Option<&str>, now: i64) -> bool {
    let Some(seconds) = date_added.and_then(crate::smart::date_seconds) else {
        return false;
    };
    let earliest = now.saturating_sub(NEW_ADDITION_DAYS * 86_400);
    seconds >= earliest && seconds <= now
}

/// Resolve the most precise release date available from metadata: a normalized
/// release date when present, otherwise the year field. A year-only release is
/// treated as its full calendar-year interval rather than inventing a day.
pub fn effective_release_date(release_date: Option<&str>, year: Option<i32>) -> Option<String> {
    release_date.and_then(normalize_release_date).or_else(|| {
        year.filter(|year| (1000..=9999).contains(year))
            .map(|year| format!("{year:04}"))
    })
}

/// True when a release date at day, month or year precision overlaps the last
/// NEW_RELEASE_MONTHS calendar months. A future day/month/year stays pending
/// until its interval starts, so scheduled releases enter automatically.
pub fn is_new_release(release_date: Option<&str>, now: i64) -> bool {
    is_new_release_with_year(release_date, None, now)
}

/// Like `is_new_release`, falling back to the track's year metadata when no
/// explicit release date is stored.
pub fn is_new_release_with_year(release_date: Option<&str>, year: Option<i32>, now: i64) -> bool {
    effective_release_date(release_date, year)
        .is_some_and(|date| crate::smart::release_within_months(&date, now, NEW_RELEASE_MONTHS))
}

/// Whole days remaining in the two-week highlight timer, at least one while the
/// candidate is still active. `None` once the highlight has expired.
pub fn highlight_days_left(date_added: Option<&str>, now: i64) -> Option<i64> {
    let seconds = date_added.and_then(crate::smart::date_seconds)?;
    if seconds > now || seconds < now.saturating_sub(NEW_ADDITION_DAYS * 86_400) {
        return None;
    }
    let elapsed_days = (now - seconds) / 86_400;
    Some((NEW_ADDITION_DAYS - elapsed_days).clamp(1, NEW_ADDITION_DAYS))
}

/// Convenience clock for callers that do not need an injected timestamp.
pub fn now() -> i64 {
    now_seconds()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xml(seconds: i64) -> String {
        crate::xml_timestamp(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds as u64))
    }

    #[test]
    fn addition_badge_expires_after_fourteen_days() {
        let now = 1_800_000_000;
        assert!(is_new_addition(Some(&xml(now)), now));
        assert!(is_new_addition(Some(&xml(now - 13 * 86_400)), now));
        assert!(is_new_addition(Some(&xml(now - 14 * 86_400)), now));
        assert!(!is_new_addition(Some(&xml(now - 14 * 86_400 - 1)), now));
        assert!(!is_new_addition(Some(&xml(now + 1)), now));
        assert!(!is_new_addition(None, now));
    }

    #[test]
    fn highlight_days_count_down_from_fourteen() {
        let now = 1_800_000_000;
        assert_eq!(highlight_days_left(Some(&xml(now)), now), Some(14));
        assert_eq!(
            highlight_days_left(Some(&xml(now - 13 * 86_400 - 10)), now),
            Some(1)
        );
        assert_eq!(
            highlight_days_left(Some(&xml(now - 14 * 86_400 - 1)), now),
            None
        );
    }

    #[test]
    fn release_dates_normalize_from_common_tag_spellings() {
        assert_eq!(
            normalize_release_date("2026-07-24").as_deref(),
            Some("2026-07-24")
        );
        assert_eq!(
            normalize_release_date("2026-09-18T12:00:00Z").as_deref(),
            Some("2026-09-18")
        );
        assert_eq!(
            normalize_release_date("20250729").as_deref(),
            Some("2025-07-29")
        );
        assert_eq!(
            normalize_release_date("2026-07").as_deref(),
            Some("2026-07")
        );
        assert_eq!(normalize_release_date("2026").as_deref(), Some("2026"));
        assert_eq!(
            normalize_release_date("2025-09-05;2025").as_deref(),
            Some("2025-09-05")
        );
        assert_eq!(normalize_release_date("2026-02-29"), None);
        assert_eq!(normalize_release_date("2026-13-01"), None);
        assert_eq!(normalize_release_date("not-a-date"), None);
        assert!(is_full_release_date("2026-07-24"));
        assert!(!is_full_release_date("2026-07"));
        assert!(!is_full_release_date("2026"));
    }

    fn time_seconds(value: &str) -> i64 {
        let time: std::time::SystemTime = plist::Date::from_xml_format(value).unwrap().into();
        time.duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
    }

    #[test]
    fn release_badge_handles_day_month_and_year_precision() {
        let now = time_seconds("2026-12-25T12:00:00Z");
        assert!(is_new_release(Some("2026-12-25"), now));
        assert!(is_new_release(Some("2026-09-25"), now));
        assert!(!is_new_release(Some("2026-09-24"), now));
        // Month-only dates use the whole month interval.
        assert!(is_new_release(Some("2026-12"), now));
        assert!(is_new_release(Some("2026-09"), now));
        assert!(!is_new_release(Some("2026-08"), now));
        assert!(!is_new_release(Some("2027-01"), now));
        // Year-only dates use the whole year interval.
        assert!(is_new_release(Some("2026"), now));
        assert!(!is_new_release(Some("2025"), now));
        assert!(!is_new_release(Some("2027"), now));
        assert!(!is_new_release(None, now));
        assert_eq!(
            effective_release_date(None, Some(2026)).as_deref(),
            Some("2026")
        );
        assert_eq!(
            effective_release_date(Some("2026-12-20"), Some(2026)).as_deref(),
            Some("2026-12-20")
        );
        assert!(is_new_release_with_year(None, Some(2026), now));
        assert!(is_new_release_with_year(Some("bad-date"), Some(2026), now));
    }

    #[test]
    fn scheduled_and_expiring_partial_releases_follow_the_calendar() {
        let january = time_seconds("2027-01-15T12:00:00Z");
        assert!(is_new_release(Some("2026"), january));
        assert!(is_new_release(Some("2027"), january));
        assert!(is_new_release(Some("2026-10"), january));
        assert!(!is_new_release(Some("2026-09"), january));
        let april = time_seconds("2027-04-01T12:00:00Z");
        assert!(!is_new_release(Some("2026"), april));
    }
}
