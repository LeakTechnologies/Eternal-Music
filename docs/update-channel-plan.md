# Release channels and update plan

Status: implementation in progress; production keys and release-environment
configuration are still owner actions. GitHub Releases at
`LeakTechnologies/Eternal-Music` is the sole public update authority. The
latest release page is the human-facing download index; clients read the signed
manifest linked from that page instead of scraping HTML or calling the GitHub
API.

## Authority and artifacts

Every public release publishes:

- `eternal.json` - the release manifest.
- `eternal.json.sig` - detached hex Ed25519 signature over the exact bytes of
  `eternal.json`.
- Per-platform artifacts with adjacent `.sha256` files.
- A generated release-notes table whose download links come from the same
  manifest and artifact names.

The manifest schema is versioned (`schema: 1`) and records:

- channel (`stable` or `beta`), release tag and generation time;
- per-platform version, monotonic build code, supported protocol range and
  optional minimum OS;
- per-platform artifact kind (`apk`, `installer`, `portable`, `rpm`, `pkg`),
  exact GitHub Releases URL, byte size and lowercase SHA-256.

Stable and beta channels are separate. A stable client only accepts a manifest
whose `channel` is `stable`; beta is an explicit opt-in. The stable manifest
URL is the release asset at `releases/latest/download/eternal.json`; the beta
manifest is published on the rolling beta pre-release. Artifact URLs must be
under the public repository's GitHub Releases download path.

The contract and verifier live in `crates/eternal-update`; the CLI binary
`eternal-release-manifest` signs, verifies and derives public keys. Android has
an independent verifier and manifest reader in
`android/.../data/AppUpdater.kt` and `Ed25519.kt`.

## Channels

| Channel | Build type | Signing | Update source | Published? |
|---|---|---|---|---|
| `dev` | Local debug/profile build; commit-stamped | Debug or local key only | Local/manual only; optional host endpoint behind `dev-host-updates` feature and `ETERNAL_DEV_HOST_UPDATES=1` | No; CI artifacts only |
| `beta` | Release-optimized build with pre-release version tag | Production release keys | Signed beta manifest on pre-release | Opt-in pre-release |
| `stable` | Release-optimized build from protected tag | Production release keys | Signed stable manifest at `releases/latest/download/eternal.json` | Latest release |

Public beta and stable builds share the public application identity and
production signing identity so library data, settings and pairings survive a
channel change. Version/build codes stay monotonic per platform. A beta
installation cannot downgrade to an older stable build; it waits for the next
stable build with a higher build code.

Development host APK serving is compiled only with the `dev-host-updates`
feature and still requires the runtime environment flag. Production builds do
not expose `/api/v1/app/android.*` or discover local Gradle output for updates.
If a LAN mirror is added later, it may only cache and serve the same signed
GitHub artifacts and manifest under explicit opt-in; it is never the public
authority.

## Client flow

1. User explicitly requests an update check in Settings (Android phone/TV) or
   the desktop Help menu when implemented.
2. Client fetches `eternal.json` and `eternal.json.sig` over HTTPS from the
   configured public channel URL.
3. Client verifies the Ed25519 signature against its embedded public key before
   trusting any manifest field.
4. Client selects its platform and artifact kind, checks channel, protocol
   range, monotonic build code + version, artifact size and SHA-256.
5. Client downloads with bounds, rejects unexpected redirects or untrusted
   hosts, verifies exact size/SHA-256 and, for Android, package name, signer
   continuity, version code and version name.
6. Client shows explicit install confirmation, then hands off to the OS
   installer. No background auto-download or automatic install intent.
7. Client sends no tokens, library data or device identifiers to the public
   release server.

## Version discipline

`versions/manifest.json` is the single source of truth for platform tracks;
`docs/version-history.md` records every shipped version/build change.

- Android phone and Android TV share the `android` APK track.
- Windows, Linux/RPM and macOS have separate desktop tracks.
- Linux/RPM's existing package baseline must be recorded before its first
  release and must not be reset to match another platform.
- Wear is tracked as a development module until release scope is decided.
- `scripts/check-version-manifest.ps1` verifies manifest/build-file agreement
  and ledger coverage; CI runs it on every change.

## Release operations required before stable publication

The workflow is fail-closed and requires owner-provisioned repository/environment
configuration that is intentionally not stored in the repository:

- Protected GitHub environment `release` with required reviewers.
- Repository/environment variable `UPDATE_MANIFEST_PUBLIC_KEY` (64 hex chars;
  public key embedded in clients).
- Secret `UPDATE_MANIFEST_SIGNING_KEY_HEX` (32-byte Ed25519 seed hex; offline
  custody and rotation plan required).
- Android production keystore secrets: `ANDROID_RELEASE_KEYSTORE_BASE64`,
  `ANDROID_RELEASE_KEYSTORE_PASSWORD`, `ANDROID_RELEASE_KEY_ALIAS`,
  `ANDROID_RELEASE_KEY_PASSWORD`, `ANDROID_RELEASE_CERT_SHA256`.
- Windows code-signing secrets: `WINDOWS_CERT_PFX_BASE64`,
  `WINDOWS_CERT_PASSWORD`.
- Branch/tag rulesets protecting `master` and release tags; required CI checks
  and SHA-pinned actions.

## Platform status and remaining work

| Platform | Current source | Required target state |
|---|---|---|
| Android phone/TV | Signed GitHub manifest path implemented in source; host debug path feature-gated | Provision keys/public key, publish a signed release, test install/upgrade/rollback on hardware; verify TV acceptance |
| Windows desktop | Undated/disabled menu placeholder; signed workflow path added | Wire menu to `eternal-update` fetch/verify, installer confirmation and rollback behavior; publish signed installer |
| Linux/RPM | No package/update path yet | Record RPM baseline, build signed RPM in CI, publish manifest entry, implement update consent flow |
| macOS | Planned | Build/sign/notarize path and manifest entry when macOS build exists |
| Android Wear | Development module, no update path | Decide release scope; if shipped add track, build job and manifest entry |
| Host `eternal-sync` | Dev-only host APK endpoints | Never authoritative; optional signed-artifact LAN cache only |

## Security acceptance checks

- Wrong signature, wrong key, malformed manifest, wrong channel, downgrade,
  unsupported protocol, wrong URL host, redirect to untrusted host, oversized
  response, digest/size mismatch and wrong APK signer/package/version must fail
  closed.
- Production Android workflow must reject missing release secrets and verify
  the signing certificate digest; no debug-signed public APK.
- Windows workflow must reject missing signing secrets and verify Authenticode
  signatures before upload.
- Release publication requires the protected environment and a manifest
  signature verified against the published public key.
