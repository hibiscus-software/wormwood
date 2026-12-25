# Meadow plant credits

The tall seeding grass, the leafy tufts and the flowers of the open ground
are cut from one model:

- **"grass"** by Georgeous (https://sketchfab.com/intice184)
- https://sketchfab.com/3d-models/grass-674d42354f6348a7a85fc06a7f004db5
- Licence: Sketchfab Free Standard (https://sketchfab.com/licenses). **Not CC0.** Cody read the licence on 2026-12-25 and
  decided the model and what is built from it may be used in the game and
  committed to this repository (`CLAUDE.md`, Textures). That decision
  covers this one model.

The author and the link are also in every file's `asset.extras`. The
untouched download stays local as `assets/source/meadow/grass.glb`;
`python -I tools/meadow/import_meadow.py <path to grass.glb>` and
`cargo run -p compress_textures --release -- --job "meadow_*"` rebuild
everything here and under `assets/textures/meadow/` from it.

## What was changed

- The model's node transforms are applied and each piece's origin is the
  middle of its base on the ground. The second UV set (a copy of the
  first) is dropped.
- Every card of a kind in the model is the same card, turned, so one pair
  of crossed cards per kind is kept; the first card's triangles come first.
- The tall grass's 1024 maps are enlarged to 2048 to share texture arrays
  with the meadow's.
- Three maps are made from the colour, which the model does not have:
  which texels keep their own colour (petals, seed heads), an occlusion
  ramp from base to tip, and how much light comes through.

## Pieces

Sizes in metres (across, tall, across). Triangles: both cards, then the
first card alone.

| Piece | Sheet | Triangles | Vertices | Size | Kept |
| ----- | ----- | --------- | -------- | ---- | ---- |
| `leafy_grass` | `base` | 34, 17 | 38 | 1.60 x 0.78 x 1.60 | one card and its copy a quarter turn round (of 12 cards) |
| `yellow_flowers` | `base` | 24, 12 | 72 | 1.70 x 1.12 x 1.93 | the model's own cross (of 6 cards) |
| `fine_grass` | `base` | 46, 23 | 138 | 1.47 x 0.79 x 1.44 | the model's own cross (of 9 cards) |
| `white_blue_flowers` | `base` | 24, 12 | 28 | 2.38 x 1.01 x 2.10 | the model's own cross (of 12 cards) |
| `bent_grass` | `base` | 26, 13 | 78 | 2.36 x 1.40 x 1.91 | the model's own cross (of 9 cards) |
| `poppies` | `base` | 24, 12 | 28 | 1.66 x 1.07 x 1.65 | the model's own cross (of 4 cards) |
| `dry_stems` | `base` | 26, 13 | 30 | 1.16 x 0.67 x 1.16 | one card and its copy a quarter turn round (of 16 cards) |
| `seed_stems` | `base` | 18, 9 | 54 | 0.65 x 0.42 x 0.78 | the model's own cross (of 17 cards) |
| `tall_whole` | `reeds` | 58, 29 | 62 | 2.09 x 2.09 x 1.97 | the model's own cross (of 3 cards) |
| `tall_left` | `reeds` | 20, 10 | 24 | 1.05 x 2.08 x 1.14 | the model's own cross (of 3 cards) |
| `tall_right` | `reeds` | 22, 11 | 26 | 0.83 x 1.94 x 0.83 | the model's own cross (of 3 cards) |

## Maps

| Sheet | Size in the model | Texels passing the alpha cut |
| ----- | ----------------- | ---------------------------- |
| `base` | 2048 | 11.3 % |
| `reeds` | 1024 | 10.5 % |

Texture arrays, two layers (0 the meadow's sheet, 1 the tall grass's):
`meadow_colour` (BC7 sRGB with alpha, coverage kept through the mips at a
cutoff of 0.4), `meadow_normal` (BC5, OpenGL), `meadow_pack` (BC7:
R keep own colour, G occlusion, B translucency).
