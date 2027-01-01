# Desktop UI audit against the Apple HIG references

Reviewed 2026-12-30 using the Apple Design reference set (the Apple Human
Interface Guidelines Markdown pages, checked 2026-12-22). Citations use the
reference file and heading, for example `accessibility.md › Vision`. Reference
selection and the shared review workflow are recorded in
[the UI/UX workflow](ui-ux-workflow.md). This is a sanitized engineering audit;
screenshots and raw captures stay out of the public tree.

## Scope and method

The audit covered the desktop window (`crates/eternal-app/ui/`) rather than the
Android or TV surfaces: navigation and library views, album grid and expanded
album panel, player bar, Get Info, Album Info, dialogs, menus and theme tokens.
The UI is a Slint desktop app, so macOS conventions were translated as
cross-platform desktop principles where applicable (`cross-platform.md ›
Conventions to check`).

Contrast values below are computed from the actual theme values in
`assets/themes/catalog.json`, not estimated from screenshots. Owner decisions
in `docs/owner-decisions.md` remain binding: this audit does not remove or
restyle an owner-designed element merely because a generic guideline suggests
another arrangement.

## Changes made in this pass

- **Get Info performer editors:** Artist and Album Artist share one reusable
  single-line token editor: the label sits above a wrapping token row that
  holds the chips and an inline "Add artist" input with a plus button. Each
  chip has a role control (featured guest toggle) and a remove control without
  adding a second form section. This follows `layout.md › Visual hierarchy`
  (group related controls), `token-fields.md › Best practices` (tokens and
  inline entry), `text-fields.md › Best practices` (hint, logical Tab order)
  and `accessibility.md › Mobility` (20 × 20 px minimum, 28 px controls). The
  Sorting tab owns the presentation-only collaboration separator and Credited
  as preview; raw tags and identities stay canonical (OD-045, OD-048).
- **Get Info quality chips:** the header shows at most three compact chips
  (codec, Hi-Res or Lossless, resolution or bitrate) derived only from probed
  or imported values. This is progressive disclosure (`layout.md › Visual
  hierarchy`) and uses 10 px minimum text with semantic ink tokens.
- **Typography floor:** removed 8 px and 9 px UI text from the player bar
  quality/repeat labels, New & Popular and Now Playing. The smallest text is
  now 10 px, matching `typography.md › Best practices` (macOS minimum 10 pt)
  and avoiding light weights at small sizes.
- **Accessibility labels and actions:** `PrimaryButton`, `InfoCheck`, the
  explicit-lyrics Clear control, performer add controls and token remove
  controls expose roles, labels and default actions (`accessibility.md ›
  Vision`, `buttons.md › Best practices`).
- **Core theme contrast:** Eternal Light, Eternal Dark, Millennium and
  Catppuccin Mocha now keep semantic text pairs at 4.5:1 or better on canvas,
  sidebar, chrome, selected rows, accent fills, selection fills and status
  surfaces (`accessibility.md › Vision`; `color.md › Color management`).
  Millennium's muted/caption ink and accent were darkened; Eternal Light's
  muted/caption ink were darkened. A regression test
  `core_themes_keep_semantic_text_contrast_at_or_above_aa` checks these pairs.
- **New & Popular highlight:** the timer label uses secondary ink instead of
  the accent colour on a tinted row, fixing its 3.5–4.0:1 light-theme contrast
  (`color.md › Color`); the row height was raised from 24 to 28 px.

## 2026-12-31 accessibility and adaptive layout pass

- **Whole-catalogue colour normalisation:** `theme::colors` now normalises the
  resolved semantic roles for all 65 appearances at load time. Existing
  surfaces stay untouched; an ink role is left alone when it already passes and
  otherwise mixed toward black or white only as far as needed to clear 4.6:1
  across every desktop surface where it is painted. Accent is fitted before
  `accent_ink` so the button fill and its label move together. The guard
  `catalogue_themes_keep_semantic_text_contrast_at_or_above_aa` walks every
  catalogue entry and every supported text/surface pair (`accessibility.md ›
  Vision`, `color.md › Color management`).
- **Comfortable targets:** the player display now starts at 68 px tall, with
  32 × 32 px transport buttons, a 64 × 32 px play/pause pill, 16 × 20 px stars,
  28 × 20 px shuffle/repeat targets and a 28 px volume touch area. Navigation
  tabs are 30 px tall, menu-bar entries 32 px, menu commands 28 px (32 px for
  the action sheet with 16 px glyph tiles), sidebar rows 28 px, table and column
  rows 28 px, artist/group track rows 28 px, playlist actions 32 px and the
  expanded-album close control 40 × 40 px. The compact and full player zones
  were widened to keep the larger controls from colliding (`accessibility.md ›
  Mobility`, `buttons.md › Best practices`).
- **Text-scaled main surfaces:** `Tokens.text-scale` now mirrors the operating
  system text multiplier. Body/title/caption type, row/header heights,
  navigation/menu/status heights, the player display and its three text rows,
  source-list rows, column-browser rows, group-browser track rows, album-grid
  card/panel heights, album-panel track offsets and playlist-hero typography
  grow together instead of clipping (`typography.md › Supporting Dynamic
  Type`, `layout.md › Adaptability`). A guard rejects any fixed font below
  10 px across the desktop Slint sources.
- **Control feedback and accessible actions:** transport controls gained
  pressed/hover feedback and default accessible actions; shuffle/repeat targets
  gained hover surfaces; context-sheet and menu-panel rows now expose button
  roles, labels, enabled state and default actions. Hover, focus and reduced
  motion behaviour from the earlier pass is retained.
- **Audit follow-up:** the idle LCD wordmark is now fitted against both LCD
  gradient endpoints (40 catalogue pairs previously fell below 4.5:1), the
  four core Slint palettes are guarded against drift from `catalog.json`, and
  the main-window Connect status control now grows with the system text scale
  instead of staying a fixed 22 px target.

## Audit findings and follow-up

| Area | Finding | Reference | Priority | Status |
|---|---|---|---|---|
| Theme catalogue | 60 imported terminal palettes were not designed for UI text roles; many fail 4.5:1 on muted/caption ink, selection pairs or status surfaces (for example `solarized-light`, `tokyonight-day`, `catppuccin-latte`). | `accessibility.md › Vision`, `color.md › Color management` | High | Closed — all 65 themes are normalised at load and guarded by `catalogue_themes_keep_semantic_text_contrast_at_or_above_aa`; palette surfaces retain their imported identity |
| Player bar density | Transport, mode icons and rating stars sat in 12–16 px targets; the 20 × 20 px minimum was not consistently met. | `accessibility.md › Mobility`, `buttons.md › Best practices` | High | Closed — 32 px transport targets, 16 × 20 px stars, 28 × 20 px mode targets, larger display and wider balanced zones |
| Typography scaling | Main library, player, menu, context and album/artist surfaces now follow `Tokens.text-scale`; modal surfaces still need hardening. | `typography.md › Supporting Dynamic Type`, `layout.md › Adaptability` | Medium | Open — Get Info, Album Info, Preferences and destructive/import dialogs still use fixed panel heights and pixel type; verify and convert them next |
| Small rows | Some list, column and gallery rows remained 22–24 px high. | `accessibility.md › Mobility` | Medium | Closed — table, column, sidebar, artist, menu and context rows now start at 28–32 px and scale with text size |
| Custom controls | Context and menu rows now carry roles and default actions, and transport controls gained pressed/hover feedback. A full screen-reader pass on physical hardware is still required. | `accessibility.md › Vision`, `buttons.md › Best practices` | Medium | Open — verify with the Linux/Windows accessibility tree |
| Dialog conventions | Get Info and Album Info are in-window modals; Escape/Cancel/OK work, one primary action is used, and destructive artwork confirmation is staged. Keep one modal at a time and preserve focus return. | `modality.md › Best practices`, `buttons.md › Role` | Low | Verified by code; keep regression coverage |
| Appearance choice | Eternal offers an in-app appearance selector; the HIG generally recommends following the system appearance. | `dark-mode.md › Best practices` | Low | Owner decision — keep theme choices, default to the system-appropriate Eternal appearance |
| Motion | Reduce Motion freezes lava/frost and shortens transitions; progress and status remain textual. | `accessibility.md › Cognitive` | Low | Verified by code; retain |
| Menu and keyboard | A real menu bar with accelerators, tab order, field focus borders and Enter/Escape paths exist on desktop. | `designing-for-macos.md › Best practices`, `keyboards.md` | Low | Verified by code; keep regression coverage |

## Recommended change sequence

1. **Modal dialog scaling:** pass `Tokens.text-scale` through Get Info, Album
   Info, Preferences, playlist/delete/missing dialogs and import/convert, making
   their panel heights content-driven and checking 100%, 150% and 200%.
2. **Accessibility tree verification:** run the desktop build with the screen
   reader on Fedora/GNOME and Windows, checking labels, roles, focus order,
   menu/context actions and state changes; record only sanitized results.
3. **Secondary panel coverage:** bring settings, sync, CD-import and conversion
   surfaces onto the same target-size and text-scale guards as the main window.
4. **Visual regression captures:** retain sanitized 100%/150%/200% captures for
   the player bar, library table, album panel, artist browser and dialogs in
   ignored evidence folders before any further restyling.

Items marked Open are implementation work, not claims of current compliance.
