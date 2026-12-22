# 0009d — MetaHuman pipeline hardening and second character

Handoff 09d. Closes the gaps the 09c pilot reported
(`0009c-metahuman.md`, which stays the record of the pipeline and of the
glTF contract; where 09d changes the contract, that note is corrected and
the change is described here).

## Textures (step 1)

The converter now writes its PNG maps to
`assets/source/metahuman/<name>/textures/` (local, like every other texture
source) and `tools/compress_textures` turns them into
`assets/textures/character/<name>/<map>.<tier>.ktx2`: BC7 sRGB for colour,
BC5 for normals, BC7 linear for `_ORM`, full mip chains, four tiers. The
jobs are the `character_*` entries of `assets/textures/compress.ron`; a new
character is added to their `each` lists. `run.py` runs them as its
`compress` stage.

- **The `.glb` links no image any more.** Bevy's glTF loader loads every
  image a file links, whatever the material settings, so a file that
  linked PNG or one fixed KTX2 could not follow the quality tiers. Each
  material instead names its maps in its `extras`, and the engine binds
  `<map>.<tier>.ktx2` when the scene is ready (`src/debug/character.rs`
  for now). Blender's review script resolves the same names to the PNG
  sources.
- **Tiers.** Ultra is the size Unreal bakes; each tier below halves it.
  Body normal and `_ORM` 8192 / 4096 / 2048 / 1024, body colour and head
  normal and `_ORM` 4096 down to 512, head colour 2048 down to 256.
- **Two additions to `compress_textures`.** `alpha: Some((cutoff: ..))`
  keeps the source's alpha in a BC7 colour map (hair cards, lashes) and
  scales each mip so the share of texels above the material's cutoff stays
  what it is at full size; plain averaging thins strands until hair
  vanishes at distance. `data: true` stores a ready-packed linear RGB map
  (`_ORM`) as it is.
- **GPU memory, one character, 15 textures** (measured in the engine at
  1920x1080; the pilot's PNG set was 900 MiB at any tier):

  | tier | texture memory |
  | --- | --- |
  | Ultra | 300.0 MiB |
  | High | 75.0 MiB |
  | Medium | 18.8 MiB |
  | Low | 4.7 MiB |

  At Ultra the two 8192 px body maps are 85 MiB each, more than half the
  total, for a body that is mostly under clothing in play. Whether Ultra
  should stop at 4096 for the body is a stage 10 question.
- **Committed.** The KTX2 files are committed through LFS, unlike the
  project's other textures (`.gitignore` has the exception): rebuilding
  them needs Unreal and Cody's Epic account. They are 400 MB a character on disk (300 MB of it the Ultra
  tier), which is what LFS will carry for each one.

## Morphs by level of detail (step 2)

`LOD_MORPHS` in `blender/contract.py`: LOD0 keeps all 40 targets, LOD1
keeps `blink_l`, `blink_r` and `jaw_open`, LOD2 has none. Targets keep
their names; a mesh lists only the ones it has, so the engine must drive
morphs by name, not by position in the list.

- **Morph memory: 116.4 MiB, from the pilot's 149.0 MiB** (measured in
  the engine). The `.glb` went from 75 MB to 61 MB.
- **That is less of a cut than expected, because the far levels were
  never the cost.** Bevy stores 48 bytes for every vertex of every target
  (position, normal and tangent differences, padded), whether the target
  moves the vertex or not. LOD0 is where the vertices are:

  | mesh (LOD0) | vertices | memory with 40 targets |
  | --- | --- | --- |
  | Head (skin, teeth, eyes, lashes) | 32,775 | 60.0 MiB |
  | Beard | 14,622 | 26.8 MiB |
  | Moustache | 11,235 | 20.6 MiB |
  | Brows | 3,858 | 7.1 MiB |

  LOD1 with its three targets is 2.0 MiB in all.
- **What would cut it further, not done because each changes more than
  this step asks:** giving each hair mesh only the targets that move it
  (brows need five, not forty: about 6 MiB saved; beard and moustache
  move with most of the mouth targets, so little there); taking facial
  hair cards from Epic's next LOD at LOD0 (half the vertices, thinner
  beard); or loading LOD0 only for characters near the camera, which is
  where the real saving is and belongs to stage 10's character loading.
