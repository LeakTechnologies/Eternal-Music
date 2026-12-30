# Build milestones and Git versions

## Per-platform version tracks (owner decision 2026-12-30, OD-046)

Platforms are counted separately. Android phone and TV share one APK track;
Windows, Linux/RPM and macOS each have their own SemVer `versionName` and
monotonic build code. Keep the existing Windows baseline (`0.1.96`, build `96`)
and the existing Linux RPM package's Version/Release baseline; do not reset a
package to match another platform. RPM `Version` is the platform `versionName`
and `Release` includes its monotonic build code so package ordering remains
correct.

The version manifest at [`versions/manifest.json`](../versions/manifest.json)
is the source of truth and [`docs/version-history.md`](version-history.md)
records every shipped change/fix: commit, affected platform(s), old -> new
version/code, scope and validation. Cross-platform desktop changes increment
Windows, Linux and macOS together; platform-specific changes increment only
that platform; documentation-only changes are recorded without pretending to be
app builds. Platform-specific release tags are used; a combined release lists
every included platform version and code. Generated metadata, About/CLI,
installers/RPM packages and artifact names must match the manifest, and CI
rejects decreases, mismatches or missing ledger entries through
[`scripts/check-version-manifest.ps1`](../scripts/check-version-manifest.ps1).

Public releases use the stable/beta channel model in
[the update channel plan](update-channel-plan.md): GitHub Releases is the sole
public update source and each release publishes a signed `eternal.json`
manifest with its artifacts.

Eternal uses descriptive commits for individual changes and annotated Git tags for
checked, runnable milestones. A commit is not automatically a release candidate.

- `v<major>.<minor>.<patch>-pre.N`: a combined desktop and Android pre-release
  built by the release workflow. It is installable for testing, not the stable
  update channel. `N` increments per checked pre-release of that version.
- `v<major>.<minor>.<patch>-rc.N`: the planned release scope is complete; builds
  are undergoing release validation.
- `v<major>.<minor>.<patch>`: the release checklist is accepted and the stable
  channel is published.
- Historical `v0.1.0-preview.N` tags are desktop-only milestones. They remain
  valid records of the preview sequence and are not reused.

Increment N for each successfully checked milestone of that kind. Failed work stays
in commits and does not receive a successful milestone tag. Do not move or reuse a
published tag. Fixes get a new tag. Versions describe the released products;
foundation crates can have their own package versions. Since `0.1.27`, the
desktop package version and the Android `versionName` share the base version of a
combined pre-release.

For every tag, record the source commit, supported features, validation and known
limits in the milestone notes. Run appropriate tests, inspect the runnable UI,
commit the finished changes, create an annotated tag and push both commit and tag.
Git history and `git tag --list --sort=version:refname` provide the milestone count.

No release candidate is claimed merely because the window launches. Full library
workflow fidelity remains governed by the fidelity audit, independently of an
early preview's usability.

## Milestone ownership and future versions

Release-version decisions are owned for the whole project: patch, minor and
major. Every major and minor milestone, including `0.2.0`, `0.3.0`, `1.0.0` and
later, gets its own feature-based acceptance gate. A high patch count, elapsed
time or one completed feature is not sufficient to claim a minor or major
version.

A major version marks a documented compatibility, data-format or
product-generation boundary. It needs the migration and support notes for that
boundary, not merely a larger number in the tag.

Feature and major-bugfix pushes continue on the current line. A `-pre.N` tag may
be prepared when the scoped work is code-complete, but a stable major or minor is
claimed only after its gate evidence is accepted. The `0.2.0` gate below is the
current instance of this rule, not a one-off exception.

## 0.2.0 release gate

`0.2.0` is a product milestone, not a patch-count milestone. Do not bump to it
merely because the `0.1.x` patch number is high. Keep the `0.1.x` line until the
following are true:

- the compact mobile collection layouts for Artist, Album and Playlist are complete
  and accepted, including narrow-width and long-title cases;
- timed and word-synced lyrics, lyric seeking and follow behavior are accepted;
- ratings are verified as host-authoritative in both client-to-host and
  desktop-to-client directions;
- TV source is aligned with the accepted presentation/data changes and its
  hardware acceptance pass is complete;
- no blocking playback, library, lyrics, rating, pairing or update defect remains;
- the milestone notes, platform version ledger and combined release artifacts are
  updated from the accepting commit.

When the scope is code-complete but still awaiting acceptance, use
`v0.2.0-pre.1`. Claim `v0.2.0` only after the release checklist and stable update
path are accepted.
