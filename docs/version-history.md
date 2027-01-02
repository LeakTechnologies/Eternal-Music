# Version history ledger

This ledger records every shipped app change or fix that moves a platform
version or build code. The manifest in `versions/manifest.json` is the source
of truth; build files, generated metadata, package names and installer names
must agree with it. Pure documentation changes are recorded as such and do not
pretend to be app builds.

Platforms are tracked separately per OD-046:

- `android`: Android phone and TV share one APK version/build track.
- `windows`: Windows desktop track (installer and portable build).
- `linux-rpm`: Linux desktop RPM track; the existing package baseline must be
  recorded before the first Linux release and must not be reset to match
  Windows or Android.
- `macos`: macOS desktop track; planned.
- `android-wear`: Wear module track; release scope is not yet committed.

For RPM, `Version` maps to the Linux `versionName` and `Release` includes the
monotonic Linux build code so package ordering stays correct.

## Records

| Date | Commit | Platform | Previous | New | Scope | Validation |
|---|---|---|---|---|---|---|
| 2026-12-30 | `ce28b98` | android | baseline | `0.1.300` (301) | Public snapshot baseline for the shared phone/TV APK track. | Source baseline recorded; no new build produced by this record. |
| 2026-12-30 | `f9085ae` | android | `0.1.300` (301) | `0.1.301` (302) | Signed GitHub Releases update path, partial-date Fresh Releases, dependency/CI alignment. | CI green on `f9085ae`; signed release acceptance pending. |
| 2026-12-31 | `713ea31` | android | `0.1.301` (302) | `0.1.302` (303) | Apple HIG mobile accessibility pass: all 65 themes normalised to WCAG AA, 48 dp primary phone targets, text-scale-aware controls and contrast-guarded lava/player surfaces. | Android unit tests and signed release build passed; debug build launched on Pixel 8 Pro; signed beta install acceptance pending. |
| 2026-12-31 | `8df7d61` | android | `0.1.302` (303) | `0.1.303` (304) | Fix connected Home hidden behind a full-height bottom bar, and skip unroutable Tailscale pairing routes when no VPN transport is active. | Route tests and Android unit tests passed; signed `v0.1.303-pre.1` published and installed on Pixel 8 Pro; LAN pairing, full connected Home and bottom navigation layout verified. |
| 2027-01-01 | `e430eeb` | android | `0.1.303` (304) | `0.1.304` (305) | Alternate title model/display controls, Instrument Sans default, floating status cards, artist portrait upload normalization/retry, collaboration and non-Latin artist classification, MusicBrainz credit fallback, LRCLIB duration tolerance and a six-album horizontal New release row with a plain badge. | Rust/Android unit tests, encoding guard and manifest checks passed; signed `v0.1.304-pre.1` published; TV hardware verification unavailable until Sunday. |
| 2027-01-01 | `a27968c` | android | `0.1.304` (305) | `0.1.305` (306) | Stack NEW RELEASE and RECENTLY ADDED badges one per line so longer freshness tags do not wrap inside the header. | Android tests passed; signed `v0.1.305-pre.1` published; TV hardware verification unavailable until Sunday. |
| 2027-01-02 | `c004a6a` | android | `0.1.305` (306) | `0.1.306` (307) | Revise Home/TV New release strip to show up to six fresh-release albums newest-first (no 14-day addition requirement) in a distinct raised card treatment. | Android tests passed; signed `v0.1.306-pre.1` published; TV hardware verification unavailable until Sunday. |
| 2027-01-02 | `fcc9ad2` | android | `0.1.306` (307) | `0.1.307` (308) | Open full sections from Home/TV headings; replace alphabet rail magnification bubble with a centered active-letter overlay and keep every letter individual. | Android tests and signed build pending; TV hardware verification unavailable until Sunday. |
| 2026-12-30 | `ce28b98` | windows | baseline | `0.1.96` (96) | Public snapshot baseline for the Windows desktop track. | Source baseline recorded; no new build produced by this record. |
| 2026-12-30 | `ce28b98` | android-wear | baseline | `0.1.0` (1) | Public snapshot baseline for the Wear development module. | Source baseline recorded; module is not yet released. |
| 2026-12-30 | `ce28b98` | linux-rpm | pending | pending | No packaged RPM exists in the public tree yet; baseline remains to be recorded from the owner's existing package. | Not applicable until the baseline is supplied. |
| 2026-12-30 | `ce28b98` | macos | planned | planned | macOS is a planned desktop target with no build or package. | Not applicable. |
