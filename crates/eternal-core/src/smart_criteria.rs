//! Decode iTunes `Smart Criteria` payloads into a structured rule tree.
//!
//! A smart playlist in the iTunes XML carries two base64 blobs:
//!
//! * `Smart Info` — flags plus any result limit
//! * `Smart Criteria` — the rule tree
//!
//! `Smart Criteria` is a byte-oriented format with no length prefix per rule, so
//! decoding walks a cursor from the `FIELD` anchor. Rules may be nested: a field
//! byte of zero introduces a subexpression that owns exactly `N` following
//! rules and carries its own and/or selector. Nesting therefore needs a stack,
//! which is what [`Levels`] models.
//!
//! `decode` preserves the historical reference decoder's behavior, including its
//! lossy low-byte string handling. Production imports use `decode_for_import`,
//! which validates record lengths and reads complete UTF-16BE strings.
//!
//! The layout, field identifiers and operator semantics follow the MIT-licensed
//! `cvzi/itunes_smartplaylist` reference decoder (itself derived from Banshee's
//! iTunes import plugin by Scott Peterson). The field tables in
//! [`crate::smart_fields`] are generated from it; this module is an independent
//! implementation, verified against it by differential test over 400 real
//! playlists (394 from a reference library, 6 from the user's iTunes 11).
//!
//! Nothing here interprets the rules against tracks; see [`crate::smart`].

use serde_json::{json, Map, Value as Json};

use crate::smart_fields::*;

const MEDIA_KIND: ListSpec = ListSpec {
    field: "MediaKind",
    ty: "mediakind",
    names: MEDIA_KIND_NAMES,
};
const ICLOUD_STATUS: ListSpec = ListSpec {
    field: "iCloudStatus",
    ty: "cloud",
    names: ICLOUD_STATUS_NAMES,
};
const LOVE_STATUS: ListSpec = ListSpec {
    field: "Love",
    ty: "love",
    names: LOVE_STATUS_NAMES,
};
const LOCATION_KIND: ListSpec = ListSpec {
    field: "Location",
    ty: "location",
    names: LOCATION_KIND_NAMES,
};

/// Absolute offset of the tree's top-level and/or selector.
const LOGIC_TYPE: usize = 15;

/// Absolute offset of the first rule's field byte.
const FIELD: usize = 139;

/// Offsets relative to a rule's field byte.
mod rel {
    pub const LOGIC_SIGN: usize = 1;
    pub const LOGIC_RULE: usize = 4;
    pub const STRING: usize = 54;
    pub const INT_A: usize = 57;
    pub const INT_B: usize = INT_A + 24;
    pub const SUB_INT: usize = 61;
    pub const SUB_LOGIC_TYPE: usize = 68;
    pub const TIME_VALUE: usize = 65;
    pub const TIME_MULTIPLE: usize = 73;
    /// Cursor advance past a normal rule.
    pub const RULE_LENGTH: usize = 67;
    /// Cursor advance past a subexpression header.
    pub const SUBEXPRESSION_LENGTH: usize = 192;
}

/// LogicSign: direction of a rule.
mod sign {
    pub const INT_POSITIVE: u8 = 0x00;
    pub const STRING_POSITIVE: u8 = 0x01;
}

/// LogicRule: comparison kind.
mod rule {
    pub const IS: u8 = 0x01;
    pub const CONTAINS: u8 = 0x02;
    pub const STARTS: u8 = 0x04;
    pub const ENDS: u8 = 0x08;
    pub const GREATER: u8 = 0x10;
    pub const LESS: u8 = 0x40;
    pub const OTHER: u8 = 0x00;
}

/// Open rule-tree levels. Level 0 is the playlist's root list; each nested
/// subexpression pushes a level that is wrapped and attached on pop.
struct Levels {
    lists: Vec<Vec<Json>>,
    ops: Vec<&'static str>,
    counts: Vec<usize>,
}

impl Levels {
    fn new() -> Self {
        Levels {
            lists: vec![Vec::new()],
            ops: Vec::new(),
            counts: Vec::new(),
        }
    }

    fn push_rule(&mut self, rule: Json) {
        self.lists.last_mut().expect("root level").push(rule);
    }

    /// Begin a nested group owning `count` rules.
    fn open_group(&mut self, op: &'static str, count: usize) {
        self.ops.push(op);
        self.counts.push(count);
        self.lists.push(Vec::new());
    }

    /// Account for the rule about to be decoded: a group whose budget is spent
    /// closes (at most one per rule, matching the reference), otherwise the
    /// innermost group's budget is consumed.
    fn settle(&mut self) {
        match self.counts.last().copied() {
            Some(0) => self.close_group(),
            Some(_) => {
                if let Some(c) = self.counts.last_mut() {
                    *c -= 1;
                }
            }
            None => {}
        }
    }

    fn close_group(&mut self) {
        let op = self.ops.pop().unwrap_or("and");
        self.counts.pop();
        let done = self.lists.pop().unwrap_or_default();
        self.push_rule(json!({ op: done }));
    }

    /// Close everything that is still open.
    fn finish(&mut self) {
        while !self.counts.is_empty() {
            self.close_group();
        }
    }
}

/// A decoded smart playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedCriteria {
    /// Root rule tree, e.g. `{"and": [ ... ]}`. `None` when there are no rules.
    pub tree: Option<Json>,
    pub live_update: bool,
    pub only_checked: bool,
}

/// Strict import route. The reference-compatible `decode` is deliberately
/// permissive; partial trees must never be used to refresh real membership.
pub fn decode_for_import(info: &[u8], criteria: &[u8]) -> Result<DecodedCriteria, String> {
    if info.len() != 112 || info[..3].iter().any(|b| *b > 1) || info[12] > 1 || info[13] > 1 {
        return Err("Missing or invalid Smart Info flags".into());
    }
    if criteria.len() > 4 * 1024 * 1024 {
        return Err("Smart Criteria exceeds the import size limit".into());
    }
    let tree = if info[1] == 1 {
        Some(strict_group(criteria, 0)?)
    } else {
        None
    };
    Ok(DecodedCriteria {
        tree,
        live_update: info[0] == 1,
        only_checked: info[12] == 1,
    })
}

fn strict_group(bytes: &[u8], depth: usize) -> Result<Json, String> {
    if depth > 32 || bytes.len() < 136 || bytes.get(..8) != Some(b"SLst\0\x01\0\x01") {
        return Err("Invalid, truncated or excessively nested Smart Criteria header".into());
    }
    let count = uint(bytes, 8).ok_or("Missing rule count")? as usize;
    let logic = uint(bytes, 12).ok_or("Missing group operator")?;
    if count > 10_000 || logic > 1 {
        return Err("Unsupported group operator or excessive rule count".into());
    }
    let mut cursor = 136usize;
    let mut rules = Vec::new();
    for _ in 0..count {
        let header = bytes
            .get(cursor..cursor + 56)
            .ok_or("Truncated rule header")?;
        let size = uint(header, 52).ok_or("Missing rule size")? as usize;
        let end = cursor
            .checked_add(56)
            .and_then(|n| n.checked_add(size))
            .ok_or("Rule size overflow")?;
        let record = bytes.get(cursor..end).ok_or("Truncated rule payload")?;
        let id = uint(header, 0).ok_or("Missing rule field")?;
        let value = if id == 0 {
            strict_group(&record[56..], depth + 1)?
        } else if id <= u8::MAX as u32 && StringField::from_id(id as u8).is_some() {
            if !size.is_multiple_of(2) {
                return Err("Truncated UTF-16 string rule".into());
            }
            let units: Vec<u16> = record[56..]
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            let text = String::from_utf16(&units).map_err(|_| "Invalid UTF-16 string rule")?;
            let sign = record[4];
            let logic = record[7];
            if !matches!(sign, 1 | 3) {
                return Err("Unsupported string sign".into());
            }
            let operator = match (logic, sign) {
                (1, 1) => "is",
                (1, 3) => "is not",
                (2, 1) => "like",
                (2, 3) => "not like",
                (4, 1) => "starts with",
                (8, 1) => "ends with",
                _ => return Err("Unsupported string operator".into()),
            };
            json!({"field": field_name_string(StringField::from_id(id as u8).unwrap()),
                "type": "string", "operator": operator, "value": text})
        } else {
            if id > u8::MAX as u32 || size != 68 {
                return Err(format!("Unsupported field or payload size: {id:#x}"));
            }
            let mut levels = Levels::new();
            let _ = decode_rule(record, 3, &mut levels);
            if levels.lists[0].len() != 1 {
                return Err(format!("Unsupported field/operator: {id:#x}"));
            }
            let mut rule = levels.lists[0].pop().unwrap();
            if id == MediaKindField::MediaKind as u32 {
                // Some composite masks share a display label with a simple kind.
                // Retain the operand so the evaluator can reject unsupported masks.
                rule["value_id"] = json!(uint(record, 60).unwrap());
            }
            if id == IntField::Rating as u32 {
                // Preserve thresholds such as >79 (at least four stars); the
                // historical decoder floors these to >3 and changes membership.
                let stars = |at| {
                    let raw = uint(record, at).unwrap();
                    if raw.is_multiple_of(20) {
                        json!(raw / 20)
                    } else {
                        json!(f64::from(raw) / 20.0)
                    }
                };
                rule["value"] = if rule["value"].is_array() {
                    json!([stars(60), stars(84)])
                } else {
                    stars(60)
                };
            }
            rule
        };
        rules.push(value);
        cursor = end;
    }
    if cursor != bytes.len() {
        return Err("Rule count does not cover the complete payload".into());
    }
    Ok(json!({if logic == 1 { "or" } else { "and" }: rules}))
}

/// Big-endian u32.
fn uint(criteria: &[u8], at: usize) -> Option<u32> {
    let s = criteria.get(at..at + 4)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

/// Ratings are stored 0–100 and read as stars.
fn uint_scaled(criteria: &[u8], at: usize, is_rating: bool) -> Option<i64> {
    let raw = uint(criteria, at)? as i64;
    Some(if is_rating { raw / 20 } else { raw })
}

/// Relative-date counts are stored bit-inverted and biased by one.
fn inverted_uint(criteria: &[u8], at: usize) -> Option<u64> {
    let s = criteria.get(at..at + 4)?;
    let inverted = u32::from_be_bytes([!s[0], !s[1], !s[2], !s[3]]);
    Some(u64::from(inverted).wrapping_add(1))
}

fn operator_from_logic_type(b: u8) -> &'static str {
    match b {
        1 => "or",
        _ => "and",
    }
}

/// Render Unix seconds as `YYYY-MM-DDTHH:MM:SSZ`, matching the reference's
/// `_dateString`. Used only for the human-readable `value_date` alongside date
/// rules; the authoritative value is the numeric `value`.
fn format_unix_utc(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);

    // civil_from_days (Howard Hinnant): days since 1970-01-01 -> y/m/d.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };

    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

fn lookup(table: &[(u32, &str)], id: u32) -> String {
    table
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, v)| (*v).to_string())
        .unwrap_or_else(|| format!("UnknownValue[{id}]"))
}

/// Walk the criteria blob and build the rule tree.
///
/// Malformed or truncated input stops the walk rather than panicking; whatever
/// was decoded up to that point is still returned.
pub fn decode(info: &[u8], criteria: &[u8]) -> DecodedCriteria {
    let live_update = info.first().copied() == Some(1);
    let only_checked = info.get(12).copied() == Some(1);
    let matches = info.get(1).copied() == Some(1);

    if !matches {
        return DecodedCriteria {
            tree: None,
            live_update,
            only_checked,
        };
    }

    let root_op = operator_from_logic_type(criteria.get(LOGIC_TYPE).copied().unwrap_or(0));
    let mut levels = Levels::new();

    let mut offset = FIELD;
    let mut guard = 0usize;
    loop {
        guard += 1;
        if guard > 200_000 {
            break; // malformed input must not spin
        }
        if offset >= criteria.len() {
            break;
        }

        levels.settle();

        let Some(next) = decode_rule(criteria, offset, &mut levels) else {
            break;
        };
        offset = next;
    }

    levels.finish();
    let root = levels.lists.pop().unwrap_or_default();
    let tree = if root.is_empty() {
        None
    } else {
        let mut m = Map::new();
        m.insert(root_op.to_string(), Json::Array(root));
        Some(Json::Object(m))
    };

    DecodedCriteria {
        tree,
        live_update,
        only_checked,
    }
}

/// Cursor advance implied by the rule at `offset`.
fn next_offset(criteria: &[u8], offset: usize) -> usize {
    match criteria.get(offset).copied() {
        Some(0) => offset + rel::SUBEXPRESSION_LENGTH,
        Some(_) => offset + rel::INT_A + rel::RULE_LENGTH,
        None => offset,
    }
}

/// Decode one rule at `offset`, returning the next cursor position, or `None`
/// when the walk should stop.
///
/// Each rule kind advances the cursor itself: a normal rule by a fixed stride
/// from its integer operand, a subexpression by its own larger stride, and a
/// string by however far it scanned to its terminator (which is what allows
/// consecutive string values to form one run of rules).
fn decode_rule(criteria: &[u8], offset: usize, levels: &mut Levels) -> Option<usize> {
    let id = *criteria.get(offset)?;
    let sign = *criteria.get(offset + rel::LOGIC_SIGN)?;
    let logic = *criteria.get(offset + rel::LOGIC_RULE)?;
    let int_a = offset + rel::INT_A;

    if let Some(field) = StringField::from_id(id) {
        return decode_string(
            criteria,
            offset,
            field_name_string(field),
            sign,
            logic,
            levels,
        );
    }
    if let Some(field) = IntField::from_id(id) {
        decode_int(
            criteria,
            offset,
            field_name_int(field),
            sign,
            logic,
            int_a,
            levels,
        );
    } else if let Some(field) = DateField::from_id(id) {
        decode_date(
            criteria,
            offset,
            field_name_date(field),
            sign,
            logic,
            int_a,
            levels,
        );
    } else if let Some(field) = BooleanField::from_id(id) {
        decode_bool(
            criteria,
            offset,
            field_name_bool(field),
            sign,
            logic,
            levels,
        );
    } else if let Some(_field) = MediaKindField::from_id(id) {
        decode_list(criteria, &MEDIA_KIND, sign, logic, int_a, levels);
    } else if let Some(_field) = CloudField::from_id(id) {
        decode_list(criteria, &ICLOUD_STATUS, sign, logic, int_a, levels);
    } else if let Some(_field) = LoveField::from_id(id) {
        decode_list(criteria, &LOVE_STATUS, sign, logic, int_a, levels);
    } else if let Some(_field) = LocationField::from_id(id) {
        decode_list(criteria, &LOCATION_KIND, sign, logic, int_a, levels);
    } else if let Some(field) = PlaylistField::from_id(id) {
        decode_playlist(
            criteria,
            offset,
            field_name_playlist(field),
            sign,
            int_a,
            levels,
        );
    } else if id == 0 {
        let sub_op = operator_from_logic_type(
            criteria
                .get(offset + rel::SUB_LOGIC_TYPE)
                .copied()
                .unwrap_or(0),
        );
        let count = uint(criteria, offset + rel::SUB_INT).unwrap_or(0) as usize;
        levels.open_group(sub_op, count);
    } else {
        // Unknown field identifier: stop, as the reference decoder does.
        return None;
    }

    let next = next_offset(criteria, offset);
    (criteria.len() > next).then_some(next)
}

/// Decode a string rule. Content is the low byte of each UTF-16LE code unit;
/// scanning runs from the string offset to the end of the blob and stops at the
/// first zero low byte that is not the blob's final byte.
fn decode_string(
    criteria: &[u8],
    offset: usize,
    field: &'static str,
    sign: u8,
    logic: u8,
    levels: &mut Levels,
) -> Option<usize> {
    let op = match logic {
        rule::CONTAINS => {
            if sign == sign::STRING_POSITIVE {
                "like"
            } else {
                "not like"
            }
        }
        rule::IS => {
            if sign == sign::STRING_POSITIVE {
                "is"
            } else {
                "is not"
            }
        }
        rule::STARTS => "starts with",
        rule::ENDS => "ends with",
        _ => return None,
    };

    let mut content = String::new();
    let mut on_low_byte = true;
    let mut i = offset + rel::STRING;
    while i < criteria.len() {
        if on_low_byte {
            let b = criteria[i];
            if b == 0 && i != criteria.len() - 1 {
                levels.push_rule(json!({
                    "field": field, "type": "string", "operator": op, "value": content,
                }));
                return Some(i + 2);
            }
            content.push(b as char);
        }
        on_low_byte = !on_low_byte;
        i += 1;
    }
    // Unterminated: the reference still emits what it accumulated, then stops
    // the walk. A blob that ends mid-string therefore contributes one trailing
    // rule.
    levels.push_rule(json!({
        "field": field, "type": "string", "operator": op, "value": content,
    }));
    None
}

fn decode_int(
    criteria: &[u8],
    offset: usize,
    field: &'static str,
    sign: u8,
    logic: u8,
    int_a: usize,
    levels: &mut Levels,
) {
    let is_rating = field == "Rating";
    let emit = |levels: &mut Levels, op: &str, value: Json| {
        levels.push_rule(json!({"field": field, "type": "int", "operator": op, "value": value}));
    };
    let positive = sign == sign::INT_POSITIVE;
    match logic {
        rule::IS => {
            let v = uint_scaled(criteria, int_a, is_rating);
            emit(levels, if positive { "is" } else { "is not" }, json!(v));
        }
        rule::GREATER => {
            let v = uint_scaled(criteria, int_a, is_rating);
            emit(levels, "greater than", json!(v));
        }
        rule::LESS => {
            let v = uint_scaled(criteria, int_a, is_rating);
            emit(levels, "less than", json!(v));
        }
        rule::OTHER => {
            let ranged = criteria.get(offset + rel::LOGIC_SIGN + 2).copied() == Some(1);
            let a = uint_scaled(criteria, int_a, is_rating);
            let b = uint_scaled(criteria, int_a + rel::INT_B - rel::INT_A, is_rating);
            if ranged {
                emit(levels, "between", json!([a, b]));
            } else if a == b {
                emit(levels, if positive { "is" } else { "is not" }, json!(a));
            }
        }
        _ => {}
    }
}

fn decode_bool(
    _criteria: &[u8],
    _offset: usize,
    field: &'static str,
    sign: u8,
    _logic: u8,
    levels: &mut Levels,
) {
    levels.push_rule(json!({
        "field": field,
        "type": "boolean",
        "operator": "is",
        "value": sign != sign::INT_POSITIVE,
    }));
}

/// A field that compares against a fixed table of enumerated values.
struct ListSpec {
    field: &'static str,
    ty: &'static str,
    names: &'static [(u32, &'static str)],
}

fn decode_list(
    criteria: &[u8],
    spec: &ListSpec,
    sign: u8,
    logic: u8,
    int_a: usize,
    levels: &mut Levels,
) {
    let positive = sign == sign::INT_POSITIVE;
    let emit_id = |levels: &mut Levels, id: u32| {
        levels.push_rule(json!({
            "field": spec.field, "type": spec.ty,
            "operator": if positive { "is" } else { "is not" },
            "value": lookup(spec.names, id),
        }));
    };
    match logic {
        rule::IS => emit_id(levels, uint(criteria, int_a).unwrap_or(0)),
        rule::OTHER => {
            let a = uint(criteria, int_a).unwrap_or(0);
            let b = uint(criteria, int_a + rel::INT_B - rel::INT_A).unwrap_or(0);
            if a == b {
                emit_id(levels, a);
            }
        }
        _ => {}
    }
}

fn decode_playlist(
    criteria: &[u8],
    _offset: usize,
    field: &'static str,
    sign: u8,
    int_a: usize,
    levels: &mut Levels,
) {
    let hi = uint(criteria, int_a.saturating_sub(4)).unwrap_or(0);
    let lo = uint(criteria, int_a).unwrap_or(0);
    levels.push_rule(json!({
        "field": field,
        "type": "playlist",
        "operator": if sign == sign::INT_POSITIVE { "is" } else { "is not" },
        "value": format!("{hi:08X}{lo:08X}"),
    }));
}

fn decode_date(
    criteria: &[u8],
    offset: usize,
    field: &'static str,
    sign: u8,
    logic: u8,
    int_a: usize,
    levels: &mut Levels,
) {
    // iTunes dates are seconds since the 1904 Cocoa epoch.
    const COCOA_TO_UNIX: i64 = -2_082_844_800;
    let unix = |at: usize| json!(uint(criteria, at).unwrap_or(0) as i64 + COCOA_TO_UNIX);
    let positive = sign == sign::INT_POSITIVE;

    match logic {
        rule::GREATER => levels.push_rule(json!({
            "field": field, "type": "date", "operator": "is after", "value": unix(int_a),
        })),
        rule::LESS => levels.push_rule(json!({
            "field": field, "type": "date", "operator": "is before", "value": unix(int_a),
        })),
        rule::OTHER => {
            match criteria.get(offset + rel::LOGIC_SIGN + 2).copied().unwrap_or(0) {
                1 => levels.push_rule(json!({
                    "field": field,
                    "type": "date",
                    "operator": if positive { "is in the range" } else { "is not in the range" },
                    "value": [unix(int_a), unix(int_a + rel::INT_B - rel::INT_A)],
                    "value_date": [
                        format_unix_utc(unix(int_a).as_i64().unwrap_or_default()),
                        format_unix_utc(unix(int_a + rel::INT_B - rel::INT_A).as_i64().unwrap_or_default()),
                    ],
                })),
                2 => {
                    let t = inverted_uint(criteria, offset + rel::TIME_VALUE).unwrap_or(0);
                    let multiple = uint(criteria, offset + rel::TIME_MULTIPLE).unwrap_or(0);
                    let human = match multiple {
                        86_400 => format!("{t} days"),
                        604_800 => format!("{t} weeks"),
                        2_628_000 => format!("{t} months"),
                        _ => format!("{multiple}*{t} seconds"),
                    };
                    levels.push_rule(json!({
                        "field": field,
                        "type": "date",
                        "operator": if positive { "is in the last" } else { "is not in the last" },
                        "value": t * u64::from(multiple),
                        "value_date": human,
                    }));
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn field_name_string(f: StringField) -> &'static str {
    match f {
        StringField::Album => "Album",
        StringField::AlbumArtist => "AlbumArtist",
        StringField::Artist => "Artist",
        StringField::Category => "Category",
        StringField::Comments => "Comments",
        StringField::Composer => "Composer",
        StringField::Description => "Description",
        StringField::Genre => "Genre",
        StringField::Grouping => "Grouping",
        StringField::Kind => "Kind",
        StringField::Name => "Name",
        StringField::Show => "Show",
        StringField::SortAlbum => "SortAlbum",
        StringField::SortAlbumartist => "SortAlbumartist",
        StringField::SortComposer => "SortComposer",
        StringField::SortName => "SortName",
        StringField::SortShow => "SortShow",
        StringField::VideoRating => "VideoRating",
    }
}

fn field_name_int(f: IntField) -> &'static str {
    match f {
        IntField::BPM => "BPM",
        IntField::BitRate => "BitRate",
        IntField::Compilation => "Compilation",
        IntField::DiskNumber => "DiskNumber",
        IntField::Duration => "Duration",
        IntField::Plays => "Plays",
        IntField::Podcast => "Podcast",
        IntField::Rating => "Rating",
        IntField::SampleRate => "SampleRate",
        IntField::Season => "Season",
        IntField::Size => "Size",
        IntField::Skips => "Skips",
        IntField::TrackNumber => "TrackNumber",
        IntField::Year => "Year",
    }
}

fn field_name_date(f: DateField) -> &'static str {
    match f {
        DateField::DateAdded => "DateAdded",
        DateField::DateModified => "DateModified",
        DateField::LastPlayed => "LastPlayed",
        DateField::LastSkipped => "LastSkipped",
    }
}

fn field_name_bool(f: BooleanField) -> &'static str {
    match f {
        BooleanField::Checked => "Checked",
        BooleanField::HasArtwork => "HasArtwork",
        BooleanField::Purchased => "Purchased",
    }
}

fn field_name_playlist(_f: PlaylistField) -> &'static str {
    "PlaylistPersistentID"
}
