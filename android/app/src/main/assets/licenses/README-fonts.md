# Interface fonts

Fourteen font families are packaged with Eternal on desktop, Android phone and
Android TV. The Android/TV copies live in `res/font`; the desktop copies are
embedded in the executable and used by `crates/eternal-app/ui/app-window.slint`
and `crates/eternal-app/ui/theme.slint`.

| Family | Files | Role | Licence |
|---|---|---|---|
| Roboto | `Roboto-Regular.ttf`, `Roboto-Medium.ttf`, `Roboto-Bold.ttf` | Interface text (default font family) | SIL Open Font License 1.1 — see `OFL-Roboto.txt` |
| Creato Display | `CreatoDisplay-Regular.otf`, `CreatoDisplay-Medium.otf`, `CreatoDisplay-Bold.otf` | Display text: the view title, the now-playing title, the source-list heading | SIL Open Font License 1.1 — see `OFL-CreatoDisplay.txt` |
| Poppins | `Poppins-Regular.ttf`, `Poppins-Medium.ttf`, `Poppins-Bold.ttf` | Interface alternative | SIL Open Font License 1.1 — see `OFL-Poppins.txt` |
| Michroma | `Michroma-Regular.ttf` | Idle player wordmark only; deliberately not offered as an interface face | SIL Open Font License 1.1 — see `OFL-Michroma.txt` |

All licence texts are shipped next to the font files, and each font's own name
table repeats its licence (`OFL-Roboto.txt` is also recorded inside the Roboto
files as "This Font Software is licensed under the SIL Open Font License,
Version 1.1").

## Provenance

**Roboto** comes from the upstream font release
project (`ofl/roboto/Roboto[wdth,wght].ttf`, version 3.015). Upstream
ships one variable font; the three files here were instanced from it at
`wght` 400, 500 and 700 with `fontTools.varLib.instancer`, and the name table
was set to the legacy family `Roboto` with the subfamily naming the weight, so
that a font request can be matched by family and weight. The instanced files
carry the same OFL 1.1 licence as the source. No glyph outlines were altered.

**Creato Display** comes from the author's distribution: © 2021 Anugrah Pasau,
SIL Open Font License 1.1 with the Reserved Font Name `Creato Display`
(`OFL-CreatoDisplay.txt`). The files are used **unmodified** — the OFL's
reserved font name means a modified copy may not keep the name "Creato
Display", so no renaming or editing of these files is permitted.

**Poppins** comes from the upstream font release project
(`ofl/poppins`, version 4.004, © 2020 The Poppins Project Authors), SIL Open
Font License 1.1 (`OFL-Poppins.txt`). The Regular, Medium and Bold weights are
embedded unmodified. The Medium file carries the typographic family name
`Poppins` with the subfamily `Medium`, so a request for the family at weight 500
matches it rather than falling back to Regular or Bold. The licence declares no
Reserved Font Name, so a future modified copy could keep the name.

**Michroma** comes from the upstream font release project
(`ofl/michroma`, © 2011 The Michroma Project Authors), SIL Open Font License 1.1
(`OFL-Michroma.txt`), embedded unmodified. It has a single Regular weight and is
registered for the idle player's wordmark only. It is intentionally absent from
the interface font choices: the wordmark is a brand mark and must not look like
the library's own type.

## A note on fidelity

Eternal deliberately uses its own interface typefaces rather than the system
font stack of a historical desktop reference. Roboto and Creato Display are the
default choices; the embedded families can be changed through the shared theme
tokens without restoring a platform-specific system font.

## Weight note

The interface families are shipped in Regular, Medium and Bold, and the interface
uses Medium (`Tokens.font-weight-medium`). Michroma ships only Regular, which the
wordmark requests explicitly (weight 400), so no synthetic weight is assumed. A
request for a weight that is not embedded falls back to a system font, so the
interface weights are kept in step with the weights the interface uses.

## Additional interface families (2026-12-28)

The selection was expanded with ten additional SIL Open Font License 1.1
families. All three interface weights (Regular 400, Medium 500, Bold 700) are
embedded on desktop and Android, and each family's licence text is next to the
font files.

| Family | Files | Licence |
|---|---|---|
| Instrument Sans (primary candidate) | `InstrumentSans-{Regular,Medium,Bold}.ttf` | `OFL-InstrumentSans.txt` |
| Plus Jakarta Sans (primary candidate) | `PlusJakartaSans-{Regular,Medium,Bold}.ttf` | `OFL-PlusJakartaSans.txt` |
| Manrope (primary candidate) | `Manrope-{Regular,Medium,Bold}.ttf` | `OFL-Manrope.txt` |
| IBM Plex Sans | `IBMPlexSans-{Regular,Medium,Bold}.ttf` | `OFL-IBMPlexSans.txt` |
| Inter | `Inter-{Regular,Medium,Bold}.ttf` | `OFL-Inter.txt` |
| Source Sans 3 | `SourceSans3-{Regular,Medium,Bold}.ttf` | `OFL-SourceSans3.txt` |
| IBM Plex Mono | `IBMPlexMono-{Regular,Medium,Bold}.ttf` | `OFL-IBMPlexMono.txt` |
| JetBrains Mono | `JetBrainsMono-{Regular,Medium,Bold}.ttf` | `OFL-JetBrainsMono.txt` |
| Geist Mono | `GeistMono-{Regular,Medium,Bold}.ttf` | `OFL-GeistMono.txt` |
| IBM Plex Serif | `IBMPlexSerif-{Regular,Medium,Bold}.ttf` | `OFL-IBMPlexSerif.txt` |

Provenance: each family's licence text was downloaded from the upstream font release under the family OFL directory. Instrument Sans, Plus Jakarta Sans, Manrope, Inter, JetBrains
Mono and Geist Mono were instanced from the upstream variable TTF with
`fontTools.varLib.instancer` at `wght` 400/500/700 (other axes pinned to their
defaults), and their name tables were normalized to the family name plus the
weight subfamily so both Slint and Compose can match each weight; none of these
licences reserves a font name. IBM Plex Sans, Source Sans 3, IBM Plex Mono and
IBM Plex Serif retain their upstream static Regular/Medium/Bold files byte for
byte from the IBM Plex and Adobe Source Sans releases, because their licences
reserve the `Plex` and `Source` names. Glyph outlines and licence terms were not
altered. The three primary candidates are ordered first after Roboto in the
picker.
