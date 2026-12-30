# Releases

Status reviewed: 2026-12-30.

The public release workflow is [`.github/workflows/release.yml`](../.github/workflows/release.yml).
GitHub Releases at `LeakTechnologies/Eternal-Music` is the sole public update
authority; the latest release page is the human-facing download index and the
signed `eternal.json` asset is the machine-readable contract. See
[release channels and update plan](update-channel-plan.md) for the complete
channel and manifest design.

## Channels and tags

- `v<major>.<minor>.<patch>` - stable release, published as the latest release.
- `v<major>.<minor>.<patch>-pre.N` - opt-in beta pre-release, marked as a
  pre-release and never served as `latest`.

A tag must match a current platform version in
[`versions/manifest.json`](../versions/manifest.json), and the build files must
match the manifest. The workflow runs the same manifest/ledger check as CI and
rejects missing signing configuration. Manual dispatch is accepted only from
`master`.

## What a release contains

| Asset | Purpose | Signing |
|---|---|---|
| `eternal.json` | Signed release manifest: channel, platform versions/builds, protocol range, URLs, sizes, SHA-256 | Detached Ed25519 signature |
| `eternal.json.sig` | Hex Ed25519 signature over the exact `eternal.json` bytes | Ed25519 release key |
| `Eternal-<android-version>-android.apk` | Android phone and TV shared APK | Production Android release key |
| `Eternal-<windows-version>-windows-x64-setup.exe` | Per-user Windows installer | Authenticode certificate |
| `Eternal-<windows-version>-windows-x64.zip` | Portable Windows build | Authenticode certificate on the executable |
| `*.sha256` | Digest for each download | Manifest signature covers the manifest; compare downloads to these files |
| `release-notes.md` | Generated release-page table and links | Not published as a separate asset; becomes the release body |

Linux/RPM, macOS and Wear artifact jobs are not enabled yet. Android phone and
TV share one APK track; a separate TV APK is not required.

The Android APK is built with `:app:assembleRelease` and the production signing
identity. The workflow refuses to publish when the release signing secrets or
release certificate digest are absent. Debug-signed APKs are development
artifacts only.

The Windows installer and executable are signed with the imported Authenticode
certificate; the workflow verifies `Get-AuthenticodeSignature` before upload
and rejects missing signing secrets. The Windows job is enabled only when the
repository variable `WINDOWS_SIGNING_ENABLED` is `true`; until a trusted
Authenticode certificate is provisioned, releases publish the Android track
only. `scripts/build-windows-release.ps1` still accepts an unsigned local build
when `-SigningThumbprint` is omitted; that path is for local development and
must not be published.

## Signing and environment setup

Production signing material belongs in the protected `release` GitHub
environment and repository/environment configuration, never in the repository:

- `UPDATE_MANIFEST_PUBLIC_KEY` variable: 64-character hex Ed25519 public key.
- `UPDATE_MANIFEST_SIGNING_KEY_HEX` secret: 32-byte Ed25519 seed hex. Keep an
  offline backup and define rotation/revocation before first use.
- `ANDROID_RELEASE_KEYSTORE_BASE64`, `ANDROID_RELEASE_KEYSTORE_PASSWORD`,
  `ANDROID_RELEASE_KEY_ALIAS`, `ANDROID_RELEASE_KEY_PASSWORD`,
  `ANDROID_RELEASE_CERT_SHA256` secrets.
- `WINDOWS_CERT_PFX_BASE64`, `WINDOWS_CERT_PASSWORD` secrets.

The release job signs the manifest in the protected environment and verifies
the signature against the configured public key before publishing. Configure
required reviewers and restrict who can approve/deploy the environment. See
[CONTRIBUTING.md](../CONTRIBUTING.md) for local checks.

## Publishing

Create an annotated tag from a checked `master` commit and push it:

```powershell
git tag -a v0.1.300-pre.1 -m "Eternal 0.1.300-pre.1"
git push origin v0.1.300-pre.1
```

The version above is an example of the required tag shape, not a claim about
the next release. A maintainer can also dispatch from `master`:

```powershell
gh workflow run release.yml --ref master -f version=0.1.300-pre.1 -f channel=beta
```

The publish job builds the manifest from `versions/manifest.json` and the staged
artifacts, signs it, regenerates the release-page table, and publishes the
GitHub Release. Existing release assets are not overwritten.

## FFmpeg pin

The Windows build needs FFmpeg headers, import libraries and runtime DLLs. Hosted
runners do not have those, so the workflow downloads a BtbN LGPL shared build and
verifies it against a SHA-256 before extracting it:

- archive: `ffmpeg-n8.1-latest-win64-lgpl-shared-8.1.zip`
- digest: recorded in `release.yml`

The `latest` tag at BtbN is mutable. The digest is the actual pin: if the asset
changes, the workflow fails instead of silently building against new libraries.
Update the URL and digest together when moving FFmpeg versions.

The build stages the FFmpeg DLLs beside `Eternal.exe` and fails if the FFmpeg
licence is missing. The distribution includes `licenses/ffmpeg-LICENSE.txt`,
the project `licenses/LICENSE`, `licenses/THIRD_PARTY_NOTICES.md`,
`licenses/TRADEMARKS.md`, font licence texts and theme palette notices. Android
builds include the project licence, third-party notices, trademark policy, font
licences and theme notices under `assets/licenses/`.

## Inno Setup

[`installer/eternal.iss`](../installer/eternal.iss) is a per-user Inno Setup
package with Eternal's own copy. It installs the executable, the FFmpeg runtime,
the licence files and the chosen shortcuts. It does not install a bundled
browser, runtime, codec pack or other unrelated software.

The release build installs Inno Setup 6.7.1 on the runner only to compile the
package. `scripts/build-windows-release.ps1` accepts `-SkipInstaller` for local
staging checks and `-Iscc` when the compiler is not on `PATH`.

## Verification before promoting a build

1. Download the artifact and `.sha256`; compare the digest.
2. Verify `eternal.json` against `eternal.json.sig` and the published public key.
3. Install the Windows package on a clean profile, launch it and uninstall it.
   Confirm the library and settings survive and that the signature is valid.
4. Install the signed APK over the previous release build (or document the
   one-time migration from debug builds) and confirm library, pairings and
   settings are intact. Verify TV installation and reboot retention on hardware.
5. Exercise playback, artwork, conversion and one host pairing path on the
   installed builds.
6. Run the dependency, licence and compliance checks; confirm provider keys are
   not shipped and licence bundles are complete.
