# 0044 — Meadow plants and flowers (handoff M4)

## The source

One Sketchfab model, "grass" by Georgeous, Free Standard licence: not
CC0. Cody decided on 2026-12-25 that it may be used and committed through
LFS (the exception is in `CLAUDE.md`, and covers this model only). Author
and link are in `assets/models/meadow/CREDITS.md` and in every file's
`asset.extras`. Only `grass.glb` was taken. Whether the FBX download has
larger maps was not checked: it is not on this machine.

`tools/meadow/import_meadow.py` cuts the model into eleven pieces (glTF
without linked images) and writes the sheets `compress_textures` turns
into three two-layer KTX2 stacks per tier (colour with alpha, normal, and
a pack of petal mask, occlusion and translucency). The reed sheet is
smaller in the model and is scaled up to the other's size. Roughness is a
constant 0.8.

## The tuft layer (`world::grass::tufts`)

- Nothing is stored per tuft. Three classes (tall seeding grass, flowers,
  leafy), each its own R2 slot sequence in 16 m patches; the vertex shader
  places a slot, and `recipe.rs` mirrors it for the tests.
- Where each class stands is a 2 m texture made at load from land use,
  the ground map's cover and a drift noise, with 2 m kept clear of water
  and tarmac. No ground texture layer was added.
- Flowers stand in groups: 3 m cells, 28 % of which hold one kind.
- Season: bloom by day of the year. In mid-October about 8 % of the
  flower slots bloom, white and blue only; the rest show as dry stems.
- One material, cut-out with a dithered fade. There is no alpha to
  coverage: the camera runs without MSAA.
- The main pass's depth is biased to meet the prepass's. Bevy labels the
  cut-out pipeline `opaque_mesh_pipeline`; with the bias on the wrong
  label, swaying cards flickered black and showed pale cut-outs against
  the water.

## The budget

High may spend 250,000 triangles; the test counts the worst view on the
slice at 236,000. To get there (the first count was 943,000):

- every class thins with distance, from 20 % of its range down to 25 %
  (tall), 40 % (flowers) and 60 % (leafy) of its stand at the end;
- one card of the two past 15 %, 30 % and 50 % of the range, and the
  whole reed gives way to one of its halves there;
- densities at the thickest, per m² (tall, flowers in a group, leafy):
  Low 0.08, 0.15, 0.1; Medium 0.13, 0.22, 0.15; High 0.18, 0.3, 0.2;
  Ultra 0.26, 0.45, 0.3. Ranges on High are the handoff's 160, 70, 45 m.

## The reed

Cody asked for the old flat-coloured reed (the plants' `common_reed`) to
give way to the tall grass of this pack. The tuft field's fourth channel
marks the reed beds by the plants' own rules (ground as wet as reed
wants, and the shallows under 0.4 m within 3 m of a bank). There the
tall class stands at its full share, 1.8 times as large (1.9 to 2.8 m),
on bare mud and in the water too. The plants' plan still holds its reed,
for what else asks where reed grows (the sound of the wind in it), but
none of it is drawn.

## The ground under the drifts

The drift noise lives with the ground (`terrain::ground::Drifts`), and
the ground map's dead share leans 70 % of the way to 0.9 under a drift
(by half as much in a wet meadow, 0.6 on a bank). That one number tints
the canopy and the blades, so both go pale and tawny where the tall
grass stands: 0.78 inside the meadow's drifts against 0.50 between. The
ground cache's version went to 8. No texture layer was added.

## Wind

The classes stand stiffer than a blade (1.6, 1.3 and 1.0 times): seeding
stems lean about a quarter of their height in a 6 m/s breeze. At first
the tall class was the softest and lay nearly flat in that wind.

## Frame cost

GPU time at 1920x1080, standing in a drift (the view the triangle test
finds worst), 6 m/s wind, one run each with and without the tufts; runs
differ by about 0.15 ms on their own.

| Tier | With | Without | Tufts |
| --- | --- | --- | --- |
| Low | 2.30 ms | 2.27 ms | under the noise |
| Medium | 3.83 ms | 3.97 ms | under the noise |
| High | 7.37 ms | 6.90 ms | about 0.5 ms |
| Ultra | 10.47 ms | 10.01 ms | about 0.5 ms |

High is inside the handoff's 0.8 ms.

## Sharpness

The sheets are 2048 px on High and Ultra, the size the model ships. A
piece takes about a quarter of a sheet's width and stands 0.5 to 1.3 m
(reed to 2.8 m), so a texel is 2 to 5 mm on the tufts and about 1 cm on
the reed: sharp from a few metres, soft with the eye inside a metre, the
reed soonest. Larger maps would have to come from the FBX download.

## For Cody to look at in game

- Tufts in wind: no black flicker, no pale cut-outs against the river.
- Whether the tall grass is too large or too pale beside the blades.
- Drifts read as drifts from 100 m, and do not pop where they thin.
- Flowers: few, white and blue, in groups; dry stems elsewhere.
