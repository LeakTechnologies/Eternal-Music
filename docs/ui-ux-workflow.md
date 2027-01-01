# UI/UX reference and review workflow

Status: adopted 2027-01-01. This is the shared design-review approach for the
Windows/Linux desktop, Android phone, Android TV and shared music-player
surfaces. It complements, and never overrides, [owner decisions](owner-decisions.md),
[brand language](brand-language.md), [desktop/Android design parity](desktop-android-design-parity.md)
and the [desktop UI audit](desktop-ui-audit.md).

## Reference set

The repositories below are references for principles, patterns and checks. They
are not dependencies, vendored sources or design templates. Star counts were
checked on 2027-01-01 and are only a rough adoption signal.

### Review and agent references

| Repository | Approx. stars | Use |
|---|---:|---|
| [`dickwu/apple-design-skill`](https://github.com/dickwu/apple-design-skill) | 10.7k | Primary HIG-based review lens: design principles, accessibility, platform conventions, loading/feedback, content and improvement mode. |
| [`anthropics/skills`](https://github.com/anthropics/skills) | 214k | General Agent Skills, especially `frontend-design`, `theme-factory`, `brand-guidelines` and `canvas-design`. Useful for design critique and design-token thinking; web/agent-oriented, not Slint or Compose specific. |
| [`hesreallyhim/awesome-claude-code`](https://github.com/hesreallyhim/awesome-claude-code) | 61k | Discovery index for agent skills and workflows. Do not treat listed tools as approved design authority. |
| [`PatrickJS/awesome-cursorrules`](https://github.com/PatrickJS/awesome-cursorrules) | 41k | Discovery index for UI/UX coding rules. Extract relevant principles only; do not paste generic rule sets into the repository. |

Apple-specific modes such as Liquid Glass, iPhone Duo, Apple Pay/App Review and
touch-on-Mac do not change Eternal's current product decisions. Use them only
when planning an Apple-platform client or when a cross-platform principle
genuinely applies.

### Android and Compose

| Repository | Approx. stars | Use |
|---|---:|---|
| [`android/compose-samples`](https://github.com/android/compose-samples) | 23.6k | Official Jetpack Compose patterns, adaptive layouts, state and component structure. |
| [`android/nowinandroid`](https://github.com/android/nowinandroid) | 22.3k | Production Compose architecture, Material 3 usage, adaptive navigation and modular UI patterns. |
| [`material-components/material-components-android`](https://github.com/material-components/material-components-android) | 17.5k | Material component behavior and API reference. Maintenance mode; do not introduce a parallel Material kit. |
| [`google/Accessibility-Test-Framework-for-Android`](https://github.com/google/Accessibility-Test-Framework-for-Android) | 533 | Automated Android accessibility checks that can complement our existing Compose guard tests. |
| [`cvs-health/android-compose-accessibility-techniques`](https://github.com/cvs-health/android-compose-accessibility-techniques) | 134 | Small, directly relevant Compose accessibility examples: semantics, touch targets, headings and TalkBack behavior. |
| [`android/tv-samples`](https://github.com/android/tv-samples) | 1.3k | Android TV focus, D-pad, leanback and card patterns for the TV client. |

### Music-player UX

| Repository | Approx. stars | Use |
|---|---:|---|
| [`MetrolistGroup/Metrolist`](https://github.com/MetrolistGroup/Metrolist) | 17k | Material 3 music client across Android, iOS and desktop; navigation, queue and player interaction comparisons. |
| [`namidaco/namida`](https://github.com/namidaco/namida) | 7.3k | Feature-rich music/video player; queue, library and compact mobile UX comparisons. Flutter-based. |
| [`z-huang/InnerTune`](https://github.com/z-huang/InnerTune) | 6.2k | Material 3 music UI patterns. |
| [`OuterTune/OuterTune`](https://github.com/OuterTune/OuterTune) | 5.5k | Active Material 3 local/streaming music player; closest Compose player reference. |
| [`fast4x/RiMusic`](https://github.com/fast4x/RiMusic) | 3.9k | Multilingual streaming music app; localization, discovery and compact mobile patterns. |

Use these for interaction and hierarchy comparisons only. Do not copy their
branding, layouts, icons, strings or visual identity into Eternal.

### Desktop, icons and craft

| Repository | Approx. stars | Use |
|---|---:|---|
| [`slint-ui/slint`](https://github.com/slint-ui/slint) | 25.2k | Official Slint toolkit and examples; primary reference for desktop component behavior and layout. |
| [`microsoft/fluentui`](https://github.com/microsoft/fluentui) | 20.5k | Fluent design tokens and Windows interaction/accessibility conventions. |
| [`google/material-design-icons`](https://github.com/google/material-design-icons) | 54.6k | Material Symbols/icon reference. Check the project's license and notices before adding an asset. |
| [`lucide-icons/lucide`](https://github.com/lucide-icons/lucide) | 26.9k | Clean MIT icon set for cross-platform consistency checks. |
| [`tabler/tabler-icons`](https://github.com/tabler/tabler-icons) | 23.2k | Large MIT icon set for fallback and comparison. |

## Workflow

1. **Scope and guardrails.** Read the linked issue, `owner-decisions.md`,
   `brand-language.md` and the platform parity/audit notes. Identify the exact
   surface, platform and owner-designed elements that must not change. If the
   request conflicts with a recorded owner decision, stop and ask the owner.
2. **Focused reference pass.** Pick two or three references from the tables
   above, not the whole list. Read only the relevant pages or sample modules and
   cite the specific principle/file in the proposal. Prefer local shallow clones
   kept outside the public tree when searching; do not add reference repos as
   dependencies or submodules.
3. **Design proposal.** For any multi-file or architectural UI change, write a
   concise three-bullet Markdown proposal (what changes, why/reference, how it
   will be verified) and wait for explicit authorization before editing code.
4. **Smallest coherent slice.** Reuse existing Eternal components, tokens and
   interaction vocabulary. Do not import a new design system or restyle an
   approved surface. Preserve platform behavior: keyboard focus on desktop,
   touch and TalkBack on phone, D-pad on TV.
5. **Verification.** Run the repository checks for the touched stack:
   Rust format/lint/tests for desktop and shared crates; Android text-encoding
   check, targeted unit tests and a build for phone/TV changes. Add a
   regression guard when a rule can be tested mechanically. Verify visually on
   the actual target: the user-facing Android phone first, the desktop build on
   Windows, and TV only when hardware is accessible. Keep raw captures in
   ignored local evidence folders.
6. **Record and close.** Update the relevant issue with what was verified, what
   remains unverified and links to the fixing commits. Update an audit or
   parity document when a durable rule or gap changes. Close an issue only when
   its completion criterion and evidence exist.

## Review questions

- Does this preserve the owner-approved layout, theme, brand language and
  platform conventions?
- Is the hierarchy clear without permanent explanatory copy, and does it work
  at large text scale and the smallest supported window/phone width?
- Are contrast, touch/pointer targets, focus order, accessibility labels,
  loading, empty and error states covered?
- Is the reference being used as evidence for a principle rather than copied
  as an identity?
- Is the change verified on the platform the user actually uses, with remaining
  gaps stated honestly?
