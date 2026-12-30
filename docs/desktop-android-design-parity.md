# Desktop and Android design parity

Status: working design comparison, recorded 2026-11-23. This guides desktop
polish; it is not a requirement to copy mobile controls literally. Platform
capabilities stay explicit: offline downloads and download management remain
phone-only, and TV has no download UI.

## Where Android is currently stronger

- **One song action sheet.** The full-player sheet groups Download/Remove
  offline, queue and track actions in one predictable place. Desktop actions
  were split between a table context menu and unrelated controls.
- **Artwork as the surface.** The full player derives its background from the
  cover palette, keeps a lightbox for the album gallery and uses a compact
  portrait hero so the first tracks stay visible.
- **Compact context.** Portrait album details use a horizontal cover/identity
  hero instead of a large centred cover. The alphabet rail is a soft, wide
  touch lane with readable labels.
- **Visible library state.** Downloaded badges, source filters with counts and
  a persistent download manager make the current collection state legible.
- **Direct manipulation.** The full-player sheet, swipeable tabs and clear
  touch targets make common actions reachable without hunting through menus.
- **Motion as feedback.** Panel height/fade transitions and a controlled lava
  field make state changes feel connected to the content.

## Where desktop is currently stronger

- Multi-select tables, column resizing/reordering, keyboard navigation and
  precise metadata editing.
- Full queue and playback context, album/artist grouping and a persistent
  sidebar for large libraries.
- File and library operations that need a pointer, multiple windows or
  Explorer integration.

Desktop should keep those strengths and borrow the mobile *interaction model*,
not collapse the information density that makes desktop useful.

## Incorporation priorities

1. **Make playlist work first-class.** Create and name an explicit playlist,
   drag library rows onto playlist rows, and expose Add to Playlist on song and
   album context menus. Smart playlists reject manual membership with an
   explanation rather than silently accepting it. The next increment is
   rename/remove/reorder and visible drop-target feedback.
2. **Unify song and album actions.** The desktop context menu should express the
   same action groups as the Android sheet, with desktop-only verbs such as Get
   Info, Show in Explorer, Play Next, Add to Queue and rating. Download verbs
   remain absent on desktop.
3. **Bring the artwork language across.** The Albums view now uses the player
   lava field as a quiet background. The next step is a reusable palette field
   for artist and playlist surfaces, with a contrast guard so text remains
   readable in both appearances.
4. **Compact detail headers.** Album/artist detail headers should use the
   mobile horizontal hero where it fits, while retaining desktop table columns
   and multi-select beneath it.
5. **Expose library state.** Equivalent desktop filters can separate local files,
   missing sources and downloaded phone copies without adding a download button.
6. **Keep one visual feedback vocabulary.** Use the same panel transition,
   selection emphasis and status language on both clients; do not introduce a
   second set of desktop-only interaction rules for the same action.

## Guardrails

- Owner-approved surfaces are not changed for novelty. Check
  [owner decisions](owner-decisions.md) before removing or restyling one.
- The full-player action sheet remains the reference song-context design.
- No desktop download or offline-management UI.
- A design idea from Android is evidence to adapt, not a command to mirror a
  phone screen on a desktop window.
