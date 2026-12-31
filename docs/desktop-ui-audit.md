# Desktop UI audit against the Apple HIG references

Reviewed 2026-12-30 using the Apple Design reference set (the Apple Human
Interface Guidelines Markdown pages, checked 2026-12-22). Citations use the
reference file and heading, for example `accessibility.md › Vision`. This is a
sanitized engineering audit; screenshots and raw captures stay out of the
public tree.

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

## Audit findings and follow-up

| Area | Finding | Reference | Priority | Status |
|---|---|---|---|---|
| Theme catalogue | 60 imported terminal palettes were not designed for UI text roles; many fail 4.5:1 on muted/caption ink, selection pairs or status surfaces (for example `solarized-light`, `tokyonight-day`, `catppuccin-latte`). | `accessibility.md › Vision`, `color.md › Color management` | High | Open — derive accessible UI variants per role or constrain selectable themes, then add a catalogue-wide test |
| Player bar density | Transport, mode icons and rating stars sit in 12–16 px targets; the 20 × 20 px macOS minimum is not consistently met. | `accessibility.md › Mobility`, `buttons.md › Best practices` | High | Open — widen the LCD and toolbar budget or use a overflow menu for secondary transport controls |
| Typography scaling | Some text uses `root.text-scale`, while fixed card, header and panel heights use pixel values; the largest system text scale can clip labels. | `typography.md › Supporting Dynamic Type`, `layout.md › Adaptability` | Medium | Open — convert fixed row/header heights to content-driven or scaled values |
| Small rows | Some list, column and gallery rows remain 22–24 px high (the 20 px minimum is met, the 28 px default is not). | `accessibility.md › Mobility` | Medium | Open — increase dense list rows where the layout budget allows |
| Custom controls | InfoField, InfoCheck and InfoTab are custom Slint controls; keyboard order, visible accent focus and accessibility roles are now covered, but a full screen-reader pass on physical hardware is still required. | `accessibility.md › Vision`, `buttons.md › Best practices` | Medium | Open — verify with the Linux/Windows accessibility tree |
| Dialog conventions | Get Info and Album Info are in-window modals; Escape/Cancel/OK work, one primary action is used, and destructive artwork confirmation is staged. Keep one modal at a time and preserve focus return. | `modality.md › Best practices`, `buttons.md › Role` | Low | Verified by code; keep regression coverage |
| Appearance choice | Eternal offers an in-app appearance selector; the HIG generally recommends following the system appearance. | `dark-mode.md › Best practices` | Low | Owner decision — keep theme choices, default to the system-appropriate Eternal appearance |
| Motion | Reduce Motion freezes lava/frost and shortens transitions; progress and status remain textual. | `accessibility.md › Cognitive` | Low | Verified by code; retain |
| Menu and keyboard | A real menu bar with accelerators, tab order, field focus borders and Enter/Escape paths exist on desktop. | `designing-for-macos.md › Best practices`, `keyboards.md` | Low | Verified by code; keep regression coverage |

## Recommended change sequence

1. **Theme accessibility pass:** normalise `accent_ink`, `selection_ink`,
   `status_ink`, `muted_ink` and `caption_ink` against their paired surfaces
   for every catalogue theme, with a catalogue-wide contrast test. This is the
   largest remaining legibility risk.
2. **Player-bar target sizing:** move rarely used transport modes into the
   existing menu or a compact overflow, and give the remaining mode/rating
   controls at least 20 × 20 px targets without widening the strip beyond the
   compact-player breakpoint.
3. **Scale-safe layouts:** replace fixed pixel heights around text with
   preferred-height or scaled values so 200% text scaling keeps hierarchy and
   avoids clipping.
4. **Accessibility tree verification:** run the desktop build with the screen
   reader on Fedora/GNOME and Windows, checking labels, roles, focus order and
   state changes; record only sanitized results.

Items marked Open are implementation work, not claims of current compliance.
