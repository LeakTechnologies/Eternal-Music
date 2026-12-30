# Product identity and documentation language

Status: binding documentation policy, 2026-11-09.
Refs #94.

Eternal is an original, local-first music library, player and listening
platform. Its product documentation should read as Eternal, not as a report on
another application.

Historical desktop research remains important. It is an input to Eternal's
design, not Eternal's identity. Exact artifact names, versions, hashes, Evidence
IDs and observations stay in internal research and audit records so the work can
be checked. They should not lead the README, product direction, preview guide or
feature specification.

## Naming hierarchy

| Context | Preferred language |
|---|---|
| Public product copy | Eternal, the desktop app, the phone app, the connected host |
| Library features | Library, library XML import, local playback, Smart Playlists, grouped views |
| Product direction | Eternal's desktop baseline, local-first music platform, Florian |
| Internal research summary | Reference desktop workflow, historical desktop observation |
| Evidence and audit records | Exact artifact, version, hash, Evidence ID and captured behavior |
| Technical formats | The actual format name when the user must recognize the file; otherwise "library XML" |

## Rules

1. **Lead with Eternal.** A reader who only reads the README should learn what
   Eternal is and does, not which product supplied the initial workflow study.
2. **Reference research is internal.** Detailed observation belongs in research
   documents, not in the first paragraph of product docs.
3. **Do not erase provenance.** Internal records keep the exact artifact name,
   version, hash and Evidence identifiers. Downplaying is a presentation rule,
   not an instruction to rewrite history.
4. **Do not make compatibility claims false.** If a file format or device
   protocol is specifically defined by another product, name it when the user
   must choose the right file or understand a real limitation. Prefer a neutral
   description first.
5. **No competitor-derived feature names.** Do not call a mode, skin, colour,
   button or workflow by another product's name. Use Eternal vocabulary.
6. **No REA-first public narrative.** Public docs should describe the resulting
   Eternal capability. Research method belongs in the evidence trail.
7. **No borrowed visual identity.** Do not copy another product's icons,
   screenshots, installer copy or trade dress. Compatibility is not cloning.
8. **Preserve technical truth.** A neutral heading does not justify deleting a
   real limitation, a failed test, an unresolved behavior or an evidence link.

## Where each kind of content belongs

- **README / landing docs:** Eternal's purpose, capabilities, setup and roadmap.
- **Product direction:** Eternal's own decisions, Florian, EternalDB, Listening,
  desktop/mobile/TV surfaces and long-term platform goals.
- **Behavioural specification:** Eternal's required behavior. Reference-specific
  provenance belongs in a linked research record.
- **Research and audit records:** exact observed artifacts, versions, hashes,
  Evidence IDs, test captures and unresolved compatibility findings.
- **Issue/PR descriptions:** Eternal's observable problem and outcome; cite the
  internal research record rather than repeating a full reference narrative.

## Current pass

This policy starts with the README, product documentation, desktop preview and
brand-language guide. Existing audit documents are intentionally left factual;
they remain linked as internal research records rather than product introductions.
