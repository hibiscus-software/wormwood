# 0035 — The new male character (handoff 11b)

`char_male_01` replaces `pilot_male` as the male body. It is brought in by
`tools/character_import` (headless Blender 4.4, deterministic) from four
files Cody delivers, kept untouched and local under
`assets/source/characters/char_male_01/`:

| File | Used for |
|---|---|
| `CHAR_MALE_01.glb` (the look file) | all geometry, maps, morph targets, hair cards |
| `CHAR_MALE_01_Fit_Reference.glb` | joint offsets and skin weights |
| `CHAR_MALE_01_R4_EarFit_Motion.glb` | the R4 sweater, trousers and boots |
| `CHAR_MALE_01_R4_EarFit_Studio.glb` | read only to check it against the others |

The converted files are under `assets/models/characters/` and
`assets/textures/characters/` (note the plural: the MetaHuman bodies stay in
`character/`). Not used, and in no runtime file: the cargo jeans, the
hoodie, the beard and moustache meshes.

```
python tools/character_import/run.py convert  --character char_male_01
python tools/character_import/run.py compress --character char_male_01
python tools/character_import/run.py preview  --character char_male_01 --out <folder>
python tools/character_import/review.py <body or garment .near.glb> ...
```

## Skeleton and skin

- The fit reference has 342 joints. The runtime skeleton is the 101
  contract joints: the reference's joint offsets with the contract's rest
  rotations, so the existing clips play unchanged. 243 helper joints are
  folded into their contract parents; no vertex needed more than four
  influences before or after.
- The fit reference rests in another pose than the contract (upper arms
  differ by 57°, forearms 36°), so the geometry is the look file's, whose
  joints match the built skeleton to 0.01 mm, and only the weights come
  from the reference. Skinning the reference into the look pose lands
  within 0.06 mm median, 17.8 mm at the 99th percentile (arms), 34.5 mm at
  worst.
- Vertex order: the look file and the fit reference match (70,241
  vertices, same triangles, same UVs).
- Deformation after the fold, all clips, eight poses each
  (`review.py`; share of triangle-poses that lose more than half their
  area): shoulder 3.4 % (old male 4.3 %), elbow 3.2 % (2.5 %), wrist 0.4 %
  (0.1 %), hip 5.0 % (5.0 %), knee 7.8 % (7.6 %).

## Face

The files carry the 51 ARKit targets (no `mouthClose`, no tongue but
`tongueOut`). The engine's names are made from them by the `arkit` morph
map in `assets/data/characters.ron`. Three visemes are near misses:
`viseme_mbp` (lips pressed and rolled, not closed), `viseme_fv` (lower lip
rolled in, not bitten), `viseme_dd` (no tongue to raise).

## Maps

- The skin, eye and teeth normal maps are green-down, with tangents as
  `Mesh::compute_tangents` makes them; they are used as delivered.
- The garments' source maps are green-up. They are baked in Blender and
  their green turned over on the way out, so the whole character is one
  convention.
- The garments' vertex colours (shading) are baked into the base colour.
  The boots' `_OCCLUSION` and `_STRAIN` attributes are not used.
- The hair cards' anisotropy map is not carried.

## Clothes

The R4 set is three worn items: `r4_sweater` (top), `r4_trousers` (legs),
`r4_boots` (feet). It replaces the 09d test garment on the male; the
female keeps `underlayer`.

- The body in the worn files is not the look body: several joints sit up
  to 16.8 mm elsewhere, the belly is pressed in by up to 35 mm under the
  sweater, and 26,000 body triangles are cut away. The garments keep
  their designed shape and are moved only by those joint shifts; the look
  body is kept whole.
- Weights go from the 52 Mixamo joints to the contract joints: each
  Mixamo joint's weight is shared among the contract joints at its place
  by the body skin's weights nearby.
- Each garment is reduced to its shell: pieces of cloth lying on other
  cloth (pocket flaps, belt loops, patches, laces, eyelets, the boots'
  welts and tread) are baked into the shell's maps and no longer
  modelled. The trousers' pocket bags are left out. The shell is
  unwrapped afresh and base colour, normal and ORM are baked from the
  full source (Cycles, 4096² for sweater and trousers, 2048² for the
  boots; about 0.4 mm a texel).
- Skin a garment covers goes to nodes of its own (`<Part>_under_<slot>`),
  which the garment's entry lists in `hides`; the engine hides them while
  it is worn (`character::wearables`). The briefs are hidden under the
  trousers.

| | source | LOD0 | LOD1 | LOD2 |
|---|---|---|---|---|
| sweater | 95,800 | 8,996 | 2,800 | 750 |
| trousers | 240,380 (without pocket bags) | 9,998 | 3,000 | 800 |
| boots | 113,280 | 5,999 | 1,800 | 530 |
| all three | 449,460 | 24,993 | 7,600 | 2,080 |
| stage 10 budget | | 25,258 | 7,632 | 2,082 |

## Hair

The look file's `Baked hair cards` (32,402 triangles), not the worn
file's `R4 Hair` strands (196,643): 31,138 / 11,108 / 3,524 triangles
against a budget of 31,488 / 11,342 / 3,694. Lower levels leave out whole
cards. The cards are blended in the source and cut out here (alpha cutoff
0.3), as the engine's other hair is, since a head of blended cards has no
sure drawing order. It hangs on the head joint and is on the own-head
layer like the rest of the head. `wearables::Bald` on a character takes it
off (the hair row of the F5 panel).

Hair is on by default. That default waits for Cody's word.

## Clips

`tools/retarget_animation` now takes the new male as its reference body
(leg 0.8548 m, was 0.8411 m). Rest orientations are the contract's on
both bodies, so one clip set still serves both; the female's ground
contact is within 2.2 cm of the reference on every clip (was 2.7 cm).
Run against the old male, the tool reproduced the committed set byte for
byte before the change.

## Measurements

| | new male | old male | female |
|---|---|---|---|
| height | 1.805 m | 1.803 m | 1.640 m |
| eyes, up / forward | 1.692 / 0.100 m | 1.688 / 0.103 m | 1.542 / 0.075 m |
| neck pivot | 1.521 m | 1.512 m | 1.392 m |
| shoulder joints apart | 0.402 m | 0.378 m | 0.251 m |
| hips | 0.939 m | 0.927 m | 0.887 m |
| knees | 0.496 m | 0.495 m | 0.453 m |
| leg | 0.855 m | 0.841 m | 0.817 m |

The capsule's radius is shared (0.350 m, `movement.ron`); its height and
the eye point are measured, so nothing else changed.

## Sizes

Compressed maps on disk, per tier (the old male's folder includes his
hair, beard and garment maps):

| tier | new male | old male |
|---|---|---|
| low | 4.8 MB | 4.8 MB |
| medium | 19.2 MB | 19.0 MB |
| high | 76.9 MB | 76.0 MB |
| ultra | 290.8 MB | 304.1 MB |

Models: 47.5 MB (new, with clothes and hair) against 59.2 MB (old).
Memory in the running game was not measured.

## The old male

Removed after Cody saw the pictures in `docs/screenshots/11b/` (offline
renders of the converted files in their rest pose, not the engine):

- `assets/models/character/pilot_male/` (14 files, 59.2 MB) and
  `assets/textures/character/pilot_male/` (60 files, 403.9 MB);
- his body, garment fit and character entries in `characters.ron`, his
  pack fits in `backpacks.ron`, his jobs in `compress.ron` (the beard and
  moustache jobs were his alone);
- the `pilot_male` and `test_male_tone` presets, his manifest entry, and
  the `colour` check of `tools/metahuman/run.py` with its script, which
  compared those two.

The maps every MetaHuman character shares (teeth, eye normal) are now
compressed from `pilot_female`'s sources, which are byte for byte the
same. `test_male_garment` stays: it is a test preset, not shipped, and
the garment check pairs it with the female one. The `topology` check
needs two game characters and no longer has them.

History is untouched: no rewrite, no LFS prune. The decision notes and
screenshots of the old male stay.
