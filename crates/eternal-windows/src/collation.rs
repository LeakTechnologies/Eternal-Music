use eternal_core::collation::TextComparator;
use std::cmp::Ordering;

#[link(name = "kernel32")]
extern "system" {
    fn GetStringTypeW(kind: u32, text: *const u16, length: i32, types: *mut u16) -> i32;
    fn CompareStringW(
        locale: u32,
        flags: u32,
        left: *const u16,
        left_len: i32,
        right: *const u16,
        right_len: i32,
    ) -> i32;
    fn GetLastError() -> u32;
    #[cfg(test)]
    fn GetUserDefaultLCID() -> u32;
}

/// Recovered ordinary iTunes 11 comparison using the Windows user's locale.
/// Alternate getter-optimized paths and rule predicates remain outside scope.
/// This adapter does not set or capture the system's locale.
#[derive(Debug, Clone, Copy)]
pub struct Itunes11TextComparator {
    ascii_fast_path: bool,
}

impl Default for Itunes11TextComparator {
    fn default() -> Self {
        Self {
            ascii_fast_path: true,
        }
    }
}

impl Itunes11TextComparator {
    /// Disables the ASCII shortcut, corresponding to the original 0x1d mode.
    pub fn without_ascii_fast_path() -> Self {
        Self {
            ascii_fast_path: false,
        }
    }
}

fn classify(unit: u16) -> u16 {
    if unit < 0x20 {
        return 0x10;
    }
    let mut kind = 0;
    // The pointers address one initialized UTF-16 code unit and one writable word.
    if unsafe { GetStringTypeW(1, &unit, 1, &mut kind) } == 0 {
        return 0;
    }
    for (mask, class) in [(4, 2), (0x10, 4), (0x20, 0x10), (8, 8)] {
        if kind & mask != 0 {
            return class;
        }
    }
    1
}

fn trim_leading(text: &[u16]) -> &[u16] {
    let first = text
        .iter()
        .position(|unit| classify(*unit) & 0x1c == 0)
        .unwrap_or(text.len());
    &text[first..]
}

fn ascii_allowed(unit: u16) -> bool {
    matches!(unit, 0x20 | 0x21 | 0x2e | 0x30..=0x39 | 0x41..=0x5a | 0x61..=0x7a)
}

fn fold_ascii(unit: u16) -> u16 {
    if (0x61..=0x7a).contains(&unit) {
        unit - 0x20
    } else {
        unit
    }
}

fn ascii_compare(left: &[u16], right: &[u16]) -> Option<Ordering> {
    for index in 0..left.len().min(right.len()) {
        let (a, b) = (left[index], right[index]);
        if !ascii_allowed(a) || !ascii_allowed(b) {
            return None;
        }
        let order = fold_ascii(a).cmp(&fold_ascii(b));
        if order != Ordering::Equal {
            if left.get(index + 1).is_some_and(|v| *v >= 0x80)
                || right.get(index + 1).is_some_and(|v| *v >= 0x80)
            {
                return None;
            }
            return Some(order);
        }
    }
    Some(left.len().cmp(&right.len()))
}

impl TextComparator for Itunes11TextComparator {
    fn compare(&self, left: &str, right: &str) -> Ordering {
        let left: Vec<_> = left.encode_utf16().collect();
        let right: Vec<_> = right.encode_utf16().collect();
        let (left, right) = (trim_leading(&left), trim_leading(&right));
        match (left.is_empty(), right.is_empty()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Greater,
            (false, true) => return Ordering::Less,
            _ => {}
        }
        match (classify(left[0]) == 2, classify(right[0]) == 2) {
            (true, false) => return Ordering::Greater,
            (false, true) => return Ordering::Less,
            _ => {}
        }
        if self.ascii_fast_path {
            if let Some(order) = ascii_compare(left, right) {
                return order;
            }
        }
        // Preserve the original unsigned-to-signed WinAPI argument bit pattern.
        let (left_len, right_len) = (left.len() as i32, right.len() as i32);
        // Both UTF-16 allocations live through the synchronous API call. Explicit
        // lengths preserve embedded NUL code units instead of terminating early.
        let result = unsafe {
            CompareStringW(
                0x400,
                0x21001,
                left.as_ptr(),
                left_len,
                right.as_ptr(),
                right_len,
            )
        };
        match result {
            1 => Ordering::Less,
            2 => Ordering::Equal,
            3 => Ordering::Greater,
            _ => {
                if unsafe { GetLastError() } == 0 {
                    Ordering::Less
                } else {
                    Ordering::Equal
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_fixture(name: &str) -> Option<String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../evidence")
            .join(name);
        std::fs::read_to_string(path).ok()
    }

    #[test]
    fn matches_original_itunes_full_text_matrix_in_recorded_locale() {
        let Some(json) = read_fixture("itunes11-text-matrix.json") else {
            eprintln!("Skipping full text matrix: internal evidence fixture not present");
            return;
        };
        check_matrix(&json, Itunes11TextComparator::default());
    }

    #[test]
    fn matches_original_itunes_no_ascii_matrix_in_recorded_locale() {
        let Some(json) = read_fixture("itunes11-text-matrix-no-ascii.json") else {
            eprintln!("Skipping no-ascii matrix: internal evidence fixture not present");
            return;
        };
        check_matrix(&json, Itunes11TextComparator::without_ascii_fast_path());
    }

    fn check_matrix(json: &str, comparator: Itunes11TextComparator) {
        let corpus: serde_json::Value = serde_json::from_str(json).unwrap();
        let expected_locale = corpus["identity"]["user_default_lcid"].as_u64().unwrap() as u32;
        let current_locale = unsafe { GetUserDefaultLCID() };
        if current_locale != expected_locale {
            eprintln!("Skipping exact iTunes matrix: current user LCID {current_locale} differs from recorded LCID {expected_locale}");
            return;
        }
        let strings = corpus["strings"].as_array().unwrap();
        let pairs = corpus["pairs"].as_array().unwrap();
        assert_eq!(pairs.len(), strings.len() * strings.len());
        let mut mismatches = Vec::new();
        for pair in pairs {
            let left = strings[pair[0].as_u64().unwrap() as usize]
                .as_str()
                .unwrap();
            let right = strings[pair[1].as_u64().unwrap() as usize]
                .as_str()
                .unwrap();
            let expected = pair[2].as_i64().unwrap().cmp(&0);
            let actual = comparator.compare(left, right);
            if actual != expected {
                mismatches.push(format!(
                    "{left:?} vs {right:?}: expected {expected:?}, got {actual:?}"
                ));
            }
        }
        assert!(
            mismatches.is_empty(),
            "{} mismatches:\n{}",
            mismatches.len(),
            mismatches.join("\n")
        );
        eprintln!(
            "Matched {} original iTunes comparisons in user LCID {current_locale}",
            pairs.len()
        );
    }

    #[test]
    fn matches_original_itunes_text_corpus_in_recorded_locale() {
        let Some(json) = read_fixture("itunes11-text-comparisons.json") else {
            eprintln!("Skipping text corpus: internal evidence fixture not present");
            return;
        };
        let corpus: serde_json::Value = serde_json::from_str(&json).unwrap();
        let expected_locale = corpus["identity"]["user_default_lcid"].as_u64().unwrap() as u32;
        let current_locale = unsafe { GetUserDefaultLCID() };
        if current_locale != expected_locale {
            eprintln!("Skipping exact iTunes corpus: current user LCID {current_locale} differs from recorded LCID {expected_locale}");
            return;
        }
        let comparator = Itunes11TextComparator::default();
        for case in corpus["cases"].as_array().unwrap() {
            let left = case["left"].as_str().unwrap();
            let right = case["right"].as_str().unwrap();
            let expected = case["result"].as_i64().unwrap().cmp(&0);
            assert_eq!(
                comparator.compare(left, right),
                expected,
                "{left:?} vs {right:?}"
            );
            assert_eq!(
                comparator.compare(right, left),
                case["reverse"].as_i64().unwrap().cmp(&0),
                "reverse {left:?} vs {right:?}"
            );
        }
    }
}
