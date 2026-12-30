# Mobile compliance checks

Eternal runs the offline Greenlight pre-submission scanner in CI to keep
Android/store-policy drift visible. The scan covers the Android manifest,
Gradle configuration, permissions, foreground services, exported components,
Play Billing version and native page/ABI checks where applicable. No account or
upload is involved.

## Local run

Install Greenlight v0.2.0 (or a newer reviewed version) and run:

```powershell
greenlight preflight . --format json --output greenlight-report.json
```

The CI job downloads the pinned v0.2.0 Linux amd64 release after verifying its
SHA-256 and uploads `greenlight-report.json` as an artifact. It does not use
`--exit-code` while the direct-APK distribution finding below remains an
explicit product decision; the report is still visible on every run.

## Current scan result (2026-12-30, v0.2.0)

- Package: `com.leaktechnologies.eternal`
- Target SDK: 36
- Findings: 1 HIGH, 0 CRITICAL, 0 WARN, 0 INFO.
- HIGH: `REQUEST_INSTALL_PACKAGES` is declared in `AndroidManifest.xml`.

`REQUEST_INSTALL_PACKAGES` is required for the current direct GitHub Releases
APK update flow: the app downloads a verified APK and hands it to Android's
package installer with explicit confirmation. The permission is not used to
install other apps. It is expected to be flagged for store distribution because
stores use their own update APIs and restrict this permission.

If Eternal later ships through a store track, add a store build flavor that
removes `REQUEST_INSTALL_PACKAGES` and uses the store's update API; keep the
direct-release flavor for GitHub APK users. Do not silently remove the
permission from the direct-release build while that update path is active.
