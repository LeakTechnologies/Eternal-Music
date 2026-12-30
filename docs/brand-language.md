# Brand language

Status reviewed: 2026-10-26.

Eternal is its own product. Its name, layout, wording, installer and release
notes should read as Eternal, not as a reskin of another player.

## Rules

- **Name the product, not a competitor.** Use "Eternal", "the desktop app",
  "the phone app" and "the connected host". Do not use another product's name as
  a feature name, mode name, colour name or marketing shorthand.
- **Do not imitate another product's presentation.** That includes copied
  installer pages, copied setup copy, a vendor logo, a vendor's application icon,
  and layouts whose only purpose is to be mistaken for that vendor's product.
- **Compatibility can be factual.** A technical document or import screen may
  name a file format when the user must recognise the file. Say "library XML"
  first; add the source name only when it prevents a wrong file choice.
- **Integrations name themselves only when connected.** A service is named after
  the user has chosen it and the screen is about that connection. An unconnected
  placeholder says "Listening history isn't connected", not a brand slogan.
- **No implied endorsement.** Do not use another company's marks, screenshots,
  trade dress or "works with" claims unless there is a real, verified integration
  and the applicable terms allow it.

## Wording choices

| Avoid | Prefer |
|---|---|
| A third-party product name in an import command | "Import Library XML…" |
| A third-party product name for a colour or theme accent | "Classic Blue" |
| "Import a third-party library to begin" | "Import a library XML export to begin" |
| A device brand as a sync headline | "Portable-player transfer" or "Device transfer" |
| A third-party brand as a quality or layout descriptor | "Quality indicator", "Home" |

Technical runbooks, compatibility notes and internal research records may retain
exact product names and versions where they identify the thing under study. That
is provenance, not product copy. The same care applies to release notes, the
installer, the Windows package metadata, README headlines and anything shown on
first launch.

Eternal's product documentation follows [the product identity policy](product-identity.md):
lead with Eternal, use internal research records for exact artifact/provenance
detail, and never use another product's name as Eternal's feature vocabulary.

## Current audit

Public release, desktop, mobile and TV copy uses neutral import, accent,
listening-history, artist-information and layout wording. Internal identifiers
used for compatibility with saved preferences and recorded evidence are not
user-facing. Historical compatibility names remain only where a format or file
choice must be recognised by the user, and are described neutrally first.

## Surface and interaction principles

- **Clarity over ornament.** Use typographic hierarchy, spacing, grouping and
  direct labels before decoration. A control should explain itself without a
  permanent instruction paragraph.
- **Restraint with materials.** Do not use frosted glass, decorative blur,
  heavy shadows or transparency as a default surface treatment. Existing
  artwork-driven backgrounds and the lava/frost system follow their recorded
  owner decisions; they are not a reason to add glass effects to controls,
  menus or dialogs.
- **Motion is feedback.** Animation should orient the user, confirm a state
  change or explain a transition. Avoid decorative motion that competes with
  playback or slows routine actions.
- **Platform-native behaviour.** Respect keyboard focus, D-pad navigation,
  touch targets, system back/gesture expectations, accessibility labels and
  text scaling. Windows, Linux, Android and TV should feel like the same
  product without pretending to be another operating system's app.
- **One coherent product.** Reuse the existing theme, type and component
  language instead of importing a separate visual kit. New surfaces should
  look like Eternal at a glance and remain legible at the smallest supported
  size.
- **No copied identity.** The principles above describe behaviour and
  hierarchy, not another vendor's assets, icons, copy, controls or trade dress.
