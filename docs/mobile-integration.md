# Android client and local sync host

Status reviewed 2026-10-26 at `c2b661f`: Android 0.1.28 (29) and Windows
0.1.28. Pairing, UDP LAN discovery, remembered connections, streaming, artwork,
Home, album/artist pages, queue inspection and MediaSession background playback
are implemented. Original/Mobile streaming profiles exist. Phone-only Original per-track
downloads, SHA-256 verification and local playback are now implemented; batch
downloads, storage management and release acceptance remain unfinished. TV has
no download UI. Historical proposals
below describe the intended system, not a checklist of completed features.

## Owner direction

- **Android first.** iOS is planned later, after the Android app has some
  stability.
- A **full Android app**, not a thin demo, stabilized before scope expands.
- The desktop library remains the authority. The phone browses and plays the
  library, streams over the local network, and may keep downloaded copies for
  offline use.
- USB and Bluetooth were part of the initial idea; local-network transport
  changes their role rather than dropping them.

## Platform constraints

Mobile media clients use local-network discovery and multicast for host
connection, Bluetooth for remotes or output devices, and app-owned storage for
offline copies. None of that makes USB or Bluetooth a bulk library transport.
Eternal therefore treats Wi-Fi/LAN, USB networking and Bluetooth as distinct
link roles below rather than assuming one protocol for every path.

## Transport decision

- **Wi-Fi/LAN is the data transport.** It is the only path the artifacts use for
  library data and the only one that can stream lossless files at library scale.
- **USB is for bulk file copy or a network link.** A phone can expose storage
  over MTP, or enable USB tethering so the same HTTPS service is reachable over
  the USB network. There will be no second, USB-specific streaming protocol.
- **Bluetooth is for control/output.** BLE can carry pairing and transport
  commands; A2DP remains the OS output path. It is not a library transport.
- One protocol, three link types, is the maintainable shape.

## Architecture (proposed)

### Host: `eternal-sync` in the desktop app

A portable Rust crate (no `eternal-windows` dependency) that exposes the local
library read-only:

- mDNS service (`_eternal._tcp`) with manual address fallback.
- Pairing: desktop shows a one-time code; the phone exchanges it for a per-device
  token. Devices can be listed and revoked.
- `GET /api/v1/catalog` with a library revision/ETag, including ordered
  playlist membership and optional play counts; `GET /api/v1/stream/{id}`
  with byte ranges; `GET /api/v1/download/{id}` with size and SHA-256;
  `GET /api/v1/art/{id}` returns the folder cover when the scan found one,
  otherwise the embedded picture extracted through ffmpeg, cached in host
  memory; `POST /api/v1/play` records a played catalog track through the
  desktop recorder so its play count and smart playlists move.
- Original bytes are served. No cloud, no external service, bind private
  interfaces only.
- Library authority stays on the host; phone and desktop playback queues are independent. Phone downloads are
  copies, not a second library. The embedded host serves a snapshot of the open
  library; revoking a device changes only the pairing record, never audio.
- The desktop library bar's right-hand **Connect** control shows whether the
  embedded server is running. Its panel starts or stops the host, shows the LAN
  address and pairing code, lists paired devices and can revoke one. Only files
  still present on disk are served; a library with no playable files reports
  that instead of advertising an empty catalog. A desktop delete of an
  already-missing file removes the stale library record rather than refusing
  because there is no file left to recycle.

### Playback and library presentation (current)

- A `MediaSessionService` owns one ExoPlayer. Its audio attributes request
  exclusive media focus, so another player pauses; the session supplies
  lock-screen, quick-settings, notification and headset controls and keeps
  playing when the UI is backgrounded. Swiping the task away keeps playing;
  the notification's Stop ends it.
- The full player is Compose, not a video surface: centred square artwork, an
  artwork-derived vibrant/muted background, title and artist, elapsed/remaining
  seek, shuffle/previous/play/next/repeat, a queue sheet, a compact in-app
  volume row, a technical quality chip and a menu for queue, quality, track
  info and share. The header keeps source/status on one compact line. Track
  titles use one line when they fit and two only when needed; the metadata block
  keeps a fixed two-line budget so artwork and controls stay pinned, with short
  metadata centred as a group. Playback notices
  float over the player instead of changing its geometry. Player artwork lookup includes the host, token and
  track in its key, falls back to another track on the same album when the
  current file has no picture, and does not cache transient network/auth
  failures as a missing cover.
- Songs are grouped into script-aware sections with Latin, Greek, Cyrillic,
  kana, Han, Hangul and `#` labels derived from the visible library. A right-edge
  wave index fades in while the list scrolls, magnifies letters near the finger
  without moving their hit targets, and jumps instantly to the section. The rail
  hides for small filtered results, while reading a context menu, and fades out
  after scrolling stops. TV and desktop use different navigation controls and
  are not part of this phone-only interaction.
- The Lyrics tab opens in a fully expanded sheet and gives the timed-lyrics
  list the available height instead of a fixed content box. The list keeps the
  live line inside a lower reading band and scrolls smoothly before it reaches
  the bottom, so the page follows the song instead of waiting for the line to
  leave the viewport. A user drag pauses following without being mistaken for a
  programmatic scroll; a `Follow` action resumes it. Tapping a timed line or word
  is also a seek target. The screen stays awake while the Lyrics tab is open and
  returns to the normal system timeout when it closes or another tab is selected.
  Word-synced lyrics files are preserved through the host as line and word
  timings. Swiping left or right across the Info/Lyrics/Credits sheet moves to
  the adjacent tab; the tab chips remain available for direct selection. Swiping
  down anywhere on the panel header, or down over scrollable content once it is
  at the top, closes the panel.
- `Original` is the default stream. `?quality=mobile` selects a cached AAC 256
  kbps conversion on the host; the app reloads at the same position when the
  profile changes. Downloads will use the same profile when they land.

### Wear remote

The watch remains a remote for the phone's media session. Swipe up or tap
**Library** on the playback screen to open Artists, Albums and Playlists.
Tap a group to open its list, then tap a track to play it in that section's
queue; **Play all** starts the section. Artist pages list releases rather than
every track, and an album page opens the track list. The phone bridge reads its
cached catalogue, downsamples cover thumbnails to small JPEGs, and sends
sanitized browse pages; the watch never receives host credentials or artwork
URLs. The player transport includes shuffle and repeat toggles; repeat cycles
off, all, and one, with the active state reflected back from the phone session.
- Metadata normalization happens at the host boundary: missing tags fall back
  to folder-derived artist/album, filename disc/track prefixes become
  `disc_number`/`track_number` but are removed from `title`, and FLAC
  STREAMINFO supplies bit depth, sample rate and channels. Songs are
  title-sorted; album pages order by disc/track and separate discs with a gap
  and a `Disc N` label.
- Home is a real library front page: counts, album and artist carousels.
  Play all and Shuffle all are icon-only controls in the compact library-count
  row so they need no visible translation and leave more vertical room for
  library sections. Releases and concerts are an explicit external-provider
  placeholder, not fabricated data. Tapping an artist opens an artist page with
  all owned albums and songs; album rows drill into the track list. An
  external-provider "Not in your library" block is kept explicit rather than
  inventing releases.
- On-device music is imported into app-owned storage as original-byte copies;
  source files are never edited or deleted. The offline index is atomic and the
  cached remote catalog is host-scoped, strips local paths, and keeps browsing
  available through an outage. Local files play without the desktop and are
  marked "On device"; remote rows are marked when the desktop is offline.
- The display name saves as you type (debounced) and is stored on the phone; Settings groups Profile, Appearance, Library, Desktop and Update. Connection state is a small top-bar dot with Checking/Offline detail and a tap-to-open status dialog, not a persistent banner.\n- The connected header reads **Library**, and the full player says
  "Playing from Library"; the host's internal library name is not surfaced as a
  product label.
- A saved session restores to a friendly welcome-back screen and enters Home on
  success; it never returns to the pairing form. An unreachable desktop keeps
  the token, shows a red status dot and retries automatically. Pairing is a
  deliberate first-run or re-pair flow built around discovery and one six-digit
  code; the manual address is secondary.

### Planned source and library work

- Local phone files will be a separate source, not a second library authority;
  a "send to desktop" action (wording to settle) will hand a file to the host,
  which validates, tags, organises and either imports it or reports why not.
- The host will watch the real desktop library and publish revisions/events so
  the phone updates without a restart or a copied fixture library.
- A missing file detected during playback needs a relink/remove flow. That is a
  host-side library mutation, so it is not implemented while the sync host is
  read-only; the UI must not pretend the action succeeded.
- External scrobbling and artist/release/event enrichment use a configured
  provider adapter. Eternal's listen events stay canonical; scrobbles are an
  outbox with retry and dedup. Concerts need location, permission and ticket-link
  handling.
- The host-side timed-lyrics fallback uses a provider adapter with source
  attribution and caching. Local sidecar/embedded lyrics always win. Non-timed
  lyric sources are not part of the playback lyrics path. Public lyric-text
  export remains a separate licensing decision.

### Client: Android

- Kotlin + Jetpack Compose + Media3/ExoPlayer + Room + WorkManager + DataStore.
  This is the stable path for background playback, MediaSession, notifications,
  range seeking, resumable downloads and Android storage.
- `compileSdk`/`targetSdk` 36 (the current test device is Android 16/API 36); `minSdk` 26.
- Rust/Slint on Android remains possible later; it is not the fastest route to a
  stable media app, and the Rust authority stays on the host.

### Identity and formats

- Cross-device key: the library's `PersistentId` plus the library persistent ID.
  Runtime `TrackId` and file paths are not identities across devices.
- Downloads carry that ID, metadata, artwork and a content SHA-256; the phone
  verifies the digest before exposing an offline track.
- Original FLAC/MP3/AAC/M4A play on Android. ALAC/AIFF need an explicit
  compatibility policy (a cached transcode or a clear unsupported message), never
  silent degradation.
- Listen events follow the existing immutable-event direction; play-count totals
  are not synchronised by addition.

### Security

The preview is validated on the LAN with a per-device pairing token over pinned
HTTPS. The first remote milestone is a private VPN, not public exposure of the
sync service. Host identity verification and stronger enrollment protection are
still required before a public-hosting design. See the internal remote-access
and download design notes.

## v1 scope and stability gates

In scope: pairing/revocation; browse songs/albums/artists/playlists/search with
artwork; stream with seek; queue; background playback and MediaSession; download
track/album/playlist with resume, checksum and quota; offline playback; storage
management; explicit host-offline, token-revoked, storage-full and
unsupported-codec states; process-death and rotation recovery.

### Downloads and storage

Implemented for Original: a track's context menu (long-press or overflow)
offers **Download**. A download is an explicit copy in app-owned storage,
verified against the host's SHA-256, with a transient progress/error notice.
The library marks downloaded tracks and can play them with the host unavailable.
Optimal/Advanced choices, a per-job progress/removal sheet, batch downloads and
storage management remain planned. TV has no download surface.

Storage is a first-class screen, not an afterthought: total library/download
size, free space, per-track/album sizes, and delete-one/delete-all. The download
action shows the file size before committing, because a 24-bit/96 kHz FLAC can be
tens of megabytes per track and a large album can exhaust a phone quickly. The
app never silently evicts a download; if space is short it refuses and says what
is needed. Wi-Fi-only downloading is the default setting.

### Delivery quality and device profiles

The host serves a **delivery profile** per device, not only the library master:

- Original (byte-for-byte source-file delivery; device output fidelity is separate),
- Mobile FLAC (reduced-resolution PCM encoded losslessly; not identical to a higher-resolution master),
- AAC or Opus for constrained storage or bandwidth.

The phone shows the source and delivered format/size before downloading, and the
choice is explicit. The host transcodes on demand and caches the rendition; the
library master is never rewritten. A storage cap can steer the choice (for
example, keep a 20 GB download budget by preferring Mobile FLAC), but it must
offer the lower-quality copy or a deletion, never silently degrade or evict.

The same delivery pipeline is the basis for **wired device sync**. A portable
player that cannot play FLAC needs a sync profile that converts the host master
to a device-appropriate format (ALAC/AAC/MP3 as the model allows), constrains
sample rate and bit depth,
writes tags and artwork, and keeps the stable track identity. Device capability
profiles need per-model verification; the host library remains authoritative and
unchanged. Do not duplicate encoders: reuse the existing decode/encode layer and
its tests.

Out of scope for v1: remote-controlling the desktop player, library editing,
listen-event sync and iOS.

Gates: JVM and instrumented tests, Compose UI tests, playback/download fault
tests, process-death tests, StrictMode/LeakCanary, release build with R8, and
measured cold start, stream start, seek and download throughput. A physical
Android 16 device is the first test target; iOS is later.

## Environment validated 2026-10-25

- Device: Android 16, API 36, arm64-v8a physical test device. USB debugging
  authorized.
- JDK 21 installed in the local development environment.
- Android SDK installed at the local development location, with command-line
  tools, platform-tools, platform 36 and build-tools 36.0.0.
- Gradle 9.1.0 via the project wrapper; the local Gradle home is configured
  outside the repository.
- A throwaway Compose project generated from the official `empty-activity`
  template (AGP 9.0.1, Kotlin 2.3.20, Compose BOM 2026.03.01, Java 17 target)
  built, installed and launched on the phone. It lives outside the repository;
  the real project is `android/` here.
- User environment changes are recorded in an ignored local backup.
- No Android Studio and no emulator image; the CLI plus Gradle is sufficient for
  builds, and a physical Android 16 device is the test target.

### Emulator: not pursued

The project decided on 2026-10-25 not to change firmware settings for an
emulator. Hardware virtualization remains disabled; no firmware change, Windows
hypervisor feature or emulator image is set up. A physical Android 16 device is
the test target for the first app. An emulator can be revisited later if the
decision changes; it is not a prerequisite for the current work.

## Visual direction

The Android theme catalogue now offers all 65 shared appearances from
Settings > Appearance, with **Eternal Light** and **Eternal Dark** as the
concrete core themes and the imported palettes switchable alongside them. An
absent preference keeps the established dark appearance, and the choice is
stored on the phone and restored at launch. Every resolved palette runs through
`AccessibleTheme`: palette surfaces keep their identity while ink, accent,
status, caution, selection, tooltip and LCD wordmark roles are fitted to WCAG
AA on their paired surfaces. The handcrafted Material schemes (Eternal Light/Dark and the
named core schemes) go through the same `ColorScheme` contrast pass; Android TV
shares the corrected palette. The complete Material surface-container set is
part of each palette so dialogs and chips do not fall back to the baseline
lavender family, and the system bar icon style follows the chosen lightness.
Cross-device appearance sync is not implemented; the shared stable identifiers
are ready for it. Cover-derived full-player backgrounds and active controls
remain separate from the selected appearance but use the same contrast rules.

The full-player and mini-player backgrounds evaluate the same eight artwork
centres and wide independent drift paths as the TV field. The mobile renderer
builds a higher-resolution normalized Gaussian mesh each frame and filters it
up, so it remains a normal Compose layer rather than a separate GL surface and
still moves and clips with the draggable player. Both player surfaces now use a
dark artwork-derived surface as the lava base. The renderer and scrim solver
share `phoneLavaField`, so the scrim is solved with `phoneLavaScrimAlpha` from
the exact filtered field the TV shader renders, then applies the smallest
surface overlay that keeps every field tone at >= 4.5:1 against the player ink. The same contrast family guards `playerInk` (7:1),
`playerSecondaryInk` (4.5:1), `readableAccent` and `controlInk` (4.5:1) in
`PlayerContrastTest`. Phone players, context sheets and primary controls use
48 dp targets and let text-bearing search/button surfaces grow with the system
font scale instead of pinning legacy 40 dp heights.

New installs and absent saved choices default to **Instrument Sans** on desktop
and Android; Roboto and the other embedded families remain selectable. Download
progress and status messages use one floating, rounded card over the content
instead of stacked full-width strips, and per-track completion notices are
suppressed while a batch progress card is active.

Alternate track titles are manual translations, romanizations or alternate-script
aliases stored on the track without changing its canonical title. Phone and TV
default to **Off**; Settings > Appearance > Alternate titles can show them in
detail/player surfaces only or as the primary title. Dense rows stay fixed-height
and single-line with ellipsis. Search matches every alias and uses Unicode NFKC,
full-width folding, Arabic diacritic/tatweel removal and alef/yeh/ta-marbuta
variants; display text is never rewritten.

Artist relation links resolve the provider spelling `Buszquez` to the local
`Buzsquez` profile, so DLB membership opens the populated artist page. Artist
About pages no longer show MusicBrainz or VK profile links. Player credits use
local performer names immediately while the host checks its cache; only a missing
album entry asks MusicBrainz, and mobile retries briefly without an endless
spinner or final error. LRCLIB matching accepts small duration drift (up to six
seconds) while still requiring matching title, artist and album.

Comma-separated main credits split into separate collaborator identities only
when a single album artist or a title credit such as `(with ...)` / `(Prod. ...)`
provides evidence; names such as Earth, Wind & Fire stay intact. MusicBrainz
credits whose primary name is non-Latin use their Latin printed credit for the
artist card, sorting and search while the native name remains searchable, and
ITZY is included in the curated member relations. Chosen mobile artist portraits
are normalized to a host-supported JPEG/PNG before storage and upload, and a
failed upload stays pending and retries while the artist page or connection is
active.

Settings > Library > Album titles controls whether the full player appends the
release year to the album name. The default is on, matching the existing
labels; the underlying year metadata is unchanged.

Host portrait resolution is provider-neutral and cached on the desktop. The
priority is: explicit local override -> TheAudioDB -> Wikipedia/Wikimedia page
image -> optional Fanart.tv -> Last.fm. Wikipedia needs no key and accepts only
an exact page title (after redirects) so unrelated pages cannot supply a
portrait. Fanart.tv is disabled unless `ETERNAL_FANART_API_KEY` is configured
in the host environment; it resolves the artist by exact MusicBrainz name and
uses the most-liked `artistthumb`. The public TheAudioDB key remains supported
for light use with the existing positive/negative cache; personal keys are
optional.

The earlier visual review remains the internal composition reference.

Keep Eternal's identity and custom icon direction. References inform hierarchy,
spacing, artwork scale and navigation; do not copy commercial assets or treat
another product's video-led layout as the required default audio player.

## Network transport and version alignment

Android Auto uses the same playback service through a Media3 library session;
the implemented browse surface and its remaining head-unit acceptance are in
[android-auto.md](android-auto.md).

The current slice uses HTTPS with a pinned host certificate; loopback HTTP is
retained only for `adb reverse`. The per-platform version/feature ledger and the
signed remote-update design are in [platform versions](platform-versions.md).

## Home and navigation (implemented foundation; expansion remains)

Home now has album/artist carousels and drill-down, plus a host-scoped recently
played section. The wider design still includes planned sections:

- Bottom navigation: **Home, Library, Downloads, Search/Settings**.
- Home: connection/library header; Continue listening and Recently Played
  (implemented in 0.1.28); Recently Added, playlists and a Downloaded / offline
  section with storage use remain planned; an album carousel/grid.
- Library: Songs/Albums/Artists/Playlists, using the same album identity as the
  desktop. Album grids replace text-only rows wherever artwork exists.
- Downloads: explicit local copies, sizes, delete/keep and quality profile.

This depends on the album/grouped identity work (already the near-future
priority) and catalog fields for date added/play counts. The checked-in host serves authenticated artwork; song rows, album surfaces and
the full player use it. Album identity remains provisional and needs stable
cross-platform acceptance. Until those land,
a small placeholder home is acceptable; shipping only the list is not.

### Recently played and Continue listening (0.1.28)

A track enters the recent list after five seconds of actual playback, not on
the first tap. The latest track gets a **Continue listening** card; earlier
tracks appear in a **Recently played** row. Tapping either starts the current
recent list at that track. This is a queue shortcut, not a claim that the exact
listen position was resumed.

History is stored privately on the phone. Local imports use a host-independent
slot; remote plays are keyed by the paired desktop address, so two libraries do
not mix. Up to twelve available tracks are shown; entries whose catalog identity
has disappeared are hidden rather than rendered as unplayable rows. Nothing is
sent to the desktop or any listening-history service, and clearing or forgetting
a desktop does not rewrite the music library. The Releases & concerts panel
remains an explicit unavailable-service placeholder.

Physical check: Android 0.1.28 (29) was installed in place over 0.1.27 on a
physical test device without clearing data. After a streamed track played for
more than five seconds, Home showed Continue listening with that track; a cold
restart restored the card along with the paired 97-song catalog. The
earlier-track row and its queue starting point are present but were not
exercised physically; the instrumented suite was not run on a personal phone.


## Test media and device transfer

`android/test-library/` holds local-only media; its nested `.gitignore` excludes
everything except its README. A local test track is staged there for playback testing and is not part of the
repository or the release.

Test audio can be copied to
`/sdcard/Android/data/com.leaktechnologies.eternal/files/Music/`, which adb can
write without a storage permission and the app owns. Use `adb -s <serial> push`
for an attached test device and `adb install -r` for the current debug APK.

For a device without a cable: enable Developer options -> Wireless debugging,
pair with `adb pair <ip>:<port>`, then push/install over Wi-Fi.
Do not expect the wireless-debugging IP to remain reachable while Tailscale
is active: the debugging endpoint is a Wi-Fi/LAN service, not a Tailscale
service. Use USB for installs/logs, or disable Tailscale briefly while
pairing. An unavailable IP/port is not evidence that the pairing was
revoked; only `unauthorized` requires a new pairing code. For testing away
from the PC, the product path is the in-app download from the desktop
service. Until that exists, pre-push the media; a remote/Tailscale ADB path
is an explicit later decision, not part of the local-only default.

## Next slice

1. The first full-player refinement pass and physical-device comparison are
   complete in Android 0.1.17. Continue palette, non-square artwork and
   lyric-source work from the internal visual review notes.
2. Expand player/layout and playback lifecycle acceptance before more screens.
3. Add verified offline downloads and storage controls. Keep source and delivered
   audio quality distinct, with no implied bit-perfect output claim.

The host, branding, pairing and foreground/background playback are already
implemented; the older scaffold-only next-step list is retired.

## Open observations

- The disc metadata lookup can return `503 busy`; the current retry gives up
  and the sidebar keeps `Audio CD (X:)` for the session even after the service
  recovers. This is separate from the mobile work but was observed during the
  sidebar-title live check.



