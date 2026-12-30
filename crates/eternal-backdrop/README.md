# eternal-backdrop

Offline baker and desktop CPU reference for Eternal's backdrop materials.

This crate is the first off-device slice of the backdrop pipeline. It does not
depend on Slint, the sync host or a GPU.

## Material package

A package directory contains:

- `manifest.json`
- `atlas.png` (RG8: R = fracture, G = frost)

Manifest fields:

- `id`, `version`, `kind`, `quality`
- `frame_count`, `loop_seconds`
- `columns`, `rows`, `frame_width`, `frame_height`
- `variant_count`
- `atlas_file`, `seam_hash`

Frames are laid out row-major in the atlas. The runtime samples frame `i`,
frame `(i + 1) % frame_count`, and interpolates.

## Bake a frost material

```
cargo run -p eternal-backdrop --bin backdrop-bake -- --out target/backdrop
```

Options: `--frames`, `--width`, `--height`, `--loop`, `--columns`, `--seed`.

The default is 12 frames at 384x216, a 30-second loop, 4 columns.

The baker uses a periodic phase (`2*pi*phase`) for every time-dependent term,
so the loop closes. Frames are baked at `0 .. frames-1`; no duplicate final
frame. The test suite checks that the wrap delta is no worse than the adjacent
frame delta.

## Render a reference frame

```
cargo run -p eternal-backdrop --bin backdrop-frame -- \
  --material target/backdrop/frost-low \
  --time 6 --width 640 --height 360 --out target/backdrop/preview.png
```

The demo palette is deterministic from `--seed`. A real client passes the
artwork palette.

## Render a lava frame

```
cargo run -p eternal-backdrop --bin backdrop-lava --   --time 3 --width 960 --height 540 --out target/backdrop/lava.png
```

Add `--legacy` for the current falloff with no detail layer. The default is the
updated look: a tighter falloff plus a broad, presence-weighted filament layer.

## Layers

- Base field: continuous runtime evaluation, palette-driven. Never loops.
- Structure: baked atlas, seamless loop, palette-independent.
- Light: runtime travelling illumination, palette temperature, glints.

Track changes update the palette and temperature only. The structure loop phase
and base field clock continue.

## Status

This is a reference implementation and a visual iteration tool, not yet wired
into the desktop UI, phone or TV. The first preview reads as a cold crystalline
field and is still being tuned toward frost rather than caustics.
