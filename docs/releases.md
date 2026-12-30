# Releases

Status reviewed: 2026-10-26.

The pre-release pipeline is [`.github/workflows/release.yml`](../.github/workflows/release.yml).
It builds both products from one tagged commit and publishes them together.

## What a pre-release contains

| Asset | Purpose | Signing |
|---|---|---|
| `Eternal-<version>-android.apk` | Phone build | Debug key |
| `Eternal-<version>-windows-x64-setup.exe` | Per-user Windows installer | Unsigned |
| `Eternal-<version>-windows-x64.zip` | Portable Windows build | Unsigned |
| `*.sha256` | Digest for each download | — |

The Android APK is deliberately **debug-signed** for this phase. CI restores the
same debug keystore the desktop development machine has used, so an installed
debug build updates in place and keeps its library and pairings. A fresh CI
keystore would change the signing identity and force an uninstall; the workflow
refuses to publish if `ANDROID_DEBUG_KEYSTORE_BASE64` is absent.

The Windows installer is **unsigned** until an Authenticode certificate exists.
Windows may therefore show a SmartScreen warning. The installer is per-user and
does not need an administrator. It replaces files under `%LOCALAPPDATA%\Eternal`;
the music library, settings and paired-device data live outside that directory
and are not removed by install or uninstall.

## Publishing

No public release tag has been published yet. A tag push publishes
automatically when a version is ready:

```powershell
git tag -a v0.1.27-pre.1 -m "Eternal 0.1.27-pre.1"
git push origin v0.1.27-pre.1
```

The version above is an example of the required tag shape, not a claim about
the next release.

The tag must use the `v<major>.<minor>.<patch>-pre.<n>` shape, and the Android
`versionName` must equal the version before the `-pre` suffix. The workflow
checks both instead of publishing a mislabelled build.

A maintainer can also run it manually:

```powershell
gh workflow run release.yml --ref master -f version=0.1.27-pre.1
```

The publish job creates or uses `v<version>` and marks the GitHub Release as a
pre-release. Release notes are generated from the commits since the previous
release, with the platform/signing notes prepended.

## Signing secret

`ANDROID_DEBUG_KEYSTORE_BASE64` is the base64 form of the existing
`~/.android/debug.keystore`. It is stored as a GitHub Actions secret, never in
the repository. To set it on a new machine:

```powershell
$b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $env:USERPROFILE '.android\debug.keystore')))
$b64 | gh secret set ANDROID_DEBUG_KEYSTORE_BASE64 --repo LeakTechnologies/Eternal-Music
```

Rotating or regenerating the debug keystore changes the APK signing identity.
Treat that as a deliberate migration, not a routine key refresh: existing
installations will need to uninstall before they can install a differently
signed build.

## FFmpeg pin

The Windows build needs FFmpeg headers, import libraries and runtime DLLs. Hosted
runners do not have those, so the workflow downloads a BtbN LGPL shared build and
verifies it against a SHA-256 before extracting it:

- archive: `ffmpeg-n8.1-latest-win64-lgpl-shared-8.1.zip`
- digest: recorded in `release.yml`

The `latest` tag at BtbN is mutable. The digest is the actual pin: if the asset
changes, the workflow fails instead of silently building against new libraries.
Update the URL and digest together when moving FFmpeg versions, then rebuild and
verify MP3/AAC/FLAC conversion and playback before publishing.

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
package. `scripts/build-windows-release.ps1` also accepts `-SkipInstaller` for
producing and checking the portable staging directory locally, and `-Iscc` when
the compiler is not on `PATH`.

## Verification before promoting a build

1. Download the `.sha256` and artifact; confirm the digest.
2. Install the Windows package on a clean profile, launch it, and uninstall it.
   Confirm the music library and settings survive both operations.
3. Install the APK over the previous debug build without uninstalling. Confirm
   the library, pairings and settings are intact.
4. Exercise playback, artwork, conversion and one host pairing path on the
   installed builds.
5. Run the dependency and licence audit; verify the packaged `licenses/` folder
   (Windows) or `assets/licenses/` assets (Android) contains the project licence,
   third-party notices, trademark policy, font licences, theme notices and any
   FFmpeg licence.
   Confirm provider keys/secrets are not shipped and provider terms are current.
6. Only then treat the next version as the candidate for the signed stable
   channel.

This pipeline does not yet publish the signed update manifest or enable in-app
updates from GitHub Releases. Those remain the stable-channel work described in
[platform versions](platform-versions.md#remote-update-design).
