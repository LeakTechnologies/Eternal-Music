# Fresh Releases rules

Status reviewed: 2026-12-30.

Fresh Releases is a rolling, computed smart playlist rather than a manually
curated list. The same rules drive the `NEW RELEASE` badges, the Home/Fresh
highlight and smart-playlist membership on desktop, phone and TV.

## Release-date precision

- `YYYY-MM-DD`: the exact release day is used. A future day stays pending until
  its date arrives; it expires three calendar months after the release day.
- `YYYY-MM`: the whole month is used as the release interval. It becomes
  eligible on the first day of the release month and expires when the month is
  older than three calendar months.
- `YYYY`: the whole calendar year is used as the release interval. A
  year-only release becomes eligible on January 1 of that year and expires
  after the end of the following three-month window.
- If `release_date` is missing or invalid, the track's `year` field is used as
  a year-precision date. If both are missing, the track is not marked as a new
  release.
- Metadata is never invented: a year or month is not promoted to a specific
  day. `originaldate`/`TDOR` can still supply a full date when the primary date
  is only partial, as handled during probing.

## Timed additions

Separately from release freshness, a track remains `RECENTLY ADDED` for 14
days from `date_added`. The Home/TV New release row uses release freshness
only, so multiple fresh releases remain visible regardless of when the album
was imported; the larger Fresh Releases smart playlist covers the full
three-month release window.

## Dynamic behaviour

No manual tag or playlist edit is required. Reopening the library, refreshing
smart playlists or crossing a day/month boundary recalculates membership from
the metadata and local clock. The built-in Fresh Releases playlist refreshes
its rolling criteria on library load and after library changes.

Home and TV show the section as a simple `NEW RELEASE` / `New release` label;
the interface does not display a countdown of remaining highlight days. The
section is a horizontal swipe strip of up to six new-release albums, newest
release first, with a compact raised card treatment distinct from Popular
albums; those albums are excluded from the Popular albums row.

Album-level `NEW RELEASE` and `RECENTLY ADDED` tags stack one per line so a
longer tag never wraps inside its badge or shares a cramped header line.

Home section headings are actionable: New releases and Popular albums open
full album sections on phone, TV shelves open ranked detail grids from their
headings, and Artists/Albums keep their existing library destinations. The
alphabet rail keeps every letter individual and shows the active letter in a
large centered overlay while the rail is held instead of magnifying a bubble
around the finger.
