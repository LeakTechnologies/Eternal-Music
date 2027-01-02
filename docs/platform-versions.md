# Platform versions and feature alignment

Status reviewed 2027-01-02. This is the version and feature ledger for the
Eternal suite and the design for remote updates. It is updated in the same
change as any release or protocol change.

## Current versions

| Platform | App version | Protocol | State | Notes |
|---|---|---|---|---|
| Windows desktop | `0.1.96` (build 96) | 2 | current | Local-first library, playback, XML import/export and SQLite live storage; embedded sync host with pairing, catalog and artwork endpoints; album grid and in-place album panel with a separate player-bar cover-palette field; editable metadata and album artwork; playlists and smart playlists; responsive player surfaces; artwork palette themes; library and album caching; ratings and listening history with offline-safe client outboxes; external metadata, lyrics, artist-information and portrait integration through configured host-side adapters; conversion and audio CD import. |
| Android phone and TV | `0.1.306` (versionCode 307) | 2 | phone current; TV exploratory | Shared APK track per OD-046. Phone: pairing, LAN discovery, pinned HTTPS, catalog and artwork sync, streaming and offline copies; original and mobile delivery profiles; Home/Search/Library navigation, album/artist/playlist detail, queue and Up Next; background playback and media controls; all 65 shared appearances with WCAG AA role normalisation, 48 dp primary targets, text-scale-aware search/action surfaces and contrast-guarded lava/player inks; VPN-aware pairing route selection and full-height connected layout; signed-manifest update path; credits, lyrics and performer presentation; optional alternate titles, Instrument Sans default, floating status cards, normalized/retried artist portrait uploads and evidence-backed collaboration/non-Latin artist classification. TV: separate `TvMainActivity` and leanback launcher, D-pad focus, remote playback, settings, player and the shared update path, plus the shared palette contrast normalisation. TV hardware acceptance of the latest source is pending (hardware unavailable until Sunday). |
| Android Wear | `0.1.0` (versionCode 1) | — | development | Wear module with phone bridge; no release job or update path yet. Release scope is not committed. |
| `eternal-sync` host | `0.1.0` | 2 | current | CLI host; folder catalog, persistent device tokens, LAN beacon on UDP 47832. Development-only update metadata/APK endpoints require the `dev-host-updates` Cargo feature and `ETERNAL_DEV_HOST_UPDATES=1`; production builds do not serve them. |
| Linux desktop | — | — | development | Fedora/GNOME target; development/acceptance baseline on a budget x86_64 laptop (see [Linux/Fedora desktop](linux-desktop.md)); first native debug build, Window/audio smoke and real FLAC import/playback are recorded; packaging, visual evidence and full acceptance remain pending. Primarily a connected client with offline copies while Windows is the family-library host ([family library](family-library-and-host-migration.md)). |
| macOS desktop | — | — | planned | No build or package exists yet. |
| iOS | — | — | planned | After Android stability |
| Portable-player sync | - | - | planned | USB sync + delivery profiles |

"Current" means the code exists on `master`; it is not a claim of release
readiness. App versions follow SemVer; Android `versionCode` is monotonic.

The release pipeline produces the Windows installer/portable build, the signed
Android APK and a signed release manifest from a checked tag; the process,
signing identity and verification steps are in [releases](releases.md) and
[release channels and update plan](update-channel-plan.md). No public release
tag has been published yet. The machine-readable source of truth is
[`versions/manifest.json`](../versions/manifest.json), mirrored by
[`docs/version-history.md`](version-history.md).

## Feature alignment

| Feature | Desktop | Android | TV | iOS |
|---|---|---|---|---|
| Album/grouped view | planned — **near-future priority** | artwork grid, searchable artists, collection playback, saved detail navigation; catalog-derived identities | planned | planned |
| Library host / pairing | embedded host + Connect panel; CLI retained | client | — | — |
| LAN discovery | host beacon (UDP 47832) | Nearby desktops list | — | — |
| Stream + byte ranges | host | yes | — | — |
| Download + SHA-256 | endpoint | planned | — | — |
| Artwork | local + authenticated host endpoint | rows, albums and full player | — | — |
| Background playback / MediaSession | desktop player | implemented; wider lifecycle acceptance pending | — | — |
| Queue / Up Next | stepping; richer UI remains | queue display/jump, shuffle/repeat | — | — |
| Delivery profiles / transcode | host Original / AAC Mobile stream delivery | profile selection; offline use planned | — | — |
| Remote control of desktop | — | planned later | — | — |
| Listen-event sync | event-id dedupe + desktop listening store; timestamped ratings | scoped pending plays and rating outbox; stable event IDs | legacy `/api/v1/play` | - |
| Auto-update | planned (menu placeholder; signed-manifest verifier crate exists) | signed GitHub manifest check/download/install with consent (source implemented; release keys and device acceptance pending) | shared Android path | — |
| Session persistence | desktop state | yes (token kept on network errors, cleared on 401) | — | — |

The matrix is the checklist for "what should this platform have by now"; a
feature is only marked present when it is implemented and verified on that
platform.

## Protocol and compatibility rules

- The protocol is an integer (`1` today). Additive capabilities and endpoints do
  not bump it; a breaking change does and must set a minimum peer version.
- The host advertises `version`, `protocol` and `capabilities` in `/ping` and in
  the pairing response. The client sends its `client_version` and
  `client_protocol` when pairing.
- A protocol mismatch is a clear `409`/UI message ("update one side"), never a
  silent failure or a best-effort parse.
- New fields are optional and ignored by older peers where possible; removal or
  a semantic change is a protocol bump.
- Version numbers live in `versions/manifest.json`, `Cargo.toml`,
  `android/app/build.gradle.kts` and this ledger; a release changes them
  together. `versions/manifest.json` is the source of truth; build files must
  agree with it. `scripts/check-version-manifest.ps1` runs in CI and the release
  workflow rejects mismatches. **Every `versionCode`/version bump updates the
  manifest and ledger in the same change.** The next Android build increments
  `versionCode` beyond 307.

## Remote update design

GitHub Releases at `LeakTechnologies/Eternal-Music` is the sole public update
channel, with separate stable and beta channels and no project-site fallback. A
branch checkout or a raw repository file is not an installable update channel:
a user-facing update is a versioned artifact plus a signed manifest, not
whatever is currently on `master`.

Each release publishes `eternal.json` and detached `eternal.json.sig` (Ed25519
over the exact manifest bytes), artifact digests/sizes and generated download
links. Clients embed the public key, verify the manifest signature before
reading it, then verify artifact size/SHA-256, channel, protocol range and
monotonic build code before installation. A signature or digest failure is
reported and nothing is installed. The Rust contract/verifier lives in
`crates/eternal-update`; the Android implementation lives in
`android/.../data/AppUpdater.kt` and `Ed25519.kt`.

The production release workflow now requires production signing secrets and the
protected `release` environment. No debug-signed APK or unsigned Windows
installer is treated as a public stable release. Linux/RPM, macOS and Wear
build jobs and the desktop update client remain implementation work; see
[the update channel plan](update-channel-plan.md) for status and remaining
gates.

For development, install debug builds over USB/wireless debugging with
`adb install -r`. The app shows its `versionName (versionCode)` and protocol so
the reviewed build is unambiguous. Development host APK serving is compiled
only with the `dev-host-updates` Cargo feature and `ETERNAL_DEV_HOST_UPDATES=1`
and is never part of the public update channel.

### Android

Update checks are explicit user actions. The updater fetches the signed
manifest over HTTPS, verifies signature/digest/size/signer/package/version,
then shows an install confirmation before handing the APK to Android's package
installer. It never downloads or opens an installer from a background connect
event. Store distribution, if chosen later, can use the store's update APIs
instead.

### Desktop

The verifier crate and signed-installer pipeline are ready for the desktop
client integration; the Help menu update item remains a placeholder until
wired. The target flow verifies the signed manifest and installer, prompts, then
hands off to the platform installer while keeping the previous version for
rollback. Linux packages follow their distribution mechanism; there is no
silent auto-update without consent.

### Privacy and channels

Update checks are explicit or opt-in, send no bearer tokens, library data or
device identifiers, and cache the last result. Stable and beta channels are
separate. A manifest can be pinned to a protocol range so a client is not
offered an update it cannot speak to.

## Release checklist

1. Bump the affected platform version(s)/build code(s) in
   `versions/manifest.json`, the build files and, if needed, the protocol.
2. Update `docs/version-history.md` and the feature matrix.
3. Produce the artifacts for the intended channel (beta or stable); every public
   artifact is release-signed with the production identity. Sign the manifest
   with the release Ed25519 key and verify it against the published public key.
4. Test an older client against the new host and vice versa for the stated
   protocol range.
5. Record what is verified per platform; do not mark planned features as
   present.
6. Run the dependency/licence audit and verify the packaged licence bundle and
   provider-term review before publishing.
