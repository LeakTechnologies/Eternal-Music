use std::env;
use std::path::PathBuf;

use eternal_db::{EternalStores, StorePaths};

fn main() -> anyhow::Result<()> {
    let mut args = env::args().skip(1);
    let mut db: Option<PathBuf> = None;
    let mut period = "year".to_string();
    let mut key = "2026".to_string();
    let mut timezone = "UTC".to_string();
    let mut offset: Option<i32> = None;
    let mut year_review = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--db" => db = args.next().map(PathBuf::from),
            "--period" => period = args.next().unwrap_or(period),
            "--key" => key = args.next().unwrap_or(key),
            "--timezone" => timezone = args.next().unwrap_or(timezone),
            "--offset-minutes" => offset = args.next().and_then(|v| v.parse().ok()),
            "--year-review" => year_review = true,
            "--help" | "-h" => {
                eprintln!("Usage: listening_report [--db PATH] [--period day|week|month|season|year] [--key KEY] [--timezone NAME] [--offset-minutes N] [--year-review]");
                return Ok(());
            }
            _ => {}
        }
    }

    let paths = if let Some(db) = db {
        let root = db
            .parent()
            .and_then(|p| p.parent())
            .unwrap_or_else(|| std::path::Path::new("."));
        StorePaths {
            knowledge: root.join("eternaldb/knowledge.sqlite"),
            listening: db,
        }
    } else {
        let root = dirs_next().unwrap_or_else(|| PathBuf::from("."));
        StorePaths::under(&root.join("Eternal"))
    };
    let stores = EternalStores::open(paths)?;

    if year_review {
        let year: i32 = key.parse()?;
        let snapshot = stores.year_review(year, &timezone, offset)?;
        println!("{}", serde_json::to_string_pretty(&snapshot)?);
        return Ok(());
    }

    let (start, end) = period_bounds(&period, &key)?;
    let report = stores.listening_period_report(&period, &key, &timezone, offset, &start, &end)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn dirs_next() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

fn period_bounds(period: &str, key: &str) -> anyhow::Result<(String, String)> {
    match period {
        "year" => {
            let y: i32 = key.parse()?;
            Ok((
                format!("{:04}-12-31T00:00:00Z", y - 1),
                format!("{:04}-01-02T00:00:00Z", y + 1),
            ))
        }
        "month" => {
            // key: YYYY-MM
            let parts: Vec<&str> = key.split('-').collect();
            if parts.len() != 2 {
                anyhow::bail!("month key must be YYYY-MM");
            }
            let y: i32 = parts[0].parse()?;
            let m: i32 = parts[1].parse()?;
            let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            Ok((
                format!("{y:04}-{m:02}-01T00:00:00Z"),
                format!("{ny:04}-{nm:02}-01T00:00:00Z"),
            ))
        }
        "day" => {
            // key: YYYY-MM-DD
            let parts: Vec<i32> = key
                .split('-')
                .map(|p| p.parse())
                .collect::<Result<_, _>>()?;
            if parts.len() != 3 {
                anyhow::bail!("day key must be YYYY-MM-DD");
            }
            let (y, m, d) = (parts[0], parts[1], parts[2]);
            let (ny, nm, nd) = next_day(y, m, d);
            Ok((
                format!("{y:04}-{m:02}-{d:02}T00:00:00Z"),
                format!("{ny:04}-{nm:02}-{nd:02}T00:00:00Z"),
            ))
        }
        "week" => {
            // key: YYYY-MM-DD (start day, 7 days)
            let parts: Vec<i32> = key
                .split('-')
                .map(|p| p.parse())
                .collect::<Result<_, _>>()?;
            if parts.len() != 3 {
                anyhow::bail!("week key must be YYYY-MM-DD start date");
            }
            let (y, m, d) = (parts[0], parts[1], parts[2]);
            let start = format!("{y:04}-{m:02}-{d:02}T00:00:00Z");
            let mut ny = y;
            let mut nm = m;
            let mut nd = d;
            for _ in 0..7 {
                let n = next_day(ny, nm, nd);
                ny = n.0;
                nm = n.1;
                nd = n.2;
            }
            Ok((start, format!("{ny:04}-{nm:02}-{nd:02}T00:00:00Z")))
        }
        "season" => {
            // key: YYYY-winter|spring|summer|autumn (meteorological)
            let parts: Vec<&str> = key.split('-').collect();
            if parts.len() != 2 {
                anyhow::bail!("season key must be YYYY-season");
            }
            let y: i32 = parts[0].parse()?;
            match parts[1] {
                "winter" => Ok((
                    format!("{y:04}-12-01T00:00:00Z"),
                    format!("{:04}-03-01T00:00:00Z", y + 1),
                )),
                "spring" => Ok((
                    format!("{y:04}-03-01T00:00:00Z"),
                    format!("{y:04}-06-01T00:00:00Z"),
                )),
                "summer" => Ok((
                    format!("{y:04}-06-01T00:00:00Z"),
                    format!("{y:04}-09-01T00:00:00Z"),
                )),
                "autumn" | "fall" => Ok((
                    format!("{y:04}-09-01T00:00:00Z"),
                    format!("{y:04}-12-01T00:00:00Z"),
                )),
                _ => anyhow::bail!("unknown season"),
            }
        }
        _ => anyhow::bail!("unknown period {period}"),
    }
}

fn next_day(y: i32, m: i32, d: i32) -> (i32, i32, i32) {
    let dim = days_in_month(y, m);
    if d < dim {
        (y, m, d + 1)
    } else if m < 12 {
        (y, m + 1, 1)
    } else {
        (y + 1, 1, 1)
    }
}
fn days_in_month(y: i32, m: i32) -> i32 {
    match m {
        1 => 31,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        3 => 31,
        4 => 30,
        5 => 31,
        6 => 30,
        7 => 31,
        8 => 31,
        9 => 30,
        10 => 31,
        11 => 30,
        12 => 31,
        _ => 30,
    }
}
