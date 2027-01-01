# Agent guidance for this repository

This is the public Eternal repository. Work from a clone of
`https://github.com/LeakTechnologies/Eternal-Music` on `master`; do not copy
private paths, private issue numbers, local test libraries or internal evidence
into this tree.

## Core checks

- Rust changes: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets`,
  `cargo test --workspace`. The signed-manifest crate is `crates/eternal-update`.
- Android changes: run `android/scripts/check-text-encoding.ps1` before any build
  or install. Do not run destructive instrumented tests against a personal
  device.
- Version/release changes: run `scripts/check-version-manifest.ps1` and update
  `versions/manifest.json` plus `docs/version-history.md` together.
- UI/UX changes: follow [docs/ui-ux-workflow.md](docs/ui-ux-workflow.md) and keep
  `docs/owner-decisions.md` binding.

## Privacy and security

- Never commit tokens, pairing codes, private host addresses, personal device
  identifiers, local filesystem paths, raw screenshots/logs or test fixtures.
- Security vulnerabilities are reported privately through GitHub advisories.
- Release signing material belongs only in the protected `release` environment
  in CI. Development builds must not require or expose production keys.
- Host APK update endpoints exist only behind the `dev-host-updates` Cargo
  feature and `ETERNAL_DEV_HOST_UPDATES=1` runtime opt-in. Do not make them part
  of the production update flow.

## Documentation and encoding

- Keep public docs factual and sanitized; do not present planned behavior as
  shipped behavior.
- Use UTF-8 text. Avoid mojibake and replacement glyphs in Android UI sources
  and docs.
- Also follow [CONTRIBUTING.md](CONTRIBUTING.md).
