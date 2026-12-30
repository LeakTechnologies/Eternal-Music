# Platform support direction — 2026-10-20

User-requested scope. This document defines targets, not working-platform claims.
The currently validated desktop preview is Windows; a first native Fedora build,
Wayland launch/audio smoke and real FLAC import/playback are recorded, while
packaging and full Linux acceptance remain pending. macOS is planned and not yet
validated.

## Desktop support

Linux is a full product support target alongside Windows. Fedora with GNOME is
the user's primary Linux environment and should be the first Linux validation
baseline. Core library management, import, search, playlists, metadata and playback
must have equivalent supported capabilities, with native platform integration.
Unsupported features must be documented explicitly rather than hidden behind
a general claim of cross-platform support.

Validate building, launch, media decoding/output, seeking, volume, device changes,
file selection, Unicode paths, persistence and keyboard/accessibility behavior
on Fedora/GNOME, including a Wayland session. Verify desktop integration,
icons, application identity, file associations where applicable, installation,
upgrades and uninstall. Define supported Fedora versions and a suitable Linux
distribution/package route before promising coverage; RPM and Flatpak are
candidates, not selected implementations. Additional Linux distributions need
their own coverage statement.

macOS is a future desktop target. Preserve platform-independent library and
playback contracts now, then validate macOS audio, file access, desktop conventions,
installation/update delivery and supported architectures on real target systems.
Do not claim support from source portability alone.

Keep Windows-only legacy collation adapters isolated from the portable
application. Provide Linux/macOS implementations and comparison fixtures where
necessary. Installed third-party library automation is not a Linux prerequisite:
the migration design must address libraries supplied as files or copies, explain
acquisition limitations and preserve unsupported data. Device syncing and
encoders need validation per host platform as well as per device; Windows success
alone does not certify Linux.

## Future Eternal TV app and local-network streaming

Explore an Eternal music application for Android TV, with a television interface
adapted to Eternal's own library and capabilities. “Jukebox” is not the product
scope. This remains a future direction, not an implemented feature or a
replacement for the desktop milestone.

Browse and play the user's Eternal music collection over the local network, with
artists, albums, playlists, artwork, search, queue and Now Playing appropriate to a
large screen. Design for remote-control directional focus and select/back actions;
do not require a mouse, touch gestures or hover. Local-network streaming is an
explicit goal, not just an optional file-picker source.

Define how the TV connects to the library host, discovers or selects it, pairs
with it and streams its media. Keep library authority, playback ownership and
listening/count reconciliation explicit across host and TV. Handle unavailable
hosts, interrupted connections, seeking and buffering. Verify client codec support
and any required host conversion while preserving original files. Protocol,
hosting component and implementation architecture remain undecided; no external
streaming subscription is required by this local-collection design.

Television media layouts are internal research references for navigation and
presentation. These are references for experience research, not permission to
copy assets or a commitment to integrate external music services. This roadmap
does not add a separate television platform implementation.

## Acceptance and sequencing

Linux is part of the intended supported desktop product, not merely a speculative
post-maturity extension. Track a Fedora/GNOME build and end-to-end smoke milestone
alongside the ongoing evidence-led fidelity work. Do not let new platform
implementations silently replace unresolved reference semantics.

macOS follows as a planned future desktop port; Android TV remains exploratory.
The initial Fedora build/launch/audio and FLAC verification notes live in the
[Linux/Fedora desktop record](linux-desktop.md).
Current progress estimates predate these explicit platform requirements and do
not measure readiness for a fully supported multi-platform release.

## Linux implementation baseline (2026-12-30)

The first Linux development and acceptance baseline is the owner's Fedora 44
GNOME/Wayland budget laptop (Acer Aspire 3, dual-core AMD A9-9420, 7.2 GiB RAM,
rotational HDD). Build prerequisites, performance checks, known non-Windows
gaps and the acceptance checklist are recorded in
[Linux/Fedora desktop](linux-desktop.md).

The Windows desktop is the family-library host for now; the Linux desktop is
primarily a connected client with offline copies. A Raspberry Pi or Orange Pi
headless server is planned to replace the Windows host later through a planned
migration tool; the agreed model and migration sequence are in
[family library and host migration](family-library-and-host-migration.md).
These are recorded decisions, not claims of implemented Linux or network
support.
