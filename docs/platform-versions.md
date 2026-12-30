# Platform versions and feature alignment

Status reviewed 2026-12-30. This is the version and feature ledger for the
Eternal suite and the design for remote updates. It is updated in the same
change as any release or protocol change.

## Current versions

| Platform | App version | Protocol | State | Notes |
|---|---|---|---|---|
| Windows desktop | `0.1.96` | 1 | current | Local-first library, playback, XML import/export and SQLite live storage; embedded sync host with pairing, catalog and artwork endpoints; album grid and in-place album panel with a separate player-bar cover-palette field; editable metadata and album artwork; playlists and smart playlists; responsive player surfaces; artwork palette themes; library and album caching; ratings and listening history with offline-safe client outboxes; external metadata, lyrics, artist-information and portrait integration through configured host-side adapters; conversion and audio CD import. |
| Android phone | `0.1.300` (versionCode 301) | 1 | current | Pairing, LAN discovery, pinned HTTPS, catalog and artwork sync, streaming and offline copies; original and mobile delivery profiles; Home/Search/Library navigation, album/artist/playlist detail, queue and Up Next; background playback and media controls; selectable Eternal Light/Dark appearance and interface fonts; in-app update verification; credits, lyrics and performer presentation. |
| `eternal-sync` host | `0.1.0` | 1 | current | CLI host; folder catalog, persistent device tokens, LAN beacon on UDP 47832, update metadata at `/api/v1/app/android.version` and APK endpoint at `/api/v1/app/android.apk` |
| Linux desktop | — | — | development | Fedora/GNOME target; development/acceptance baseline Fedora 44 GNOME 50 Wayland on Acer Aspire 3 (see [Linux/Fedora desktop](linux-desktop.md)); first native debug build, Window/audio smoke and real FLAC import/playback are recorded; packaging, visual evidence and full acceptance remain pending. Primarily a connected client with offline copies while Windows is the family-library host ([family library](family-library-and-host-migration.md)). |
| macOS desktop | — | — | planned | — |
| Android TV | `0.1.218` (versionCode 219) | 1 | exploratory | Separate `TvMainActivity` and leanback launcher; D-pad focus and remote playback smoke-tested. Brand mark, square album artwork, album/artist detail, artist profile portraits, settings with selectable Eternal Light/Dark appearance, connection status, in-place update path and immersive player with shuffle/repeat/queue and a source-quality line. Home uses Most Played artist/album shelves and Playlists; the rail has a Playlists section with ordered playlist detail and generated covers when none is provided. Active lyric cues and the performer rail use the shared colour-coded-lyrics preference. Composite album-artist credits render as separate clickable acts. Album detail derives its Play/Shuffle controls, metadata and focused-track row from the cover palette. The rail shows connection state and a hidable desktop address. Player focus uses spatial navigation across the transport and panel controls. Hardware acceptance of the latest source is pending. |
| iOS | — | — | planned | After Android stability |
| Portable-player sync | - | - | planned | USB sync + delivery profiles |

"Current" means the code exists on `master`; it is not a claim of release
readiness. App versions follow SemVer; Android `versionCode` is monotonic.

The combined pre-release pipeline produces the Windows installer/portable build
and the Android APK from one tag; the process, signing identity and verification
steps are in [releases](releases.md). No public release tag has been published
yet.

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
| Auto-update | planned | in-app download/version-check/install (end-to-end pending) | — | — |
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
- Version numbers live in `Cargo.toml`, `android/app/build.gradle.kts` and this
  ledger; a release changes all three plus the signing manifest. The pre-release
  workflow checks the Android `versionName` against the release tag and derives
  the Windows installer version from the same base; the desktop package version
  is aligned with that base. **Every `versionCode`/version bump updates this
  ledger in the same change.** The build files are authoritative; this table
  mirrors them. The release job must fail if they disagree. The next Android
  build increments `versionCode` beyond 301.

## Remote update design

The pre-release artifact pipeline is implemented: a tag builds a debug-signed
APK and an unsigned Windows installer/portable build and publishes them as a
GitHub pre-release. The stable channel is not implemented. Its remaining
prerequisites are a production signing key, a signed HTTPS manifest, and in-app
update verification. Debug APKs and the local host's
`/api/v1/app/android.apk` endpoint remain development conveniences; they are not
the user-facing stable release channel.

**The live channel will be GitHub Releases** (or the project site) over HTTPS.
A branch checkout or a raw repository file is not an installable update channel:
a user-facing update is a versioned artifact plus a signed manifest, not
whatever is currently on `master`. Stable and beta are separate channels.

Builds and releases now use **GitHub Actions and GitHub Releases**. The
pre-release workflow builds the desktop and APK artifacts, publishes them with
digests, and marks the result as a pre-release. The stable channel will sign the
manifest with the release key held in CI secrets and publish a versioned stable
release. A release job must update the version ledger and tag together.

For development, pair one phone over USB, enable wireless debugging, and use
`android/scripts/install-latest.ps1 -Serial <usb-serial-or-ip:port>` to build and
install every new debug APK. The app shows its `versionName (versionCode)` and
protocol so the build being reviewed is unambiguous. Debug builds share the debug
key; moving to a release-signed APK later needs one uninstall/reinstall.

### Signed release manifest

Publish a manifest (for example `releases/eternal.json`) over HTTPS with:

- channel (`stable`/`beta`), app version, build, protocol, minimum OS;
- per-platform artifacts with URL, size and SHA-256;
- an Ed25519 signature over the canonical manifest.

Clients embed the public key, verify the manifest signature before reading it,
then verify the artifact digest before installation. A signature failure is
reported and nothing is installed.

### Android

Check on an explicit user action (and optionally a low-frequency opt-in). Download
the APK from the release channel, verify size and SHA-256 and the manifest
signature, then use `PackageInstaller` with the user's confirmation
(`REQUEST_INSTALL_PACKAGES`; the unknown-source flow is the OS prompt). Never
install silently. Store distribution, if chosen later, can use the store's update
APIs instead.

A desktop-hosted “update from desktop” endpoint can serve the same artifact for
devices on the local network; it is a development convenience, not the
user-facing release channel.

### Desktop

Verify the signed manifest and installer, prompt, then hand off to the platform
installer. Keep the previous version for rollback. Linux packages follow their
distribution mechanism; there is no silent auto-update without consent.

### Privacy and channels

Update checks are opt-in or explicit, send no library data or device
identifiers beyond the platform/version needed for the manifest, and cache the
last result. Stable and beta channels are separate. A manifest can be pinned to
a protocol range so a client is not offered an update it cannot speak to.

## Release checklist

1. Bump the app version(s) and, if needed, the protocol.
2. Update this ledger and the feature matrix.
3. Produce the artifacts for the intended channel; verify the digests. For a
   pre-release, that is the debug-signed APK and unsigned installer. For a
   stable release, sign the manifest and artifacts with the production key.
4. Test an older client against the new host and vice versa for the stated
   protocol range.
5. Record what is verified per platform; do not mark planned features as
   present.
6. Run the dependency/licence audit and verify the packaged licence bundle and
   provider-term review before publishing.
