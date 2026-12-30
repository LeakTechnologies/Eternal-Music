use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::now_string;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistRelation {
    pub relation_id: String,
    pub subject_name: String,
    pub subject_mbid: Option<String>,
    pub relation_kind: String,
    pub related_name: String,
    pub related_mbid: Option<String>,
    pub source: String,
    pub source_url: Option<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub ended: Option<bool>,
    pub attributes: Vec<String>,
    pub confidence: String,
    pub fetched_at: Option<String>,
    pub verified_at: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArtistRelationImportResult {
    pub subject_name: String,
    pub subject_mbid: Option<String>,
    pub imported: usize,
    pub updated: usize,
    pub skipped: usize,
    pub source: String,
}

pub fn upsert_artist_relation(conn: &Connection, rel: &ArtistRelation) -> Result<bool> {
    let attrs = serde_json::to_string(&rel.attributes)?;
    let changed = conn.execute(
        "INSERT INTO artist_relations (
            relation_id, subject_name, subject_mbid, relation_kind, related_name, related_mbid,
            source, source_url, begin_date, end_date, ended, attributes_json, confidence,
            fetched_at, verified_at, notes
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
         ON CONFLICT(relation_id) DO UPDATE SET
            subject_name=excluded.subject_name,
            subject_mbid=COALESCE(excluded.subject_mbid, artist_relations.subject_mbid),
            relation_kind=excluded.relation_kind,
            related_name=excluded.related_name,
            related_mbid=COALESCE(excluded.related_mbid, artist_relations.related_mbid),
            source=excluded.source,
            source_url=COALESCE(excluded.source_url, artist_relations.source_url),
            begin_date=excluded.begin_date,
            end_date=excluded.end_date,
            ended=excluded.ended,
            attributes_json=excluded.attributes_json,
            confidence=excluded.confidence,
            fetched_at=COALESCE(excluded.fetched_at, artist_relations.fetched_at),
            verified_at=COALESCE(excluded.verified_at, artist_relations.verified_at),
            notes=COALESCE(excluded.notes, artist_relations.notes)",
        params![
            rel.relation_id,
            rel.subject_name,
            rel.subject_mbid,
            rel.relation_kind,
            rel.related_name,
            rel.related_mbid,
            rel.source,
            rel.source_url,
            rel.begin_date,
            rel.end_date,
            rel.ended.map(|v| if v { 1i64 } else { 0i64 }),
            attrs,
            rel.confidence,
            rel.fetched_at,
            rel.verified_at,
            rel.notes,
        ],
    )?;
    Ok(changed > 0)
}

pub fn list_all_artist_relations(conn: &Connection) -> Result<Vec<ArtistRelation>> {
    let mut rows = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT relation_id, subject_name, subject_mbid, relation_kind, related_name, related_mbid,
                source, source_url, begin_date, end_date, ended, attributes_json, confidence,
                fetched_at, verified_at, notes
         FROM artist_relations
         ORDER BY subject_name, relation_kind, related_name",
    )?;
    let mapped = stmt.query_map([], |row| {
        let attrs_json: Option<String> = row.get(11)?;
        let ended_i: Option<i64> = row.get(10)?;
        Ok(ArtistRelation {
            relation_id: row.get(0)?,
            subject_name: row.get(1)?,
            subject_mbid: row.get(2)?,
            relation_kind: row.get(3)?,
            related_name: row.get(4)?,
            related_mbid: row.get(5)?,
            source: row.get(6)?,
            source_url: row.get(7)?,
            begin_date: row.get(8)?,
            end_date: row.get(9)?,
            ended: ended_i.map(|v| v != 0),
            attributes: attrs_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
                .unwrap_or_default(),
            confidence: row.get(12)?,
            fetched_at: row.get(13)?,
            verified_at: row.get(14)?,
            notes: row.get(15)?,
        })
    })?;
    for row in mapped {
        rows.push(row?);
    }
    Ok(rows)
}

pub fn list_artist_relations(
    conn: &Connection,
    artist_name: &str,
    artist_mbid: Option<&str>,
) -> Result<Vec<ArtistRelation>> {
    let mut rows = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT relation_id, subject_name, subject_mbid, relation_kind, related_name, related_mbid,
                source, source_url, begin_date, end_date, ended, attributes_json, confidence,
                fetched_at, verified_at, notes
         FROM artist_relations
         WHERE lower(subject_name) = lower(?1)
            OR (?2 IS NOT NULL AND subject_mbid = ?2)
            OR lower(related_name) = lower(?1)
            OR (?2 IS NOT NULL AND related_mbid = ?2)
         ORDER BY relation_kind, related_name, subject_name",
    )?;
    let mapped = stmt.query_map(params![artist_name, artist_mbid], |row| {
        let attrs_json: Option<String> = row.get(11)?;
        let ended_i: Option<i64> = row.get(10)?;
        Ok(ArtistRelation {
            relation_id: row.get(0)?,
            subject_name: row.get(1)?,
            subject_mbid: row.get(2)?,
            relation_kind: row.get(3)?,
            related_name: row.get(4)?,
            related_mbid: row.get(5)?,
            source: row.get(6)?,
            source_url: row.get(7)?,
            begin_date: row.get(8)?,
            end_date: row.get(9)?,
            ended: ended_i.map(|v| v != 0),
            attributes: attrs_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
                .unwrap_or_default(),
            confidence: row.get(12)?,
            fetched_at: row.get(13)?,
            verified_at: row.get(14)?,
            notes: row.get(15)?,
        })
    })?;
    for row in mapped {
        rows.push(row?);
    }
    Ok(rows)
}

pub fn import_musicbrainz_relations_json(
    conn: &Connection,
    json_text: &str,
) -> Result<ArtistRelationImportResult> {
    let v: serde_json::Value =
        serde_json::from_str(json_text).context("parsing MusicBrainz relation JSON")?;
    let subject_name = v["name"]
        .as_str()
        .or_else(|| v["artist"].as_str())
        .unwrap_or_default()
        .trim()
        .to_owned();
    let subject_mbid = v["id"]
        .as_str()
        .or_else(|| v["mbid"].as_str())
        .map(|s| s.to_owned());
    let fetched_at = Some(now_string());
    let source_url = subject_mbid
        .as_ref()
        .map(|id| format!("https://musicbrainz.org/ws/2/artist/{id}?inc=artist-rels&fmt=json"));
    let mut result = ArtistRelationImportResult {
        subject_name: subject_name.clone(),
        subject_mbid: subject_mbid.clone(),
        source: "musicbrainz".to_owned(),
        ..Default::default()
    };
    if subject_name.is_empty() {
        anyhow::bail!("MusicBrainz relation JSON missing artist name");
    }

    if v.get("members").is_some() || v.get("member_of").is_some() {
        import_side(
            conn,
            &v,
            "members",
            "has_member",
            &subject_name,
            subject_mbid.as_deref(),
            source_url.as_deref(),
            fetched_at.as_deref(),
            &mut result,
        )?;
        import_side(
            conn,
            &v,
            "member_of",
            "member_of",
            &subject_name,
            subject_mbid.as_deref(),
            source_url.as_deref(),
            fetched_at.as_deref(),
            &mut result,
        )?;
    } else if let Some(rels) = v["relations"].as_array() {
        import_raw_musicbrainz_relations(
            conn,
            rels,
            &subject_name,
            subject_mbid.as_deref(),
            source_url.as_deref(),
            fetched_at.as_deref(),
            &mut result,
        )?;
    }
    Ok(result)
}

fn import_raw_musicbrainz_relations(
    conn: &Connection,
    rels: &[serde_json::Value],
    subject_name: &str,
    subject_mbid: Option<&str>,
    source_url: Option<&str>,
    fetched_at: Option<&str>,
    result: &mut ArtistRelationImportResult,
) -> Result<()> {
    for rel in rels {
        let rel_type = rel["type"].as_str().unwrap_or_default();
        if !rel_type.eq_ignore_ascii_case("member of band") {
            continue;
        }
        let other = rel["artist"]["name"].as_str().unwrap_or_default().trim();
        if other.is_empty() {
            result.skipped += 1;
            continue;
        }
        let related_mbid = rel["artist"]["id"].as_str().map(|s| s.to_owned());
        let begin_date = rel["begin"].as_str().map(|s| s.to_owned());
        let end_date = rel["end"].as_str().map(|s| s.to_owned());
        let ended = rel["ended"].as_bool();
        let direction = rel["direction"].as_str().unwrap_or_default();
        let attributes = rel["attributes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_owned()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // On a group artist, member relations are usually direction=backward.
        // On a person artist, member-of-band is usually direction=forward.
        let relation_kind = if direction == "backward" {
            "has_member"
        } else {
            "member_of"
        };
        let relation_id = stable_relation_id(
            "musicbrainz",
            subject_mbid,
            subject_name,
            relation_kind,
            related_mbid.as_deref(),
            other,
        );
        let rel_row = ArtistRelation {
            relation_id,
            subject_name: subject_name.to_owned(),
            subject_mbid: subject_mbid.map(|s| s.to_owned()),
            relation_kind: relation_kind.to_owned(),
            related_name: other.to_owned(),
            related_mbid,
            source: "musicbrainz".to_owned(),
            source_url: source_url.map(|s| s.to_owned()),
            begin_date,
            end_date,
            ended,
            attributes,
            confidence: "imported".to_owned(),
            fetched_at: fetched_at.map(|s| s.to_owned()),
            verified_at: None,
            notes: Some(
                "Imported from MusicBrainz artist-rels; review before treating as curated fact."
                    .to_owned(),
            ),
        };
        let existed: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM artist_relations WHERE relation_id = ?1",
                params![rel_row.relation_id],
                |row| row.get(0),
            )
            .optional()?;
        upsert_artist_relation(conn, &rel_row)?;
        if existed.is_some() {
            result.updated += 1;
        } else {
            result.imported += 1;
        }
    }
    Ok(())
}

fn import_side(
    conn: &Connection,
    v: &serde_json::Value,
    field: &str,
    relation_kind: &str,
    subject_name: &str,
    subject_mbid: Option<&str>,
    source_url: Option<&str>,
    fetched_at: Option<&str>,
    result: &mut ArtistRelationImportResult,
) -> Result<()> {
    let Some(items) = v[field].as_array() else {
        return Ok(());
    };
    for item in items {
        let related_name = item["name"].as_str().unwrap_or_default().trim();
        if related_name.is_empty() {
            result.skipped += 1;
            continue;
        }
        let related_mbid = item["mbid"].as_str().map(|s| s.to_owned());
        let begin_date = item["begin"].as_str().map(|s| s.to_owned());
        let end_date = item["end"].as_str().map(|s| s.to_owned());
        let ended = item["ended"].as_bool();
        let attributes = item["attributes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_owned()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let relation_id = stable_relation_id(
            "musicbrainz",
            subject_mbid,
            subject_name,
            relation_kind,
            related_mbid.as_deref(),
            related_name,
        );
        let rel = ArtistRelation {
            relation_id,
            subject_name: subject_name.to_owned(),
            subject_mbid: subject_mbid.map(|s| s.to_owned()),
            relation_kind: relation_kind.to_owned(),
            related_name: related_name.to_owned(),
            related_mbid,
            source: "musicbrainz".to_owned(),
            source_url: source_url.map(|s| s.to_owned()),
            begin_date,
            end_date,
            ended,
            attributes,
            confidence: "imported".to_owned(),
            fetched_at: fetched_at.map(|s| s.to_owned()),
            verified_at: None,
            notes: Some(
                "Imported from MusicBrainz artist-rels; review before treating as curated fact."
                    .to_owned(),
            ),
        };
        let existed: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM artist_relations WHERE relation_id = ?1",
                params![rel.relation_id],
                |row| row.get(0),
            )
            .optional()?;
        upsert_artist_relation(conn, &rel)?;
        if existed.is_some() {
            result.updated += 1;
        } else {
            result.imported += 1;
        }
    }
    Ok(())
}

fn stable_relation_id(
    source: &str,
    subject_mbid: Option<&str>,
    subject_name: &str,
    kind: &str,
    related_mbid: Option<&str>,
    related_name: &str,
) -> String {
    // Prefer MBIDs for stability; fall back to normalized names.
    let subject = subject_mbid
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| subject_name.trim().to_ascii_lowercase());
    let related = related_mbid
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| related_name.trim().to_ascii_lowercase());
    // Simple stable FNV-1a 64-bit hash rendered as hex; no extra deps.
    let key = format!("{source}\0{subject}\0{kind}\0{related}");
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in key.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("ar-{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch(crate::KNOWLEDGE_SCHEMA).expect("schema");
        conn
    }

    #[test]
    fn imports_musicbrainz_relations_idempotently() {
        let conn = setup();
        let json = r#"{
          "artist":"aespa","mbid":"b51c672b-85e0-48fe-8648-470a2422229f",
          "members":[{"name":"KARINA","mbid":"k1","ended":false,"begin":"2020-10-25","end":null,"direction":"backward","attributes":["original"]}],
          "member_of":[]
        }"#;
        let first = import_musicbrainz_relations_json(&conn, json).expect("import");
        let second = import_musicbrainz_relations_json(&conn, json).expect("import2");
        assert_eq!(first.imported, 1);
        assert_eq!(first.skipped, 0);
        assert_eq!(second.imported, 0);
        assert_eq!(second.updated, 1);
        let rows =
            list_artist_relations(&conn, "aespa", Some("b51c672b-85e0-48fe-8648-470a2422229f"))
                .expect("list");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].related_name, "KARINA");
        assert_eq!(rows[0].relation_kind, "has_member");
        assert_eq!(rows[0].source, "musicbrainz");
        assert_eq!(rows[0].source_url.as_deref(), Some("https://musicbrainz.org/ws/2/artist/b51c672b-85e0-48fe-8648-470a2422229f?inc=artist-rels&fmt=json"));
    }
}
