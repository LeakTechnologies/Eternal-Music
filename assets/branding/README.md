# Eternal branding assets

The **transparent chevron is the primary logo**. Use it for general branding and
interface placements where the surrounding surface supplies suitable contrast.
Use the owner-authored background version when a self-contained canvas is needed,
such as application launchers and the README shown on light/dark GitHub themes.

## Stable sources

| Source | Role |
|---|---|
| `eternal-base-source.svg` | Primary chevron, transparent outside the mark |
| `eternal-base-source-dark.svg` | Primary chevron recoloured for dark surfaces; retained as a static source/fallback |
| `eternal-mark-square.svg` | Chevron on the owner's diagonal teal-and-white background |

Both are authored on a 1080 × 1080 viewBox. The background version was supplied
on 2026-10-23 as `eternal-base-source-revised.svg`; it now has the stable name
above, including a stable SVG title. The square source was revised on 2026-11-12:
the upper chevron accent was removed and the background diagonal was adjusted.
The transparent source now carries the same chevron without the background.
The About window draws those three chevron paths directly: the structure follows
`Tokens.ink`, the lower chevron follows `Tokens.accent`, and the owner-authored
white highlight is retained. It does not choose a precoloured light/dark asset.
Future revisions replace the appropriate source; Git history records versions.
Do not add revised/final/version suffixes.

## Generated assets

| Folder | Use |
|---|---|
| `marks/` | Primary transparent PNGs and ICO, for most logo placements |
| `icons/` | Background PNGs and ICO, for launchers and surfaces needing a canvas |

Both sets include 16, 24, 32, 48, 64, 128, 256, 512 and 1024 px PNGs. The ICO
contains seven sizes, 16 through 256; larger images remain standalone PNGs.
Documentation uses PNG for GitHub mobile compatibility. The Android launcher
bitmaps are downsampled from `icons/eternal-1024.png` to the platform densities;
`drawable/eternal_mark.png` is `marks/eternal-256.png`.

![Transparent primary logo](marks/eternal-256.png)
![Background application icon](icons/eternal-256.png)

The desktop window/taskbar uses the transparent `marks/eternal-256.png`; the executable resource
uses `icons/eternal.ico`. The README also uses the background set so the black
chevron remains visible on a dark page. These are explicit background-use cases,
not a change to which logo is primary.

## Regenerating

The existing standalone Rust generator uses resvg and tiny-skia. From the
repository root:

```powershell
cargo run --locked --manifest-path tools/icon-gen/Cargo.toml -- assets/branding/eternal-base-source.svg assets/branding/marks
cargo run --locked --manifest-path tools/icon-gen/Cargo.toml -- assets/branding/eternal-mark-square.svg assets/branding/icons
```

Add `--offline` before `--manifest-path` when using cached dependencies. Do not
hand-edit generated PNG/ICO files. Rebuild the application after changing icons;
the running executable embeds its assets at build time. Explorer may retain an
older icon by executable path, so its display is separate from asset generation
and verification of the rebuilt executable's resources.

## Explorer cache verification (2026-10-25)

The rebuilt executable and an identical fresh-filename copy had the same SHA-256,
but Explorer showed the prototype icon only at the original executable path.
This demonstrated a stale Shell cache rather than a different embedded resource.
Folder refresh, item/image notifications and cache invalidation did not update
the open Explorer process. After the owner-approved Explorer restart, the original
`target/debug/eternal-app.exe` visibly showed the current background logo.
Eternal remained running; no branding source or executable bytes were changed.
The temporary comparison copy was removed. New icon-cache problems should be
checked against a fresh-path copy before regenerating or replacing valid assets.
