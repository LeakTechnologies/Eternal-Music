# Eternal for Android

Status: **working development preview**, Android `0.1.306` (307). The client
pairs with a desktop host, restores its connection, browses Home and library
categories, opens albums/artists and streams through a shared MediaSession
playback service.

Home/Search/Library navigation includes a global owned-library search and Songs
search plus file-format filters (including FLAC). Live host status and counted
reconnects retain cached browsing and pairing through outages. An optional local
display name is editable in Settings; it is not a network account. Artwork-led
Albums, searchable Artists and detailed collections are part of the current
mobile client.

The current artwork/gesture pass resets covers per track, adds left/right
swipes on full-player artwork, and supplies authenticated artwork to Android
system media. Mini/full players, artwork, seek, shuffle/repeat, queue inspection
and Original / Mobile streaming profiles exist. The mobile accessibility pass
normalises all 65 themes to WCAG AA, raises primary phone targets to 48 dp,
scales search/action surfaces with system font size, and guards the mini/full
player lava scrim and player inks against bright artwork tones.

See [mobile integration](../docs/mobile-integration.md),
[Android TV](../docs/android-tv.md),
[release channels](../docs/update-channel-plan.md) and the
[version ledger](../docs/platform-versions.md).

## Toolchain

- JDK 21 (`JAVA_HOME`).
- Android SDK with platform 36, build-tools 36.0.0 and platform-tools.
- Gradle through the wrapper; AGP 9.0.1; Kotlin 2.3.20; Compose BOM
  2026.03.01.
- `local.properties` is machine-specific and ignored. The SDK path is not
  committed.

## Build and install

Set your local `ANDROID_HOME`, `JAVA_HOME` and optional Gradle cache path in
your shell; do not commit them. Then run:

```powershell
.\gradlew.bat --no-daemon :app:testDebugUnitTest
.\gradlew.bat --no-daemon :app:assembleDebug
adb install -r app\build\outputs\apk\debug\app-debug.apk
adb shell am start -n com.leaktechnologies.eternal/.MainActivity
```

Before any Android build or device install, run the repository text check:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File android/scripts/check-text-encoding.ps1
```

Instrumented tests are destructive. Do **not** run
`:app:connectedDebugAndroidTest` against a personal phone: the Android Gradle
plugin uninstalls the app after the run, deleting its data, and some UI tests
clear saved connection preferences. Use a dedicated test device or emulator.

## Updates

Public builds check for updates only on an explicit user action. Settings -
Check for updates fetches the signed GitHub Releases manifest over HTTPS,
verifies its Ed25519 signature and artifact digest, and shows an install
confirmation before handing the APK to Android's installer. No paired desktop is
needed and no bearer token is sent to the public release server.

Development host APK serving is not part of the public update flow. It is
compiled only with the `dev-host-updates` Cargo feature and requires
`ETERNAL_DEV_HOST_UPDATES=1` at runtime; the desktop host must also be started
from a build with that feature enabled. Public release builds never expose
`/api/v1/app/android.*` or local Gradle output discovery.

Release builds require the production Android signing environment supplied by
the protected CI release environment. See [releases](../docs/releases.md).

## Current working slice

```powershell
# host: serve a local test library over USB
cargo run -p eternal-sync --features dev-host-updates -- --folder android\test-library --bind 127.0.0.1 --port 47831 --code <pairing-code>
adb reverse tcp:47831 tcp:47831

# install and launch straight into pairing
adb install -r android\app\build\outputs\apk\debug\app-debug.apk
adb shell am start -n com.leaktechnologies.eternal/.MainActivity `
  --es eternal.host http://127.0.0.1:47831 --es eternal.code <pairing-code>
```

The desktop host update endpoints also require `ETERNAL_DEV_HOST_UPDATES=1` and
`ETERNAL_APK` (or the Gradle debug output under the checkout). The library lists
and streams; Media3 provides play/pause and seek. The host serves original bytes
with byte ranges. Over Wi-Fi, bind the LAN address instead of loopback and enter
the desktop address on the phone.
