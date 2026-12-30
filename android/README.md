# Eternal for Android

Status: **working development preview**, Android `0.1.24` (25). The client pairs
with a desktop host, restores its connection, browses Home and library categories,
opens albums/artists and streams through a shared MediaSession playback service.
Home/Search/Library navigation includes a global owned-library search and
Songs search plus file-format filters (including FLAC). Live host status and
counted reconnects retain cached browsing and pairing through outages. An optional
local display name is editable in Settings; it is not a network account.
Artwork-led Albums, searchable Artists, detailed collections and Back navigation
are part of the current mobile client.
The current artwork/gesture pass resets covers per track, adds left/right swipes
on full-player artwork, and supplies authenticated artwork to Android system media.
Mini/full players, artwork, seek, shuffle/repeat, queue inspection and Original /
Mobile streaming profiles exist. This is not release acceptance.

See [mobile integration](../docs/mobile-integration.md) and the
[version ledger](../docs/platform-versions.md).

## Toolchain

- JDK 21 (`JAVA_HOME`).
- Android SDK at `H:\Android\sdk` with platform 36, build-tools 36.0.0 and
  platform-tools. `compileSdk`/`targetSdk` are 36 because the test device is
  Android 16/API 36.
- Gradle 9.1.0 through the wrapper; AGP 9.0.1; Kotlin 2.3.20; Compose BOM
  2026.03.01.
- `local.properties` is machine-specific and ignored. The SDK path is not
  committed.

## Build and install

```powershell
$env:ANDROID_HOME = 'H:\Android\sdk'
$env:JAVA_HOME = 'H:\Example\REA\tools\jdk21\jdk-21.0.12.1+1'
$env:GRADLE_USER_HOME = 'H:\gradle'
.\gradlew.bat --no-daemon assembleDebug
adb install -r app\build\outputs\apk\debug\app-debug.apk
adb shell am start -n com.leaktechnologies.eternal/.MainActivity
```

The first build downloads the Gradle distribution and dependencies; later
builds reuse `H:\gradle`.

## Test device

Pixel 8 Pro (`husky`), Android 16/API 36, build `BP4A.260105.004.E1`,
arm64-v8a, USB debugging authorized. An emulator is explicitly out of scope for
now; no firmware or BIOS change was made.

## Remaining work

- Broader full-player visual acceptance; the first refinement and compact/large-text checks passed.
- Lyrics display for host-owned tracks (local sidecar and configured timed fallback); local phone-file lyrics and desktop manual matching remain pending.
- Offline music downloads, integrity checks, storage management and recovery.
- Playback failure, background/process-death and reconnect acceptance.
- Broader Compose coverage: the checked-in test still targets the older pairing UI.
- Signed release/update verification. The existing update flow is a development path.
- An emulator is not required; physical-device testing is the current approach.

## Instrumented tests are destructive

Do **not** run `:app:connectedDebugAndroidTest` against a personal phone. The
Android Gradle plugin uninstalls the app after the run, which deletes its data,
and some UI tests clear the saved connection preferences. Use a dedicated test
device or an emulator for instrumentation.

`android\scripts\install-latest.ps1` installs one device with `adb install -r`,
which preserves app data and the remembered desktop session.

## Updating phones

For development, install once over USB or pair **Wireless debugging**, then push
every build to every attached phone with:

```powershell
powershell -File android\scripts\push-latest.ps1
```

The script builds `assembleDebug` once, excludes the TV, installs on every
remaining phone with `-r` and prints each installed version. One phone failing
does not stop the others. `-NoBuild` uses the current APK, `-Serial` restricts
the push to one phone, `-DryRun` lists the selected devices, and `-Launch` opens
Eternal after installation.

`install-latest.ps1` remains available for one explicitly named device. With
more than one device connected, `push-latest.ps1` is the normal path; a TV is
never selected because it is filtered out before installation.

### Wireless debugging and Tailscale

Android's **Wireless debugging** advertises a Wi-Fi/LAN endpoint; it is not a
Tailscale endpoint. With Tailscale active on the phone, the wireless-debugging
IP can show as unavailable and ADB can refuse the old IP/port. That is a
reachability failure, not necessarily a lost authorization.

- Use **USB ADB** for installs and log capture while Tailscale stays active for
  app/sync testing.
- Or disable Tailscale briefly, pair/connect wireless ADB, then re-enable it.
- Do not re-pair unless `adb` reports `unauthorized`; a changed IP/port or
  `failed to connect` only needs the current address, not a new pairing code.

Version information lives in Settings; the main library screens stay focused on music. User-facing remote updates are not this adb loop:
they will use signed GitHub Releases (see
[platform versions](../docs/platform-versions.md)).

## Device data safety

`connectedDebugAndroidTest` may uninstall the app and clear its saved pairing on
the devices it targets. Do not run it against the TV, a phone with user data, or
any device the owner has not explicitly cleared for testing. Use the
`install-latest.ps1` / `adb install -r` path, which keeps app data and the saved
desktop session.

## Current working slice

```powershell
# host: serve the Git-ignored test library over USB
cargo run -p eternal-sync -- --folder android\test-library --bind 127.0.0.1 --port 47831 --code 123456
adb reverse tcp:47831 tcp:47831

# install and launch straight into pairing
adb install -r android\app\build\outputs\apk\debug\app-debug.apk
adb shell am start -n com.leaktechnologies.eternal/.MainActivity `
  --es eternal.host http://127.0.0.1:47831 --es eternal.code 123456
```

The library lists and streams; Media3 provides play/pause and seek. The host
serves original bytes with byte ranges. Over Wi-Fi, bind `0.0.0.0` (or the LAN
address) and enter the desktop's address instead of the loopback one.
