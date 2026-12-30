# Contributing to Eternal

## Before you start

- Read [SECURITY.md](SECURITY.md) before reporting a vulnerability. Security
  reports go through private GitHub advisories, not public issues.
- Use public issues for reproducible defects, feature proposals and scoped
  tasks. Include the affected version/build, platform and sanitized steps.
- Do not include tokens, pairing codes, private host addresses, local filesystem
  paths, personal media metadata or raw captures in issues, pull requests,
  commits or tests.

## Local checks

The Rust workspace is the primary build surface:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets
cargo test --workspace
cargo test -p eternal-update
```

Android changes additionally require the repository text check before any build
or device install:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File android/scripts/check-text-encoding.ps1
```

Public release builds use production signing keys supplied only through the
protected release environment. Never add signing keys, keystores, certificates,
tokens or release secrets to the repository. Development host update endpoints
are behind the `dev-host-updates` feature and `ETERNAL_DEV_HOST_UPDATES=1` and
must not be enabled in production builds.

## Pull requests

- Keep a pull request focused on one issue or scoped change.
- State what was verified locally and what still needs device, hardware or
  maintainer acceptance.
- Update the relevant documentation when behavior or release/version metadata
  changes. Version changes must update `versions/manifest.json` and
  `docs/version-history.md` together.
- Do not add generated secrets, local machine paths or private evidence.
- Do not add AI attribution in commits, code comments or documentation.
