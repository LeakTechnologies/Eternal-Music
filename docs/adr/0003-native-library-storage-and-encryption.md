# ADR 0003 - Native library storage, encryption and host ownership

- Status: Accepted for live local storage. SQLite is the desktop library store;
  library XML is import/export and rollback only. SQLCipher remains gated on the
  benchmarks below.
- Implementation progress 2026-11-24: `eternal-db::library::LibraryStore` owns
  the versioned shadow schema, lossless track/playlist import and parity report;
  `eternal-library-shadow` imports the current XML. The desktop now reads
  SQLite whenever it is present, writes edits to SQLite first and refreshes the
  XML export immediately afterward as a secondary rollback file. A missing or
  unreadable database falls back to XML import.
- Date: 2026-11-22
- Supersedes only after acceptance: the internal library format decision record
- Related: library write-back, local listening event model, server direction
  notes and the [security policy](../../SECURITY.md)

## Context

The canonical desktop library is currently library XML. That was the correct
first-iteration decision: it is interoperable, readable and already populated.
It is not a good long-term live database for a large FLAC collection or a
headless household server.

Observed basis:

- the current library is about 1.5 MB for 1,390 tracks, and its import took
  about 442 ms;
- a 10k-track FLAC library will make whole-file XML saves increasingly costly;
- the desktop host and a headless Raspberry Pi server need to share one library
  model, profiles and media roots;
- External scrobbling, unknown-track fingerprinting, artwork variants and future
  MusicTV need durable relationships and event history that XML does not model;
- the library must survive crashes, external edits, missing files and upgrades
  without losing user data.

This ADR records the storage and security direction. It does not authorise
rewriting the whole application in one cutover.

## Decision

### 1. SQLite is the canonical library store

The live library will be a native SQLite database owned by the Eternal server.
Library XML remains an import and export format. Legacy proprietary `.itl`
files remain out of scope.

The database will keep hot fields normalized and preserve source-only fields
separately:

- libraries and media roots;
- profiles;
- tracks, recordings and album/release identity;
- file availability and probe fingerprints;
- playlists, ordered playlist items and smart-playlist criteria;
- artwork references and artwork-primary choices;
- play events and imported counter baselines;
- metadata provenance and source fields;
- future provider/video associations.

Artwork bytes, media files and large lyric bodies are not stored in hot track
rows. The database stores references and hashes.

### 2. One server owns the library

A library has exactly one writer: the server process.

- **Local desktop mode:** the desktop embeds the server and owns a local
  `Eternal Music Library.db`.
- **Remote mode:** the desktop is a client of the headless server. It never
  opens the server database directly.
- Phone and TV clients use the same authenticated API as the desktop client.
- The database is never placed on SMB/NFS. Media may live on a NAS or USB
  volume; the database stays on local server storage.

Library import, replace/merge, organization, profile changes and metadata
cleanup are server-side, permission-checked operations.

### 3. Preserve identity and provenance

The database will not use the legacy XML `Track ID` as the only identity.

- Imported track and persistent IDs are retained.
- Internal library, recording, file and album identities are stable and
  separate.
- XML fields Eternal does not model are retained in a source-fields record so
  export can preserve them.
- Smart-playlist criteria and unsupported criteria are retained rather than
  reinterpreted.
- Imported aggregate play counts are kept as baselines, not fabricated into
  listen events.

### 4. Data safety is a migration requirement

- Schema migrations run in transactions and require a verified backup.
- SQLite runs in WAL mode with one writer and bounded read connections.
- Imports and migrations do not run on the UI thread.
- Backups use the SQLite backup API or `VACUUM INTO`, never a naive copy of a
  live database plus WAL.
- Integrity checks and restore tests are part of acceptance.
- Missing files are marked unavailable, never automatically deleted.
- Source media is not modified by a database migration.

### 5. Encryption

Credentials are always protected outside the library database:

- Windows: DPAPI;
- Linux/Raspberry Pi: systemd credentials or the OS keyring;
- Android clients: Android Keystore.

The production server should use OS full-volume encryption (BitLocker, LUKS or
platform equivalent). This protects the database, WAL, temporary files and
artwork caches without inventing a custom encryption layer.

SQLCipher is the preferred database-file encryption layer, but is adopted as
the production default only if it passes the performance gate in this ADR.

If SQLCipher is enabled:

- use a supported bundled SQLCipher build, not hand-rolled page encryption;
- generate a random 256-bit database key and wrap it with the OS protector;
- open with the raw key rather than a high-iteration passphrase KDF on every
  launch;
- keep WAL and temporary files encrypted through the same layer;
- encrypt backups;
- provide an explicit recovery-key workflow and document that losing the key
  means losing the database;
- support key rotation through SQLCipher's supported rekey path;
- treat `cipher_memory_security` and related options as measured settings, not
  cargo-cult defaults.

If SQLCipher fails the performance gate, the fallback is OS volume encryption
plus encrypted credentials, not a weaker local key file.

### 6. Security invariants for file and network access

These are non-negotiable for the server:

- Media paths are resolved through configured media-root capabilities. Reject
  traversal, symlink escape, device paths and caller-supplied filesystem paths.
- Stream and download endpoints accept media/track IDs, never arbitrary paths.
- Auth is checked before request bodies are read or work is dispatched.
- Reachable routes use TLS with certificate pinning. Bearer tokens stay in the
  `Authorization` header and never appear in URLs, logs or media extras.
- Device tokens are hashed at rest and bound to a profile and permission set.
- Profile access is enforced server-side; profile selection is not
  authentication.
- LAN discovery is a hint, never trust. No public wildcard binding.
- Input bodies, range requests, archives and metadata are bounded.
- Archive extraction rejects traversal, symlink escape and zip bombs.
- Logs redact tokens, pairing codes, full paths and private history.
- Credentials and session keys are never stored in the library database,
  exported XML or unencrypted backups.

## Performance gate

SQLCipher must not create visible interaction latency. Before it becomes the
default, measure plaintext and encrypted builds on the desktop and the target
Raspberry Pi:

- cold library open: encrypted no more than 50 ms slower than plaintext, and
  below the current XML import path;
- key unwrap and database open: no repeated high-iteration KDF per launch;
- single rating/play-count/playlist write: p95 in the low single-digit
  milliseconds after open;
- search and album/artist grouping: p95 under approximately 50 ms for 10k
  tracks with indexes;
- bulk import: background-only, cancellable and with progress; encrypted import
  may be slower but must not freeze the UI or server health;
- no artwork blobs in SQLite;
- no synchronous checkpoint, integrity check or backup on an interaction path.

If the encrypted build visibly slows ordinary browsing, search, playback
startup or edits, SQLCipher is not accepted as the default for that platform.
The owner may accept an explicitly documented exception, but it is not assumed.

## Rollout

1. Add the `LibraryStore` boundary, schema and migration framework.
2. Import the current XML into SQLite as a shadow database.
3. Compare tracks, IDs, playlists, smart criteria, artwork counts and source
   fields against the XML.
4. Add plaintext SQLite read paths; keep XML authoritative.
5. Add replacement/merge import flows with backups and conflict review.
6. Add SQLCipher behind the same store boundary and run the performance gate.
7. Switch writes to SQLite only after shadow and encrypted benchmarks pass.
8. Keep XML export and import as a supported compatibility surface.

Every stage must be interruptible and must leave the previous library usable.

## Alternatives considered

- **Keep XML as live storage** — interoperable but whole-file writes and weak
  query/relationship support. Rejected for the long-term live store.
- **JSON document** — simpler but still whole-file rewrites and no query/index
  model. Rejected.
- **Custom binary format** — fastest possible load but creates migrations,
  recovery, query and tooling debt. Rejected.
- **Plain SQLite plus OS full-volume encryption** — simplest and fast; retained
  as the fallback if SQLCipher fails the performance gate.
- **SQLCipher** — chosen as the preferred database-file encryption layer,
  conditional on benchmarks and key-management design.
- **redb or another embedded key-value store** — lower query/tooling maturity
  and no clear benefit for relational library queries. Not chosen.

## Consequences

Positive:

- row-level transactional edits instead of XML rewrites;
- indexed 10k-track queries and portable media roots;
- one library model for desktop and headless server;
- profiles, event history, fingerprints and future MusicTV can share stable
  identities;
- encrypted credentials and optional database-file encryption.

Negative and risks:

- schema migrations, backups and recovery become product responsibilities;
- SQLCipher adds a native dependency, key-management work and CPU cost;
- a lost database key is data loss;
- profile isolation and server authorization must be tested, not assumed;
- XML round-trip fidelity still needs a dedicated test suite.

## Open decisions

- Exact SQLCipher key recovery and owner hand-off flow.
- Whether SQLCipher is the default on every platform or only where benchmarks
  pass.
- Whether the headless service stores its key in systemd credentials, a TPM or
  an encrypted volume.
- Profile roles beyond owner/member/guest.
- Automatic vs manual XML export after the switch.
- How a later external XML change is imported or merged without overwriting
  profile history.

## Acceptance evidence

- interrupted migration leaves the old library usable;
- backup restore into an empty environment succeeds;
- XML import/export preserves IDs, playlists, smart criteria and unknown fields;
- missing and moved media roots are reported without deleting history;
- profile A cannot read profile B's ratings, playlists, history or credentials;
- unauthenticated, oversized, traversal and wrong-certificate requests are
  rejected;
- desktop and Pi benchmarks meet the performance gate;
- SQLCipher-backed backups restore successfully and rekey without data loss.
