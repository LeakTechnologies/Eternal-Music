# Family library, desktop clients and headless-host migration

Status: owner direction recorded 2026-12-30; design and implementation are not
complete. This document records the agreed model and boundaries so the Linux
desktop client, Windows host, future headless server and migration tool share
one contract. It does not claim any new protocol endpoint exists.

## Owner direction

- The Windows desktop is the family-library **host** for now.
- The Linux/Fedora desktop is primarily a **connected client** inside the
  network, with access to the full family library without duplicating the
  library on the laptop.
- Music placed on the laptop should be contributed to the family library and
  accounted for. Potential duplicates between machines must be tracked rather
  than silently merged, overwritten or double-counted.
- Music can be downloaded/transferred between machines over the network so the
  laptop can play offline while away from the host. Downloads are copies, not a
  second library.
- A Raspberry Pi or Orange Pi **headless Eternal server** is planned in the
  coming months. It will replace the Windows desktop as host, so a planned
  migration tool is required.
- Decisions and sanitized evidence are recorded on GitHub Issues for tracker
  housekeeping.

Related existing issues: #70 desktop remote libraries, #57 verified downloads,
#76 household library design, #224 missing-file recovery, #229 offline
identities, #278 Fedora/GNOME smoke test, #168 cross-platform release gate.
The implementation is tracked through the Linux/Fedora and family-library
milestones and their issues.

## Tracker map

Milestone `Family library and headless host`:

- #70 desktop remote libraries and Network sidebar (connected-client scope)
- #76 household libraries design input (refined by the single-authority model)
- #285 desktop offline download manager and local-copy index
- #286 family-library contribution and duplicate tracking
- #287 security threat model and negative tests for upload/ingest
- #288 extract GUI-independent Eternal host core
- #289 stable identity, path remapping and migration export/import format
- #290 headless Raspberry Pi/Orange Pi host and Windows migration tool

## Current state and gaps

Observed in the current tree and network/architecture records:

- `eternal-sync` already provides host pairing, per-device bearer tokens,
  pinned TLS, catalog snapshots, byte-range streaming, download with SHA-256,
  artwork, and play/rating callbacks.
- The desktop application is a standalone library owner with an embedded
  host. It has no connected-client mode, no remote-library source, no desktop
  download manager and no durable offline copy index.
- The host catalog is read-only: there is no authenticated upload/ingest path
  for laptop additions and no host review/acceptance state.
- `SyncLibrary::from_library` currently omits absent/unresolvable files and
  repeated persistent identities, which conflicts with showing the complete
  library honestly (#224).
- Stable catalog IDs, XML `TrackId`/`PersistentId`, file content hashes and
  EternalDB recording UUIDs serve different purposes. A shared model is needed
  before duplicate tracking can be correct.
- The headless-server review records that a connected desktop must not silently
  remain a second library writer, and that a server-owned library needs
  persistent authority, migrations, backup and rollback.

## Authority and identity model

There is one authoritative **family library** owned by the host. The laptop
keeps copies and pending additions, not an independent library while connected.

| Concept | Ownership and purpose |
|---|---|
| `library_id` | Stable family-library identity, mapped from the XML `Library Persistent ID` where present. Survives a host-machine change. |
| Host/device identity | The serving machine's TLS key/fingerprint, network routes and paired-device authorizations. May change during migration with an explicit re-pair. |
| Recording | Logical song in the family library; metadata, ratings, play counts and playlist membership refer to it. Maps to EternalDB `recording_id` and XML entries. |
| Rendition / source file | One byte-level file of a recording: format, quality, size, SHA-256 and provenance. Original and converted renditions are not the same bytes. |
| Local copy | A downloaded or retained file on the laptop linked to a host recording/rendition. Deleting it removes only the copy, never the library record or master. |
| Pending addition | A laptop-local file queued for contribution to the host, with provenance, content hash and upload/review state. |

Hashes prove file content, not recording identity. Display names, paths,
hostnames, IP addresses and greetings are never identity keys.

## Core flows

### Connected client

The desktop pairs with a host by explicit code and pinned host identity, stores
the per-device token in a secure credential vault, and selects the family
library as a source beside the local/offline source. Catalog browsing, search,
playback, seek and queue use the existing HTTP/1.1 + JSON + byte-range protocol.
The laptop must show host-offline, unauthorized and re-pair states explicitly
and keep the cached catalog/offline copies usable while the host is unavailable.

### Offline downloads

A download is an explicit copy:

- select track, album or playlist and choose a delivery profile (Original first);
- stream with Range resume, hash during transfer and verify against the catalog;
- publish atomically only after verification; partial/failed files are never
  playable or labelled downloaded;
- record the durable local-copy index (source library/track/rendition, profile,
  hash, local path) and show sizes and free space on the HDD;
- never silently replace or evict a copy; removal/replacement is explicit;
- cold-start the application with the host unreachable and play/seek local
  copies while clearly marking remote-only tracks unavailable.

Offline ratings/listens and other writes are queued idempotently and replayed on
reconnect without duplicate counts.

### Laptop additions and duplicate tracking

Files added on the laptop enter a **pending addition** state. When the host is
reachable, the verified original is uploaded to a host quarantine/ingest path
with an idempotency key. The host authenticates and authorizes the `contribute`
capability before reading the body, bounds size/disk/rate, verifies the declared
hash, and atomically places accepted files. The original bytes are preserved;
no client path is trusted or used on the host.

Duplicate handling is explicit:

- **Exact content-hash match:** no duplicate upload; link the local copy to the
  existing recording/rendition.
- **Same recording, different rendition/encoding:** retain as an alternate
  rendition with provenance. Never silently overwrite the host master; record
  which is preferred.
- **Metadata-only or ambiguous match:** mark as a possible duplicate for human
  review. Do not auto-merge, auto-delete or invent identity from tags/paths.
  Acoustic fingerprinting is optional later evidence, not an automatic merge.

The exact policy for accepting non-duplicate uploads (auto-accept into Recently
Added versus host pending-review first) remains an open decision.

### Duplicate/catalog completeness

The catalog must represent complete library membership, including missing or
unavailable files with explicit status, rather than silently dropping entries.
A local copy and a host master can both exist; they remain one recording with
provenance, not two library tracks.

## Protocol and security requirements

- Use the existing authenticated Eternal protocol; do not add SMB shares or a
  separate transfer API for one platform.
- New upload/ingest and capability negotiation are network changes: write a
  short threat model and add negative tests before implementation
  (unauthorized, revoked token, oversized/malformed body, wrong hash, path
  traversal, replay/idempotency, interrupted upload cleanup, disk full).
- Credentials stay in headers, never URLs/logs; tokens are stored in a secure
  Linux vault (Secret Service/keyring) and never plaintext in state files.
- Do not expose paths or the filesystem; only catalog/recording IDs cross the
  boundary. Preserve existing pinned-TLS and explicit-LAN rules.
- Attach provenance and audit records to accepted additions and duplicate
  review decisions.

## Headless-host migration

The Windows host and future Pi/Orange Pi server must implement the same host
contracts. Extract GUI-independent host authority, media delivery, ingest and
catalog crates now so the server later composes them without a fork.

Migration is a controlled authority handoff, following the headless-server
review:

1. **Preflight:** inventory the Windows library, missing files, playlists and
   smart rules/cached membership, ratings, counts, dates, artwork edits, added
   files, host settings, separate EternalDB knowledge and listening stores
   (OD-009), and content hashes; check target storage/reachability; report
   unsupported/missing data before changing anything.
2. **Backup and freeze:** back up the XML library and each store separately; put
   the Windows host into a read-only cutover mode.
3. **Verified transfer:** copy masters, artwork, XML and separate stores with
   resumable transfer and SHA-256 verification; preserve originals until the
   server is verified. Support local network and/or removable media transport.
4. **Import and remap:** import with Windows-to-Linux path remapping, preserving
   library/recording IDs, XML fields not understood by Eternal, unsupported
   smart-playlist cached membership and separate stores. Run schema migrations
   with backups and keep imports idempotent.
5. **Final delta and cutover:** transfer changes since the pre-copy, then make
   the server authoritative and point clients at the same `library_id` on the
   new host. Clients may keep offline copies and pending additions/outbox.
6. **Verify and roll back:** verify counts, hashes, playlists, ratings, counts,
   store separation, pairing/revocation, streaming/downloads and offline copies.
   Keep the frozen Windows library as rollback authority until accepted.

Recommended identity approach: preserve library/recording identity and require
an explicit re-pair to the new host's transport identity. Transferring host
keys and hashed device authorizations for zero re-pair is possible but is a
sensitive-key migration decision requiring its own review.

## Verification and acceptance

- Connected client: pair, browse full family catalog, stream/seek, reject a
  revoked token, keep cached browsing through an outage.
- Offline: download Original, verify hash, disable host access, restart the
  desktop app, play/seek from the local copy and remove the copy explicitly.
- Contribution: add a file on the laptop with the host offline, reconnect,
  upload and accept, then verify one recording across clients; exact duplicate
  and same-recording-different-format cases follow the rules above.
- Migration: dry-run inventory, verified copy, count/hash parity, separate
  store preservation, idempotent repeat import, client cutover and rollback,
  validated later on Pi/Orange Pi hardware.

Raw logs, captures and transfers stay in ignored evidence folders; issues carry
sanitized commands, commit links, observations and limitations.
