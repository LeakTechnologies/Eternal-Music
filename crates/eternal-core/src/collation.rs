//! Text comparison is supplied by the host when platform parity is required.
use std::cmp::Ordering;

/// Comparisons must be deterministic and form a consistent ordering throughout
/// one evaluation. This boundary covers selection keys, not rule predicates.
pub trait TextComparator {
    fn compare(&self, left: &str, right: &str) -> Ordering;
}

/// Historical portable fallback, not iTunes locale collation.
pub struct ProvisionalTextComparator;

impl TextComparator for ProvisionalTextComparator {
    fn compare(&self, left: &str, right: &str) -> Ordering {
        left.to_lowercase().cmp(&right.to_lowercase())
    }
}
