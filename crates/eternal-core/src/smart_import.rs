//! Translate decoded rule data into the domain model. Unsupported semantics stay
//! visible and keep the imported cache; no playlist name selects special behavior.
use crate::model::{Condition, Field, ImportedSmartCriteria, Operator, Rule, SmartCriteria, Value};
use serde_json::Value as Json;

pub fn import(info: &[u8], bytes: &[u8]) -> SmartCriteria {
    let mut source = ImportedSmartCriteria {
        smart_info: info.to_vec(),
        smart_criteria: bytes.to_vec(),
        decoded: None,
        live_update: false,
        only_checked: false,
        diagnostics: Vec::new(),
    };
    let limit = match crate::smart_limits::SmartLimit::from_info(info) {
        Ok(limit) => limit,
        Err(reason) => {
            source.diagnostics.push(reason);
            None
        }
    };
    let root = match crate::smart_criteria::decode_for_import(info, bytes) {
        Ok(decoded) => {
            source.live_update = decoded.live_update;
            source.only_checked = decoded.only_checked;
            source.decoded = decoded.tree.clone();
            if !decoded.live_update {
                source.diagnostics.push("Live updating is disabled".into());
            }
            match decoded.tree {
                Some(tree) => convert(&tree, &mut source.diagnostics),
                // Match Rules is off: apply selection/limits to all eligible tracks.
                None => Rule::All(Vec::new()),
            }
        }
        Err(reason) => {
            source.diagnostics.push(reason.clone());
            Rule::Unsupported(reason)
        }
    };
    SmartCriteria {
        root,
        limit,
        imported: Some(source),
    }
}

fn convert(tree: &Json, diagnostics: &mut Vec<String>) -> Rule {
    for (key, all) in [("and", true), ("or", false)] {
        if let Some(rules) = tree.get(key).and_then(Json::as_array) {
            let rules = rules.iter().map(|r| convert(r, diagnostics)).collect();
            return if all {
                Rule::All(rules)
            } else {
                Rule::Any(rules)
            };
        }
    }
    match condition(tree) {
        Ok(rule) => rule,
        Err(reason) => {
            diagnostics.push(reason.clone());
            Rule::Unsupported(reason)
        }
    }
}

fn condition(tree: &Json) -> Result<Rule, String> {
    let name = tree["field"].as_str().ok_or("Missing rule field")?;
    if name == "PlaylistPersistentID" {
        if tree["type"] != "playlist" {
            return Err("Invalid playlist reference type".into());
        }
        let id = tree["value"]
            .as_str()
            .ok_or("Invalid playlist persistent ID")?
            .trim()
            .to_ascii_uppercase();
        if id.len() != 16 || !id.chars().all(|character| character.is_ascii_hexdigit()) {
            return Err("Invalid playlist persistent ID".into());
        }
        return match tree["operator"].as_str() {
            Some("is") => Ok(Rule::Playlist(id)),
            Some("is not") => Ok(Rule::Not(Box::new(Rule::Playlist(id)))),
            _ => Err("Unsupported playlist reference operator".into()),
        };
    }
    let field = match name {
        "Podcast" => Field::Podcast,
        "MediaKind" => Field::MediaKind,
        "Checked" => Field::Checked,
        "Name" => Field::Name,
        "Artist" => Field::Artist,
        "Album" => Field::Album,
        "AlbumArtist" => Field::AlbumArtist,
        "Genre" => Field::Genre,
        "Composer" => Field::Composer,
        "Kind" => Field::Kind,
        "Comments" => Field::Comment,
        "Grouping" => Field::Grouping,
        "TrackNumber" => Field::TrackNumber,
        "DiskNumber" => Field::DiscNumber,
        "Year" => Field::Year,
        "Rating" => Field::Rating,
        "Plays" => Field::PlayCount,
        "BitRate" => Field::BitRate,
        "SampleRate" => Field::SampleRate,
        "DateAdded" => Field::DateAdded,
        "LastPlayed" => Field::LastPlayed,
        "Skips" | "LastSkipped" => {
            return Err(format!(
                "Skip criteria are not evaluated yet (KI-026): {name}"
            ))
        }
        // Size/duration use format-specific units not yet verified by membership
        // comparisons.
        "Size" | "Duration" => {
            return Err(format!(
                "Format-specific size/duration rule units are not verified yet: {name}"
            ))
        }
        _ => return Err(format!("Unsupported field: {name}")),
    };
    let op = tree["operator"].as_str().ok_or("Missing rule operator")?;
    if field == Field::MediaKind
        && (tree["type"] != "mediakind"
            || tree["value"]
                .as_str()
                .and_then(crate::media::MediaKind::from_rule_name)
                .is_none()
            || !matches!(op, "is" | "is not"))
    {
        return Err("Unsupported media-kind value or operator".into());
    }
    if field == Field::MediaKind {
        let kind =
            crate::media::MediaKind::from_rule_name(tree["value"].as_str().unwrap()).unwrap();
        if tree["value_id"].as_u64() != Some(u64::from(kind.criterion_id())) {
            return Err("Unsupported composite media-kind mask".into());
        }
    }
    let (operator, negate) = match op {
        "is" => (Operator::Is, false),
        "is not" => (Operator::IsNot, false),
        "like" => (Operator::Contains, false),
        "not like" => (Operator::DoesNotContain, false),
        "starts with" => (Operator::BeginsWith, false),
        "ends with" => (Operator::EndsWith, false),
        "greater than" | "is after" => (Operator::GreaterThan, false),
        "less than" | "is before" => (Operator::LessThan, false),
        "between" | "is in the range" => (Operator::InRange, false),
        "is not in the range" => (Operator::InRange, true),
        "is in the last" => (Operator::InLast, false),
        "is not in the last" => (Operator::InLast, true),
        _ => return Err(format!("Unsupported operator: {op}")),
    };
    // The reference decoder exposes stars while Track retains iTunes' 0..100 scale.
    let number = |v: &Json| -> Result<i64, String> {
        if field == Field::Rating {
            let raw = v.as_f64().ok_or("Invalid rating operand")? * 20.0;
            if !(0.0..=100.0).contains(&raw) || (raw - raw.round()).abs() > 1e-8 {
                return Err("Invalid rating threshold".into());
            }
            return Ok(raw.round() as i64);
        }
        let n = v
            .as_i64()
            .ok_or_else(|| format!("Invalid operand for {name}"))?;
        Ok(n)
    };
    let value = match tree["type"].as_str() {
        Some("string" | "mediakind") => Value::Str(
            tree["value"]
                .as_str()
                .ok_or("Invalid string operand")?
                .into(),
        ),
        Some("boolean") if field == Field::Checked => {
            Value::Bool(tree["value"].as_bool().ok_or("Invalid checked operand")?)
        }
        Some("int" | "date") => {
            if let Some(range) = tree["value"].as_array() {
                if range.len() != 2 {
                    return Err("Invalid range operand".into());
                }
                Value::Range(number(&range[0])?, number(&range[1])?)
            } else {
                Value::Int(number(&tree["value"])?)
            }
        }
        _ => return Err(format!("Unsupported operand type for {name}")),
    };
    let rule = Rule::Condition(Condition {
        field,
        operator,
        value,
    });
    Ok(if negate {
        Rule::Not(Box::new(rule))
    } else {
        rule
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn playlist_references_preserve_operator_and_validate_the_persistent_id() {
        let positive = condition(&json!({
            "field": "PlaylistPersistentID",
            "type": "playlist",
            "operator": "is",
            "value": "11ccd9014365426d"
        }))
        .unwrap();
        assert_eq!(positive, Rule::Playlist("11CCD9014365426D".into()));
        let negative = condition(&json!({
            "field": "PlaylistPersistentID",
            "type": "playlist",
            "operator": "is not",
            "value": "11CCD9014365426D"
        }))
        .unwrap();
        assert_eq!(
            negative,
            Rule::Not(Box::new(Rule::Playlist("11CCD9014365426D".into())))
        );
        for invalid in ["1234", "GGGGGGGGGGGGGGGG", ""] {
            assert!(condition(&json!({
                "field": "PlaylistPersistentID",
                "type": "playlist",
                "operator": "is",
                "value": invalid
            }))
            .is_err());
        }
        assert!(condition(&json!({
            "field": "PlaylistPersistentID",
            "type": "playlist",
            "operator": "contains",
            "value": "11CCD9014365426D"
        }))
        .is_err());
    }

    #[test]
    fn known_unverified_fields_report_why_they_are_unsupported() {
        for (field, expected) in [
            ("Skips", "KI-026"),
            ("LastSkipped", "KI-026"),
            ("Size", "size/duration"),
            ("Duration", "size/duration"),
        ] {
            let error = condition(&json!({
                "field": field,
                "type": "int",
                "operator": "greater than",
                "value": 1
            }))
            .unwrap_err();
            assert!(
                error.contains(expected),
                "{field} error should mention {expected}: {error}"
            );
        }
    }
}
