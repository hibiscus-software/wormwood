# 0017 — Vegetation: inventory and plan

Stage 08, step 1. Handoff 08 names this file `0008-vegetation.md`; 0008 was
already taken by the settings menu, so it takes the next free number.

Status: **plan, waiting for Cody.** Nothing has been downloaded. The open
questions are at the end.

## How the inventory was made

Both catalogues were listed in full through their public APIs on
2026-12-21 and filtered by hand:

- Poly Haven: 522 models, 877 textures (`api.polyhaven.com/assets`).
- ambientCG: 2970 assets, of which 34 are 3D models, 61 atlases and 16 bark
  materials (`ambientcg.com/api/v2/full_json`).

Neither site labels leaves or bark with a species. Where a species is given
below without the site naming it, it is my reading of the 512 px preview
image and has to be confirmed on the full-size scan.

## Models

### Trees

| Species (handoff) | CC0 model | Verdict |
|---|---|---|
| Scots pine | Poly Haven `pine_tree_01` (3 trees, tallest 26.7 m, 17.4 M polygons, LODs, 8K), `pine_sapling_medium`, `pine_sapling_small` (2.6 m) | Usable in part. Slender pole-stage pines with whorled, sparse crowns, right for a planted stand. No mature open-grown tree (flat crown, bare orange upper trunk). Species not stated. |
| Silver birch | none | Gap |
| Pedunculate oak | none | Gap |
| Black alder | none | Gap |
| Aspen | none | Gap |
| Willow | none | Gap |

Every other tree model on Poly Haven is from the wrong continent or family
and is rejected: `fir_tree_01`, `fir_sapling*` (fir is not a Polesian
lowland tree), `tree_small_02` (Burkea africana), `jacaranda_tree`,
`island_tree_01..03`, `quiver_tree_*`, `searsia_*`, `othonna_cerarioides`.
ambientCG has no tree, shrub or plant model at all (its 34 models are food,
one stump and one stick).

### Shrubs and undergrowth

| Need | CC0 model | Verdict |
|---|---|---|
| Hazel | none | Gap |
| Birch saplings | none | Gap |
| Dry reeds | none (only reed thatch textures) | Gap |
| Tall dead weeds | none dry. `nettle_plant` (1.1 m, 8K, LODs), `weed_plant_02`, `dandelion_01`, `celandine_01` are green | Nettle is native and stays green into October: usable as living undergrowth at field edges. Dead stalks are a gap. |

`shrub_01..04` (4K only, tropical look), `fern_02`, `anthurium`, `calathea`,
`pachira` and the Namaqualand plants are rejected.

### Forest floor props (not in the species list, useful under trees)

Poly Haven, all 8K: `tree_stump_01`, `tree_stump_02`, `dead_tree_trunk`,
`dead_tree_trunk_02`, `dry_branches_medium_01`, `pine_roots`,
`root_cluster_01`, `root_cluster_02`, `single_root`, `moss_01` (4K).
ambientCG `3DTreeStump001` and `3DStick001` are 4K only and fail the 8K rule.

## Textures for generated trees

### Bark (all 8K, full PBR set)

| Species | Pick | Note |
|---|---|---|
| Scots pine | Poly Haven `pine_bark` | Red-brown plates with dark fissures: the lower trunk. Alternate `knotted_pine_bark`. No scan of the thin orange upper bark. |
| Silver birch | **none** | Neither site has white birch bark. Nearest: ambientCG `Bark007` (pale, rough) for the black-fissured base of an old tree only. |
| Pedunculate oak | ambientCG `Bark012` (tagged oak) | Alternate Poly Haven `bark_brown_02`. |
| Black alder | Poly Haven `jolcham_oak_bark_01` (8K × 16K) | Stand-in: dark, plated, mossy. No alder scan exists. |
| Aspen | ambientCG `Bark005` (young and upper trunk), Poly Haven `tree_bark_03` (old base) | `Bark005` is smooth grey-green with branch scars, a close match. |
| Willow | Poly Haven `bark_willow_02` | Alternate `bark_willow`. The only species the sites name outright. |

### Leaves (ambientCG atlases with opacity; 8K unless noted)

| Species | Pick | Note |
|---|---|---|
| Pedunculate oak | `LeafSet016` (green), `LeafSet012` (brown, 16K) | Clear Quercus robur shape. Both colours for the season hooks. |
| Silver birch | `LeafSet014` (green), `LeafSet007` (yellow) | Stand-ins: ovate, doubly serrate, closer to hornbeam and cherry. No true birch leaf. |
| Aspen | `LeafSet009` | Round, finely toothed, yellow-green. Stand-in. |
| Black alder, hazel | `LeafSet024` | Round, serrate, dull green. Stand-in for both. |
| Willow | `LeafSet022` (lanceolate, has a scattering map) | Wider than white willow. `LeafSet013` has the right narrow shape but is procedural, not a scan. |
| Scots pine | the needle and twig atlas of `pine_tree_01` | ambientCG `PineNeedles001` is dead fallen needles: litter only. |

Rejected: maples (`LeafSet010`, `021`, `027`, `028`), ivy (`017`, `029`),
lilac (`004`, `023`), `LeafSet030` (a pin-oak type, not robur), and the 4K
sets (`003`, `004`, `011`).

Only six leaf sets carry a scattering map (`022`, `023`, `025` to `030`).
For the others the translucency mask is derived from albedo and opacity in
`compress_textures`.

## Plan

### Generator: `tools/gen_trees`

A Rust tool, in the workspace like the others. Deterministic from a seed
and a species file; its output is rebuilt locally and not committed
(decision 0006).

- **Input:** `assets/models/vegetation/species/<species>.ron`: growth
  parameters (branching angles, apical dominance, taper, gravity and light
  response, crown shape by age), bark set, leaf atlas, twig layout.
- **Method:** parametric recursive branching in the Weber and Penn manner
  for the trunk and scaffold, with space colonisation filling the crown
  envelope. Trunk and main branches are tube meshes with bark UVs scaled in
  real metres and a flared root collar. Twigs carry leaf cards cut to the
  leaf outline from the atlas, not rectangles.
- **Output per variant:** near and mid meshes, trunk collider dimensions,
  and per-vertex wind data: hierarchy level (trunk, branch, twig, leaf),
  distance along each level, branch phase and stiffness. Step 5 needs this
  and no downloaded model has it.
- **Variants:** three ages (sapling, young, mature) and three or more seeds
  each per species. Hazel, birch saplings, reeds and dead weed stalks come
  from the same tool with shrub and stalk parameter sets.

### Recommendation on the pine

Generate the pine too, and use `pine_tree_01` for its needle atlas and as
shape reference only. Reasons: the model has no wind hierarchy, 17 M
polygons need decimating into our own LOD chain anyway, the mature form is
missing, and one pipeline for all six species keeps wind, LOD, wetness and
season hooks uniform.

### Impostors: `tools/bake_impostors`

Octahedral impostors per variant (albedo, normal, depth, translucency),
baked by a headless run of the game's own renderer so they match the
meshes. Details in step 3, along with the Bevy 0.20 meshlet evaluation
(`bevy_pbr` `meshlet` feature) and `VisibilityRange` for dithered
crossfades.

### Fetching

`fetch_textures` currently takes texture maps only. It needs two additions:
ambientCG atlas maps (opacity, scattering) and Poly Haven model files
(glTF) for the props. New manifest entries go under `vegetation`.

Rough download size for the picks above: about 4.5 GB for the eight
ambientCG sets at their largest PNG size. The six Poly Haven bark sets and
the props were not sized.

## Open questions for Cody

1. **Birch bark.** No CC0 scan of white birch bark exists on either site,
   and birch is the signature tree of the region. Options: (a) Cody
   photographs birch bark and it enters as his own work; (b) a procedural
   birch bark texture made by a tool, as an exception like 0007; (c) accept
   `Bark007`, which will not read as birch. I recommend (a) if possible,
   otherwise (b).
2. **Leaf stand-ins.** Birch, aspen, alder, hazel and willow leaves are
   near shapes, not the species. At arm's length a botanist would notice.
   Accept, or treat like question 1?
3. **Pine.** Generate (recommended) or adapt the Poly Haven model?
4. **Props.** Add the Poly Haven stumps, logs, roots and nettle? They are
   outside the species list.
5. **Download.** Approval to add the picks to `manifest.ron` and for Cody
   to run `fetch_textures`.
