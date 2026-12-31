# Owner decisions

These decisions are binding. They record explicit product and visual choices made
by the owner. A critique from ChatGPT, another model, a contributor or an agent is
not permission to change them.

## OD-001 - TV and phone album detail metadata

The album detail header shows the song count, the total duration when every
track has a known duration, and the release year. It does not repeat the
one-album count. Multi-disc releases keep the disc count after the song count.
The year is not appended to the album title; it belongs in the metadata line.

Example: `1 song · 2:18 · 2026`

This supersedes the earlier requirement to show `10 songs · 1 album`;
the owner removed that duplication on 2026-11-15.

Regression guard: `AlbumMetadataTest.albumMetadataUsesCountDurationAndYear`.

## OD-002 - Mini-player layout

The mobile mini-player layout is approved and stays as designed: artwork,
three-line metadata, transport controls and progress bar. Background rendering
work may change only the artwork-derived lava field, not the layout or controls.

## OD-003 - TV album artist header

The album header names the release album artist. Featured performers remain on
their own track rows and do not become album-level artists.

## OD-004 - Product scope

Eternal remains a music player with video playback. Photos are a later,
non-priority compatibility surface for portable-device workflows; they are not
part of the music-player release gate.

## OD-005 - TV as visual reference

TV is the reference for external design language where it is stronger: colour
logic, artwork-driven backgrounds, pill controls and typography hierarchy. It is
not a template for desktop information density. Desktop keeps its denser,
table-first library layout.

## OD-006 - TV Home connection status

The Home header has one connection dot, beside the library name on the right.
Do not repeat it beside "Your Library".

## OD-007 - Artist-page album credits

On an artist's own page, do not repeat that artist's name beneath every album.
Show the album artist only when it differs from the artist whose page is open, so
collaborations and compilations remain identified.

## OD-008 - Artist-page album titles

Album titles may use up to two lines at the current card width. The current 14sp
treatment is approved for that layout; revisit only if legibility or word breaking
requires a measured title treatment.

## OD-009 - EternalDB knowledge and listening stores

EternalDB local knowledge and private listening are separate stores with separate
backups, retention and access rules. They are joined through stable Eternal
recording UUIDs and a local query/read-model service, not merged into one
database. Public EternalDB export comes from the knowledge store only.

Regression guard: storage-contract tests must prove a knowledge-only export
contains no listening events and that deleting listening history leaves knowledge
and the XML library untouched.

## OD-010 - Eternal Scrobbling and Eternal Rewind

Local listening capture is Eternal Scrobbling: private, silent by default, with
no per-play announcement and no network requirement. External scrobbling
delivery is a separate explicit outbox. Eternal Rewind is generated
from local events with an explicit coverage period and data cutoff; sharing is a
user-initiated artifact, never an automatic public post.

Regression guard: no UI may announce an individual scrobble, and a share action
must not publish raw listening history.

## OD-011 - Florian's local butler role

Florian reads structured local listening summaries and selected evidence. It may
explain patterns, ask clarifying questions and propose playlist definitions. It
must not mutate listening history, canonical metadata, identities or publication
state. A playlist proposal is previewed before it is saved.

Regression guard: Florian-facing query tests must be read-only and must preserve
the stored event/snapshot after a query or playlist proposal.

## OD-012 - Phone and TV presentation parity

Phone and TV present the same product features with the same information order
and wording. A positive presentation change on one surface must be applied to
the other in the same change, unless a physical constraint such as screen size
requires a documented adaptation. Prefer one shared formatter or component over
copied implementations, and cover shared output with a regression test.

## OD-013 - Ratings are host-authoritative

Ratings are centralized in the desktop host library, not synchronized directly
between phones. A paired client writes a rating to the host; the host applies
it, saves the library and publishes a new catalog revision; every other client
refreshes from that authority. Desktop-originated ratings use the same publish
path. A local-only recording must be matched to a host recording before its
rating can be described as synced; never present an unshared local rating as a
cross-device rating.

## OD-014 - Release ownership and milestone policy

The agent owns the complete release-version plan for the whole project. This
includes patch, minor and major decisions, and the timing of every future
milestone such as `0.2.0`, `0.3.0`, `1.0.0`, `2.0.0` and later.

Every major and minor version is gated by a recorded, feature-based acceptance
checklist. A high patch count, elapsed time or a single completed feature does
not trigger a minor or major bump. A major version additionally marks a
documented compatibility, data-format or product-generation boundary and must
carry the migration and support notes for that boundary.

Frequent feature and major-bugfix pushes continue on the current line. A
pre-release tag may be prepared when the scoped work is code-complete, but a
stable major or minor is claimed only after its gate evidence is accepted. Keep
each milestone gate issue and the version ledger current.

## OD-015 - Leading articles in artist sorting

Artist display names stay exactly as tagged: `The Supremes` is not rewritten to
`Supremes, The`. The artist index and artist-driven album ordering may ignore a
leading English article (`The`, `A`, `An`) when it is followed by a letter, so
`The Supremes` indexes under S. A lone article, or an article followed by a
number or symbol, stays in place; `The 1975` remains under T.

The setting defaults to enabled and can be disabled on phone and TV. Search
matches the displayed name and is not article-stripped. Song and album titles
are unchanged. Explicit sort metadata, when exposed to mobile clients, overrides
the heuristic.

Regression guard: `CatalogGroupsTest.leadingArticlesChangeArtistOrderingButNotDisplayedNames`.

## OD-016 - TV artist-page albums and section labels

On the TV artist page, `Albums` and `Songs` are small plain labels at the top of
their sections. They are not sticky bars and do not take a full-width dark
background. Album cards fill the available row width; do not leave narrow fixed
cards surrounded by large distributed gaps. Artwork grows with the card so the
title has useful space.

Album titles stay on one line. When a focused title does not fit, it scrolls;
it must not split inside a word or wrap into two short fragments. Non-focused
titles use ellipsis.

## OD-017 - TV context menus are action lists

TV context menus are right-side action lists, not stacks of buttons. The panel
has a title/subtitle header with a close control, then full-width rows with a
leading icon and label. Focus is shown by a row highlight; the rows do not use
pill or filled-button containers. Pills remain for primary actions, transport
controls and compact chips, not for every context action.

## OD-018 - TV headers stay subordinate to content

TV section titles, collection titles, rail labels and settings headers describe
the current surface; they do not dominate it. Keep their type and vertical
padding compact so the first usable content row, and the metadata on the second
grid row, fit without scrolling. Rail rows use short vertical padding and do not
consume the screen with oversized labels. Do not enlarge a header to create
visual hierarchy when the same hierarchy can be expressed by position, weight
or colour.

## OD-019 - Artist backdrop is artwork-derived lava

The TV artist page uses the artist portrait/backdrop as the source for a subdued
artwork-derived lava field behind the content. It is not a flat palette wash.
The contrast scrim remains above it so text stays readable; the effect must stay
quiet rather than becoming a second focal point.

## OD-020 - Library browsing lava is theme-derived and dark

TV library list and grid surfaces, Home, pairing, connecting, offline and status
surfaces use a subdued theme-derived lava field, not a flat background. Settings
is the deliberate flat exception. The field must stay darker and quieter than
the artwork-backed player and artist-page fields so album and artist cards remain
the focal point. Do not apply this treatment to the full player or the player
bar; those keep their existing behaviour.

## OD-021 - Mobile bottom navigation

The phone bottom bar exposes three modes: Home, Search and Library. It is a
compact solid dock with persistent labels, full-width touch targets and a quiet
accent indicator above the selected item, not a stock Material pill. Do not add
a fourth destination merely for symmetry. Search keeps tap-to-search; a future
Florian hold-to-talk gesture belongs to that same Search control.

## OD-022 - Release labels follow the release, not the artist

Release kind is canonical and universal; the displayed term is locale-specific.
The release's market/label locale chooses the script and regional term, never
the artist's nationality or usual scene. aespa remains a K-pop artist, but the
Japanese release `KISS N TELL` displays `Mini-album (ミニアルバム)`, not a Korean
label.

The default display leads with the English/canonical term and puts an optional
verified native term in brackets. A preference may hide, reverse or change the
script. A known lyrics language that does not match the release locale suppresses
the native term by default. Unknown or mixed markets show the English term only.

Filters keep artist scene separate from release market: `K-pop artists` is not
`Korean releases`, and `Japanese releases` includes Japanese releases by Korean
artists. The normal library view shows one label per release; the full locale and
term set belongs in the metadata panel.

Enrichment and label resolution never rewrite `RELEASETYPE`, `MEDIA`, `GENRE` or
other file tags automatically. Local curation wins over provider claims, and a
user can lock the release label against later enrichment.

## Changing a decision

An owner decision changes only with an explicit new owner instruction. When that
happens:

1. Update this register, naming the superseded decision.
2. Update or add the regression test.
3. Commit the decision change with the implementation.

## OD-013 - Context menu icon colour

Context menu glyphs are not monochrome. Playback and other primary actions use
the active theme accent, rating stars use a warm rating gold, delete uses the
theme danger colour, download and completion glyphs use the success colour, and
neutral utility glyphs use secondary ink. A disabled row keeps disabled ink for
both its glyph and label. The colour is semantic, not decorative: do not assign
arbitrary per-icon hues.
## OD-014 - Metadata form keyboard order

Get Info and Album Info are forms, and Tab must move through their editable
fields in visual reading order. On the song Info tab the order is Name, Artist,
Year, Album Artist, Track Number, Album, Disc Number, Grouping, Composer,
Comments, Genre, Part of a compilation, then OK. Shift+Tab reverses it; the first
field returns to the Info tab. Album Info follows Album, Album Artist, Year,
Genre, Part of a compilation, then OK. The focused field uses the theme accent
for its border so keyboard position is visible.

Regression guard: the Get Info Info tab and Album Info field order must remain
usable without a pointer.
## OD-023 - Phone artist profile density

The phone artist profile keeps the portrait-led identity but uses a compact
identity row: a 112 dp circular portrait beside the artist name and the
album/song counts, followed by a compact 40 dp Play/Shuffle pair. The header
scrolls with the Albums/Songs/About tabs and the content, so album rows are
visible immediately. Do not return to a full-width centred masthead that pushes
the collection below the first viewport.
## OD-024 - Phone playlist profile density and download all

The phone playlist profile uses a compact 112 dp cover beside the playlist name
and count, compact Play/Shuffle controls, and a secondary row with Add songs and
Download all. Download all queues only tracks that are not already local and is
hidden when the host is offline or the collection is complete. Do not return to
a full-width centred cover that pushes the first songs below the viewport.
## OD-025 - Playlist duplicate feedback

When a playlist add includes tracks already in the playlist, the confirmation
must say so. A single duplicate reports that it was skipped, an all-duplicate
batch reports that every requested song is already present, and a mixed batch
reports both the added and skipped counts. Do not show the normal "Added" message
when nothing was added.
## OD-026 - Serial download status

Individual track downloads are serial. Only one transfer may own the transient
download status at a time; multiple quick requests are queued in request order.
A request made while a collection batch is active waits behind that batch. Do not
run two transfer callbacks that overwrite the same status strip.
## OD-027 - External artist profiles are hidden until configured

External artist-profile and management surfaces are hidden while Eternal has no
owner-supplied application key. The phone artist About tab uses local library
statistics instead of external biography, tags, similar artists or events. The
TV artist profile fetch is also disabled. Local listening remains authoritative;
external delivery is a separate configured path. Do not expose a user-facing API
key setup flow or scrape external providers.
## OD-028 - Network scrobbling section

Scrobbling lives in the Connect panel as its own section, not in a provider
setup area. The section reports local private history as on, external delivery
as not connected, and opens a basic Scrobbling panel. The panel must keep the
local/external distinction explicit. External provider management stays hidden
until configured; its final location may move later, but it must not introduce a
user-facing provider setup flow.
## OD-029 - Winter Frost player surfaces

Winter Frost is a full replacement for lava on the player surfaces, not a
decorative overlay. On phone and TV it applies to the mini-player and full
player at minimum through a saved display toggle; the desktop keeps its existing
Off/Christmas/December/Always modes. The frost is generated from the artwork
palette and a deterministic track seed, cached once per track/palette, and uses
no image texture. Whether to extend it to every screen remains a later visual
decision.
## OD-030 - TV album detail sizing and scrim

The TV album page is a working track list, not a full-bleed hero. The sleeve is
160 dp, not 238 dp, and the artwork scrim is lighter so pale covers do not read as
a black background. Keep the track rows and Play/Shuffle controls above the fold
on the reference TV.
## OD-031 - Frost is a pass over lava, not a second renderer

Winter Frost reuses the lava mesh, centres, palette blend and animation clock, then
adds an ice pass at the joins between palette centres. It must stay dynamic and
must not be a baked full-resolution bitmap: the bitmap version banded the palette
and was static. Phone evaluates a 96-cell CPU mesh; TV evaluates the same pass in
the existing 540p GL shader. Artwork requests scale with the tile size and are
capped, so a frost toggle cannot make cold start or screen changes slower.
## OD-032 - Backdrops never wait empty for artwork

A player or detail backdrop must render on the first frame. It starts from the
best decoded cover for the track at any size, and if no cover is cached it uses
a theme-derived field, then blends to the artwork palette when the sharper size
arrives. An empty or black field while a cover downloads is a defect, not an
acceptable loading state.

## OD-033 - No persistent explanatory copy

Do not put always-on helper sentences under controls, in an empty mini-player
slot, or in a status strip. The phone Library with nothing playing stays empty
at the bottom. Explanatory copy appears only when it is needed: a failed action,
an offline/blocking state, a first-run pairing instruction, or an empty state
the operator deliberately opened. A sentence that repeats what the controls
already imply is clutter; remove it rather than restyling it.

This supersedes any earlier screen-level hint that was always visible.

## OD-034 - Winter Frost parked and removed as an option

Winter Frost is removed from Settings on phone and TV and from the View menu on
desktop until it is rebuilt on the new GPU lava shaders. Saved on/off state is
ignored; the existing frost code stays parked in the tree but is not offered or
applied. Lava is the only player/background material.

## OD-035 - TV updates require explicit approval

No TV build, install, launch or playback after the 2026-12-14 update without
the owner's explicit approval for that update. Other platforms do not inherit
TV approval.

## OD-036 - Keep production TV lava at 30 fps while optimizing

Production TV surfaces stay at a 30 fps lava target until further notice.
Optimization work continues to pursue lower full-player and lava cost, and any
future return to 60 fps requires clean steady-state lab evidence in the real
full player plus real-device validation. The lab keeps testing 30, 60 and
unlimited side by side so the comparison remains measurable.

## OD-037 - Keep the 60 fps goal and debug lab path alive

60 fps remains an active optimization target and a candidate for a higher-end
TV tier. Debug builds must keep the 60 fps code path and continue exercising
30, 60 and unlimited passes in the real full-player lab. Outside the lab,
normal TV app surfaces remain at the 30 fps production target for now,
including debug builds, so real-screen behaviour matches production while the
60 fps work is developed.


## OD-038 - Linux/Fedora baseline and older hardware

The Fedora/GNOME desktop is developed and accepted first on the owner's budget
laptop (dual-core AMD A9-9420, 7.2 GiB RAM, rotational HDD,
Fedora 44 GNOME Wayland). Supporting hardware older than 2018 remains a goal
where practical. Builds stay on the generic x86_64 target, avoid requiring
native CPU features, and provide a reliable software-renderer fallback. The
laptop is the primary development and acceptance baseline, not a claim that
older systems are certified.

Acceptance guard: record the baseline hardware/session profile, performance
measurements and Fedora/GNOME acceptance checks in the Linux docs and tracker;
use restricted CPU/memory proxies only as proxies, never as hardware
certification.

## OD-039 - One authoritative family library and desktop client role

There is one authoritative family library owned by the Windows desktop host
until the planned headless server takes over. The Linux/Fedora desktop is
primarily a connected client with offline copies, not a second independent
library authority while connected. Downloads on the laptop are copies linked
to host recordings, not duplicate library entries.

Regression guard: connected-client tests must keep local copies, pending
additions and cached catalog distinct from authoritative library records and
must not create a second library writer while connected.

## OD-040 - Laptop additions and duplicate tracking

Music added on the laptop is contributed to the family library and accounted
for. Exact content duplicates are linked rather than uploaded twice; same
recording with different encoding is retained as an alternate rendition without
silently overwriting the master; ambiguous metadata-only matches are flagged
for review and never auto-merged or deleted.

Regression guard: upload/dedupe tests must cover exact-hash duplicate,
alternate-rendition and possible-duplicate outcomes and prove no silent merge
or master overwrite.

## OD-041 - Planned headless server and host migration

A Raspberry Pi or Orange Pi headless Eternal server is planned to replace the
Windows desktop as family-library host. A planned migration tool must preserve
library/recording identity, offline client copies, playlists, ratings, play
counts, separate EternalDB knowledge and listening stores (OD-009), and provide
verified cutover and rollback. The Windows host and future server share one
GUI-independent host contract.

Acceptance guard: migration tests must prove count/hash parity, separate store
preservation, idempotent repeat import and rollback; hardware validation waits
for the server device.

## OD-042 - File size shown in MB, not raw bytes

The Get Info panel displays file size in human-readable units (MB for
music-file sizes, with KB/B fallbacks for small values), matching the library
table. Do not display a raw byte count in Get Info.

Regression guard: `get_info::tests::file_size_displays_in_megabytes_in_get_info`.

## OD-043 - Left sidebar Playlists disclosure and accessible rows

The left sidebar uses a proper chevron disclosure control for unpinned
playlists, not a caption with `+`/`-` text. Pinned playlists and the currently
open playlist stay visible when the section is collapsed; opening an unpinned
playlist reveals the section, and its expanded state persists. The PLAYLISTS
section is omitted when no user playlists exist and is a plain caption when only
pinned playlists exist. Source rows and sidebar shortcuts expose accessible
button roles, labels and default actions, with hover feedback.

Regression guard: `view::tests::sidebar_playlists_keep_pinned_and_active_rows_visible`
and the state round-trip/default tests for `Playlists Expanded`.

## OD-044 - Player-bar lava always follows the playing artwork

The desktop player-bar LCD lava and its scrim follow the playing track's
artwork palette, independent of the active library view. Album, artist and
playlist backgrounds keep their own view-specific lava fields; theme-derived
library lava must not override the player bar. A track change keeps the
previous resolved palette until the new palette resolves, rather than flashing
a neutral fallback, and only a track without artwork falls back to neutral.

Regression guard: `tests::player_bar_lava_follows_playing_track_not_view_palette`.

## OD-045 - Editable Get Info Artist token editor

Get Info presents Artist and Album Artist with the same reusable single-line
token editor: the field label sits above wrapping chips, and an inline text
input with a plus button shares that token row. Typing one or more names
(`Dua Lipa; Angèle`) turns each semicolon-separated name into an individual
chip; a leading `feat.`/`ft.`/`featuring` marker creates a featured guest chip.
Each chip has a remove control and a small role control that toggles featured
guest status without changing the underlying artist identity. There is no
permanent full-width add field, separate Featured guest row or disabled Add
button. Raw Artist and Album Artist values remain editable under Edit raw tags,
and the panel displays the credit's display text, never a raw semicolon.
Duplicate names are skipped, errors are shown in the draft status, and changes
save with OK through the normal library metadata edit path without changing
raw tag persistence or migration behaviour.

Regression guard: `get_info::tests::artists_text_splits_into_chips_and_featured_guests`
and `get_info::tests::artist_and_album_artist_share_the_inline_token_editor_contract`.
## OD-046 - Separate platform version tracks and build codes

Android phone and Android TV share the single APK version track (current
`0.1.300`, versionCode `301`). Desktop platforms are counted separately:
Windows, Linux/RPM and macOS each have their own SemVer `versionName` and
monotonic build code. Keep the Windows `0.1.96` baseline and the already-built
Linux RPM package's Version/Release as recorded baselines; do not reset or
renumber the Linux package to fit another platform. For RPM, `Version` maps to
the platform `versionName` and `Release` includes the platform build code so
RPM ordering stays monotonic.

Every shipped change or fix increments every affected platform track in the
same commit: a cross-platform desktop fix bumps Windows, Linux and macOS;
platform-specific work bumps only that platform. A pure documentation change
is recorded as documentation-only and does not create a fake app build. A
version manifest is the single source of truth, and a version-history ledger
records commit, affected platforms, old -> new version/code, scope and
validation. Platform-specific release tags are used; a combined release lists
all included platform versions and codes. Generated metadata, About/CLI,
installers, packages and artifact names must agree with the manifest.

Regression guard: CI must reject version/code decreases, generated-field
mismatches, missing manifest/ledger entries for shipped changes, and Linux RPM
Version/Release values that drift from the Linux track.

## OD-047 - Device-attributed listening across platforms

Every installation has a stable random `device_id` and a user-editable
`device_name`, plus platform family (`windows`, `linux`, `macos`, `android`,
`android-tv`, later `ios`/`watch`), optional model/device hint, app version and
build code. Never use a hardware serial, MAC address, advertising ID or other
hardware fingerprint as identity. Desktop, Android phone, Android TV and future
clients send this descriptor on playback sessions, completed listens and
ratings over the authenticated paired channel.

The host records device attribution as a snapshot on each session/listen/event
alongside the device registry: host-local playback uses the desktop's own
descriptor, and paired clients resolve from their authenticated device record
plus the submitted descriptor. Renaming or revoking a device updates the
registry but must not rewrite historical listens. Existing events without a
snapshot are backfilled only from unambiguous records; otherwise they remain
legacy/unknown rather than being guessed. Two phones must appear as distinct
devices, never as a generic "mobile" tag, and the same contract lets desktop
clients report distinct network listens to a future family/headless host.

Listening reports, scrobble/outbox context and device management surfaces show
per-device attribution and counts (for example `Phone · Android`,
`Studio PC · Windows`, `Laptop · Linux`, `Living Room TV · Android TV`).
Device names stay on local/authenticated paths, are never placed in public
exports/logs/URLs, and are not sent to external scrobble providers unless a
provider requires a specific field. Regression tests must cover two mobile
devices, desktop-local attribution, a paired desktop client on the network,
rename-with-historical-snapshot preservation and private/redacted reporting.

## OD-048 - Collaboration credit style in Get Info Sorting

The Get Info Sorting tab controls presentation of equal-billed collaborator
credits: middle dot (`·`, default), `x`, `&`, or `+`, with a "Credited as"
preview. For example, a track whose artists are Dua Lipa and Angèle can be
credited as "Dua Lipa x Angèle". This is display-only: raw tags, XML, Artist
and Album Artist identities, and featured roles stay canonical, and the choice
is stored as an explicit user credit correction in the artist-credits sidecar
for that recording.

Regression guard: `artist_credits::tests::collaborator_separator_changes_only_presentation_join`,
`get_info::tests::collaboration_style_changes_display_credit` and
`credit_enrich::tests::user_credit_override_preserves_resolver_entries_and_wins`.
