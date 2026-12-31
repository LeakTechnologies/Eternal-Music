# Linux/Fedora desktop: baseline and implementation plan

Status: owner direction and development baseline recorded 2026-12-30. This is
not a claim that Linux is built, packaged or validated. The only validated
desktop preview remains Windows until the acceptance checklist below is observed
on Fedora/GNOME.

## Owner direction and product role

Linux is a full desktop support target alongside Windows, with Fedora on GNOME
as the first baseline ([platform support](platform-support.md)). The first Linux
development and acceptance machine is also the owner's primary client machine:

- The Windows desktop is the family-library **host** until a headless server is
  introduced.
- The Linux/Fedora desktop is primarily a **connected client** with offline
  copies, not a second independent library authority while connected.
- A Raspberry Pi or Orange Pi headless Eternal server is planned for a few months
  after this work begins. It will take over the host role through a planned
  migration tool; see [family library and host migration](family-library-and-host-migration.md).
- The Linux build still supports standalone use and the embedded host for
  completeness; being a client first is a priority order, not a removal of the
  full desktop target.

## Development and acceptance baseline

Recorded 2026-12-30 on the development machine, using only non-sensitive
hardware and session facts:

| Area | Baseline |
|---|---|
| Machine | Budget x86_64 laptop (2018) |
| CPU | AMD A9-9420, 2 cores / 2 threads, 1.4-3.0 GHz, x86_64 |
| Memory | 7.2 GiB RAM; zram swap also configured |
| Storage | 1 TB rotational SATA HDD; root and `/home` on the same partition |
| Graphics | AMD Radeon R5 "Stoney" integrated plus R5 M230 discrete |
| OS/session | Fedora 44 Workstation, GNOME Shell 50, Wayland, kernel 6.19.10 |
| Build state at recording | No Rust toolchain or FFmpeg/ALSA/Wayland development headers installed; `ffmpeg` 8.0.1 CLI installed |

This machine is the development and primary acceptance baseline. It is not the
floor: support for hardware older than 2018 is a goal, subject to measurement.
The practical minimum profile to confirm is a dual-core x86_64 CPU, 4 GiB RAM,
an HDD, and basic OpenGL or the software renderer. Builds must use the generic
x86_64 target and must not require `-C target-cpu=native` or runtime AVX2.

Restricted-resource proxies (one-core CPU affinity, memory/CPU cgroup limits,
cold-cache runs) may approximate slower machines for regression checks, but they
are not a substitute for physical-hardware certification. Record them as proxies,
not verified hardware.

## Build prerequisites and commands

The Fedora packages below are the intended set and must be verified when the
toolchain is installed. `FFMPEG_DIR`, `PKG_CONFIG_PATH` and `LIBCLANG_PATH` may
need adjustment for a non-default development install, as on Windows.

Verified Fedora 44 Workstation packages (installed by the owner on 2026-12-30):

```sh
sudo dnf install -y \
  gcc gcc-c++ glibc-devel kernel-headers make binutils \
  pkgconf-pkg-config clang clang-devel \
  alsa-lib-devel ffmpeg-free-devel \
  wayland-devel libxkbcommon-devel libxkbcommon-x11-devel \
  libX11-devel libxcb-devel mesa-libGL-devel mesa-libEGL-devel \
  fontconfig-devel libXrandr-devel libXi-devel libXcursor-devel libXinerama-devel
```

Verified versions on the baseline at that point: rustc/cargo 1.101.0 installed
user-locally through rustup; FFmpeg-free development libraries 8.1.4 (libavcodec
62.28.104, libavformat 62.12.104); alsa-lib 1.2.16.1; wayland-client 1.26.0;
libxkbcommon 1.13.1; clang/libclang 22.1.8. `ffmpeg-free-devel` supplies the
FFmpeg 8 headers and pkg-config files used by `native-ffmpeg`; verify codec
coverage for the conversion/decoder matrix in acceptance.

Development and check commands:

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p eternal-app --features native-ffmpeg
```

On the baseline laptop, use `CARGO_BUILD_JOBS=2` for parallel cargo work. A
lower-debug-info iteration build (for example `CARGO_PROFILE_DEV_DEBUG=0`) and a
faster linker are development options, not packaging requirements. Release/LTO
packaging should run in CI rather than being the routine local loop.

## Current Linux gaps

These are the known non-Windows stubs and absent capabilities at the time of
recording; implement them behind a platform boundary rather than scattering more
`cfg` branches through the UI:

- Default library/music locations use `USERPROFILE`; XDG configuration is used
  in part by `eternal-app`, while `eternal-sync` uses a different spelling/path.
  A single XDG layout and migration decision is needed.
- Native pickers (library XML, audio/archive files, images, folders, output
  folder) return "not implemented" on non-Windows builds.
- HTTP/HTTPS lookups, clipboard text/image, file-manager reveal and trash
  deletion have explicit non-Windows errors.
- Single-instance handling and CD-ROM access are Windows-only. External file
  drop now has a Wayland bridge (`linux_file_drop.rs`): it attaches a
  `wl_data_device` to the window's existing `wl_display`, accepts
  `text/uri-list`, and feeds the normal add-file/archive import pipeline. X11
  (and non-Wayland) sessions still report file drop as unavailable and need a
  separate XDND bridge.
- Platform accent colour, reduced motion, text scale and multi-monitor data have
  stubbed non-Windows implementations. Wayland window positioning restrictions
  must be documented rather than simulated.
- Smart-playlist refresh references the Windows-only legacy comparator
  unconditionally; the non-Windows path needs an explicit comparator and tests.
- No Linux credential vault, connected-client/desktop download manager,
  package, desktop entry, app identity, installer or upgrade/uninstall flow
  exists yet.
- Linux CI runs default-feature checks on Ubuntu, and a Fedora 44 job runs the
  workspace tests with `native-ffmpeg` and publishes a release x86_64 binary
  artifact. Real audio output, GUI launch and Fedora packaging validation remain
  separate checks.

## Tracker map

Milestone `Linux/Fedora desktop`:

- #280 establish Fedora/GNOME build baseline
- #281 XDG paths, state and credential vault
- #282 XDG portal file/folder dialogs
- #283 clipboard, Trash and file reveal
- #284 single instance, file drop, CD-ROM and system appearance
- #291 Fedora packaging and desktop integration
- #292 budget-hardware performance measurement
- #278 Fedora/GNOME smoke test on older hardware (acceptance/evidence issue)

## Implementation order

1. **Baseline:** install/record prerequisites, fix the non-Windows build blocker,
   document the verified commands, add a reproducible Linux build check, and
   record performance and smoke evidence.
2. **Platform boundary and minimal desktop:** XDG paths/state and secure
   credential storage, portal file dialogs, PipeWire/ALSA verification, and the
   adapter seam for Windows/Linux implementations.
3. **Connected client and offline copies:** pair with a host, browse/stream the
   family catalog, download verified Original copies, cold-start offline
   playback, storage controls and offline event queueing. See
   [family library and host migration](family-library-and-host-migration.md).
4. **Family-library contribution and dedupe:** upload local additions to the
   host, track pending/accepted/duplicate states and retain copies rather than a
   second library. Extract the GUI-independent host core needed by the future
   headless server.
5. **Remaining adapters and performance:** clipboard, trash, reveal,
   single-instance, file drop, CD-ROM, system appearance/accessibility, bounded
   image caches and worker counts, and HDD-friendly scanning/artwork.
6. **Linux version track:** Linux has its own version track (OD-046). The
   existing RPM package's Version/Release baseline is recorded in the version
   manifest/ledger; RPM `Version` follows the Linux `versionName` and `Release`
   includes the monotonic Linux build code. Do not reset it to match Windows or
   Android.
7. **Packaging and acceptance:** Fedora RPM/system-library route first unless
   the owner selects otherwise, desktop entry/metainfo/icons/app identity,
   install/upgrade/uninstall validation, and the full platform support checklist.

## Performance and resource checks

Record first, then set regression budgets for the baseline laptop:

- cold launch to an interactive window;
- time to first audible playback and seek response;
- search keystroke-to-result and scrolling/table responsiveness;
- library import/probe time on the rotational HDD;
- cover extraction throughput and cache/RSS memory with a realistic library;
- audio underruns/glitches while scrolling or importing on two cores.

Existing thread-local image caches and cover workers must be bounded and scaled
to available cores. Long work stays off the UI thread; transfers and hashing
stream in bounded buffers. Measure both idle and loaded memory.

## Verification log

### 2026-12-30 — Fedora CI build and artifact

- CI job `linux build (Fedora)` runs on Fedora 44 with the documented packages,
  executes `cargo test --workspace --features eternal-app/native-ffmpeg --locked`,
  builds `eternal-app` in release mode with `native-ffmpeg`, strips it and
  uploads `eternal-app-linux-x86_64` with a SHA-256 digest.
- The pull-request run passed all jobs; the downloaded artifact matched its
  digest, reported as an x86_64 ELF, and linked system `libavcodec.so.62`,
  `libavformat.so.62`, `libavutil.so.60`, `libasound.so.2` and
  `libfontconfig.so.1`.

### 2026-12-30 — Fedora 44 baseline build (integration branch)

- Prerequisites recorded above were installed by the owner; rustc/cargo 1.101.0
  are user-local via rustup.
- `cargo check --workspace --all-targets --locked` passed on Fedora 44 with
  warnings only after the non-Windows comparator, type and warning fixes.
- `cargo check --workspace --all-targets --features eternal-app/native-ffmpeg
  --locked` passed against system FFmpeg 8.1.4 development libraries and
  libclang 22.1.8.
- `cargo build -p eternal-app --bin eternal-app --features native-ffmpeg
  --locked` produced an x86_64 ELF debug binary (23m55s on the 2-core HDD
  laptop); `ldd` confirmed libavcodec.so.62, libavformat.so.62, libavutil.so.60,
  libswresample.so.6, libasound.so.2 and libGL.so.1 links.
- Non-app workspace tests passed on Fedora, including `eternal-core` (123 lib
  tests plus integration suites), `eternal-sync` (70), `eternal-audio` (5),
  `eternal-backdrop` (6), `eternal-db` and `eternal-windows`.
- `eternal-app` tests: 190 passed, 3 failed, 2 ignored at `da8ba704`. The three
  failures are pre-existing integration feature/logic assertions
  (`credit_enrich` planning, `get_info` performer chips, joint comma album
  artist ownership), not Linux build failures.
- Linux portability fixes found by these runs: `probe.rs` now splits `PATH` with
  `std::env::split_paths` so `ffprobe` is found on Unix; artwork/organize tests
  use platform-native paths; the skip-import fixture uses a unique temp file.
- Known remaining lint debt: `RUSTFLAGS=-D warnings` still reports pre-existing
  dead-code/unused items in `eternal-app` and two unused-dependency manifest
  warnings. These are unrelated to Linux compilation and were not removed while
  the corresponding features are in flight.
- GNOME 50 / Wayland foreground smoke (isolated HOME/XDG config, disposable
  6-second FLAC and minimal library XML, debug `play-row:0`): window created at
  ~108 ms and shown at ~152 ms, event loop ready at ~486 ms, library model ready
  at ~489 ms, process stayed alive; stdout reported native 44100 Hz/2 ch output
  ("stream 44100 Hz / 2 ch -> device 44100 Hz / 2 ch (native)") and one completed
  play; PipeWire showed the `eternal-app` client feeding both stereo outputs
  through `Built-in Audio Analog Stereo`; the listening SQLite store recorded one
  qualified playback session and listen event. GNOME Shell's direct
  `ScreenshotWindow` D-Bus call is denied for this session, so a visual capture
  still needs the screenshot portal with owner approval.
- Real-file import/playback smoke (2026-12-30): a 13.7 MB 16-bit/44.1 kHz stereo
  FLAC (103.6 s, embedded artwork) was copied without modifying the original and
  added through the normal debug add-path pipeline to an isolated library. With
  the rebuilt binary, `ffprobe` discovery worked without an override; track
  metadata, size, duration and artwork were extracted, the SQLite/XML library
  persisted two tracks, and playback opened an active 44100 Hz/2 ch PipeWire
  stream with an open playback session. This validates the decoder, probe,
  artwork and persistence path on a real file, not just a synthetic tone.
- Wayland external file drop verified interactively on 2026-12-30: dragging
  files from GNOME Files produced `import file drop received 1 path(s)` and
  `import file drop received 2 path(s)` in the isolated diagnostics log, and
  the disposable library grew from 1 to 4 tracks through the normal probe/import
  pipeline. X11/non-Wayland still reports file drop unavailable (XDND remains
  a follow-up).
- Pending: native-feature test run, visual evidence via the screenshot portal,
  Linux packaging and adapter implementation.

## Acceptance checklist

Until each item is observed on Fedora/GNOME (Wayland first), Linux support is not
claimed:

- Build, launch, media decode, CPAL/ALSA output through PipeWire, seeking, volume
  and device changes;
- file selection, Unicode paths, persistence, keyboard/menu and accessibility
  behavior, including GNOME/Wayland shortcuts;
- desktop integration, icons, application identity, file associations where
  applicable, install, upgrade and uninstall;
- family-library client mode, verified downloads, offline playback, local
  addition contribution and duplicate handling;
- supported Fedora version range and packaging route recorded explicitly;
- unsupported features and older-hardware limits documented rather than hidden.

Raw captures, logs and performance traces belong in the ignored
`evidence/linux/` folder. Only sanitized technical summaries and commands go in
docs, issues and commits.
