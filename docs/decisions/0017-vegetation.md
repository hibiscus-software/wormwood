# 0017 — Vegetation: inventory and plan

Stage 08, step 1. Handoff 08 names this file `0008-vegetation.md`; 0008 was
already taken by the settings menu, so it takes the next free number.

Status: **decided** (see "Cody's answers" at the end). The picks are in
`assets/textures/manifest.ron`; nothing is downloaded until Cody runs
`fetch_textures`.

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

## The generator as built

`cargo run -p gen_trees --release` reads every species file and writes
`assets/models/vegetation/<species>/<species>_<age>_<n>.glb` (ignored by
git, like the textures). `-- --preview <dir>` writes side views as PNG
instead, for judging habit without starting the game.

- **Species files** (`assets/models/vegetation/species/*.ron`, committed):
  the six trees, hazel, common reed and a tall dead weed. Each has its ages
  (sapling, young, mature; three variants each), trunk, up to three branch
  orders and a leaf block. Metres and degrees throughout.
- **Growth** is Weber and Penn's recursive scheme only. The space
  colonisation pass planned above was not needed to get the habits apart
  and is left out.
- **File:** binary glTF with a `near` and a `mid` node, each a bark and a
  leaf primitive. Custom vertex attributes carry the wind data: `_WIND`
  (height on the tree, distance along the limb, flutter weight, limb
  phase), `_PIVOT` (where the limb leaves the trunk, limb stiffness) and
  `_LEAF` (the blade's base, the leaf's rank). The scene `extras` hold the
  height, trunk radius and crown bounds for placement and colliders.
- **Leaf rank** is a random order from 0 to 1. Dropping the ranks above a
  share thins the crown evenly, which is what the mid mesh does (35 %, with
  larger blades) and what leaf fall will use in step 8.
- **Leaves** are cards: eight triangles folded along the midrib near, one
  quad at mid range. For the broadleaf trees a card is not one leaf but a
  twig spray of 8 to 14 (`leaves.spray`), 28 to 40 cm long; see "Leaf
  atlases" below. Single leaves, tried first, left the crowns bare: a
  mature birch carries some 200 thousand leaves and the mesh could afford
  26 thousand.
- **Bark** UVs use the scan's real size (`bark_size`, metres): whole
  repeats round the trunk, the same scale along it. The sizes of the
  ambientCG and cgbookcase scans are not published and are estimates.
- **Crown shade:** the generator bins the leaf area into a 0.5 m grid and
  marches rays to the upper sky through it (`canopy.rs`). The share of sky
  light that gets through is stored in the vertex colour (red), with a
  random number per card (green). The game dims ambient light by it, so
  the inside and underside of a crown are darker than its top.
- **Size**, mature trees, near mesh: 150 to 330 thousand triangles and 12
  to 29 thousand cards; mid mesh about a tenth of that.
- **Deterministic:** the seed is a hash of species, age and variant, and
  the generator has its own random source, so the same files give the same
  bytes everywhere. Tested.

## Leaf atlases (`tools/compress_textures`, `leaves` jobs)

The leaf scans hold five to nine leaves lying any way up. A `leaves` job
finds each leaf as an island of the scan's opacity map, stands it upright
on its midrib and, with `reoutline`, stretches every row across the blade
so that the scan's smoothed edge lands on the species' outline
(`leaves.profile` in the species file). Veins, surface and the teeth of
the margin stay the scan's; the outline becomes the species'. This is the
re-outlining promised below, and it lives in the texture tool, not in
`gen_trees`, because it works on the full-size scans.

With a `spray` in the species file, each atlas cell is then composed as a
twig: a stem, the leaves set alternately along it on their stalks (turned,
scaled, shaded and tilted a little apart, normals turned with them), one
at the tip. Albedo, normal and pack are built by the same code from the
same random twig, so they line up. The encoder has no alpha, so opacity is
the pack's blue channel.

| Species | Scan | Reshaped | Card |
| --- | --- | --- | --- |
| Silver birch | LeafSet007 (yellow; LeafSet014 green is built too) | yes | 28 cm, 11 leaves |
| Pedunculate oak | LeafSet016 (LeafSet012 brown is built too) | no | 36 cm, 8 leaves |
| Aspen | LeafSet009 | yes | 30 cm, 9 leaves |
| Black alder, hazel | LeafSet024 | yes | 34 and 38 cm, 8 leaves |
| White willow | LeafSet022 | yes | 40 cm, 14 leaves |
| Scots pine | `pine_tree_01` twig atlas, two sprays as scanned | no | 20 cm |

Reed and dead weed have no scan yet and are drawn in flat straw and brown.

## In the game so far (`world::vegetation`)

- The models load through Bevy's glTF loader. The custom attributes have
  to be registered as `WIND`, `PIVOT` and `LEAF`: Bevy 0.20's docs ask for
  the underscore, but gltf-json 1.4.1 strips it before the lookup.
- `species/` reads the same species files as the generator and maps the
  bark and leaf names to texture sets, with a colour multiplier each
  (`sets.rs`). For mid-October birch wears the yellow set; per-leaf
  seasonal mixing is step 8.
- `render/` has one `PlantMaterial` for bark and leaves
  (`assets/shaders/vegetation/plant.wesl`), lit by Bevy's PBR functions.
  Leaves are cut by the pack's opacity (raised with the mip level so far
  crowns keep their cover), shaded per side, and pass a share of the light
  on their far side through (Bevy's diffuse transmission). The tangent
  frame comes from screen-space derivatives, so the vertex tangents are
  not relied on.
- A temporary sample row north of the spawn point stands in for placement.

Open after step 2: the oak's trunk still runs to the top where it should
break up into limbs; the reed has no plume; reed and weed have no scans;
the bark sizes are estimates.

## Levels of detail (`render::lod`, `render::impostor`, `tools/bake_impostors`)

Three levels per plant, each a child entity with a Bevy `VisibilityRange`:
the full mesh (`near` in the glb), the reduced mesh (`mid`) and an
impostor. Neighbouring ranges overlap over the last 15 % of the nearer
one, and both shaders call `visibility_range_dither` in the main pass and
the prepass, so one level thins out in a dither pattern while the next
fills in. TAA hides the pattern. Nothing pops.

| Tier | Full mesh to | Reduced mesh to |
| --- | --- | --- |
| Low | 7 m | 30 m |
| Medium | 9 m | 40 m |
| High | 12 m | 50 m |
| Ultra | 20 m | 90 m |

The distances are `tree_near` and `tree_mesh` in `QualityBudget`, scaled
by the plant's own scale, and follow the grass tier (step 9 shortened
them to these values and did not add a setting of its own; see Budgets). Impostors run to 4 km, past what the haze lets
through. A plant without an impostor keeps its reduced mesh to 60 times
its height.

**Impostors.** `bake_impostors` is a small software rasteriser, so the
bake needs no GPU and gives the same files on every machine. For each
plant it draws the `near` mesh orthographically from 8 directions round
the trunk (45 degrees apart, 512 px frames, 3x3 supersampled, 4 columns by
2 rows) and writes albedo, normal (in each view's own right/up/towards-
viewer axes), and a pack of sky visibility, leaf share and opacity to
`assets/source/vegetation/impostors/`. It reads the bark and leaf maps
from plain PNG copies that `compress_textures` writes beside its KTX2
output (`plain:` in `compress.ron`), so the baker does not need a KTX2
decoder. `compress.ron` then turns the bakes into KTX2 with one job
template per map (`each:` expands it per plant). The frame of every plant
goes into `assets/models/vegetation/impostors.ron`, which is generated and
not committed, like the textures.

In the game one quad per plant turns about the trunk to face the camera
(or the light, in the shadow passes), blends the two nearest views by
angle, rebuilds the world normal from the view's axes and is lit like the
mesh: same PBR path, same diffuse transmission, same sky occlusion, the
species' leaf and bark colours applied by the leaf share. Eight views
proved enough because the crowns are irregular and the card is never seen
closer than 50 m.

Not done: the impostors are upright cards, so from far above (not a view
the player has) they thin out. Views from above would fix that if a
flying camera ever needs it.

**Instancing.** Every level of every plant of one kind shares one mesh
and one material, so Bevy's automatic batching draws them instanced. No
instancing code of our own.

**Virtual geometry (Bevy 0.20 meshlets) was evaluated and rejected** for
trees. Read from the 0.20 source: meshlet materials must be opaque (no
alpha mask, no transmission), may not use derivatives in the fragment
shader, need Vulkan or Metal and do not work with MSAA. Leaves are alpha-
cut cards with transmission and a derivative tangent frame, which is every
one of those. It could carry the bark alone, but trunks are a few thousand
triangles and gain nothing.

**Surfaces file.** `assets/models/vegetation/surfaces.ron` now holds what
each bark and leaf set is made of (texture prefix, colour, roughness,
translucency), read by the game and, for the texture names, by the baker.
It was a table in `species/sets.rs`.

Measured on the 12-plant sample row at Ultra, 1600x900: all meshes at
100 m 50 FPS (19.9 ms, GPU 10.4 ms); all impostors at 360 m 138 FPS
(7.2 ms, GPU 6.7 ms). Most of the difference is grass in view, so real
numbers wait for placement and step 9.

## Placement (`world::vegetation::placement`)

Everything follows from one seed (`VEGETATION_SEED`), the heightmap and
the ground map; the same seed gives the same plants (tested). The picture
is Polesia after the farms were left:

- **Forest** closes the north and west of the map, its edge wandering by
  tens of metres. Stands about 70 m across lean to pine or to birch, aspen
  comes in groups, oak is scattered, alder takes over where the ground is
  damp. About 350 trees a hectare, a third to a half of them young.
- **The edge walks out** over the old field: birch and pine saplings and
  young trees for 30 m, thinning with distance.
- **Shelterbelts** (two): straight double rows 3.6 m apart, planted in
  42 m blocks of birch, oak or aspen, with one tree in six missing.
- **Copses** (five with this seed): birch with aspen, old oaks over hazel,
  or a pine clump; mature in the middle, young at the rim.
- **Wet ground**: alder where a carr has grown, willow at the fringes,
  reed beds in the wettest spots. The ground map's wetness rarely passes
  0.5, so "damp" starts at 0.26 and reed at 0.36.
- **Lone trees** in the open, none within 24 m of another tree.
- **Understory and weeds**: hazel and saplings under broadleaves, tall
  dead weeds in patches of the field, along the belts and at the forest's
  edge.

With this seed: 6,403 plants, 2,500 of them trees (pine 1,056, birch
1,330, oak 309, aspen 278, alder 107, willow 30), 414 hazel, 96 reed,
2,783 weeds.

Each stand is scattered over a jittered grid (one hashed candidate per
cell, kept with the density's chance), big plants first; a plant is
dropped if it would stand in another's space (0.42 of the crown radius
each), on a path, within 15 m of the spawn point or off the map.

**Grass under the crowns.** After planning, `GroundMap::shade` lowers the
coverage channel under every crown wider than 0.9 m (pine takes 55 % of
the cover, birch and aspen 70 %, others 85 %), and the map texture is
replaced. The ground and the grass both read that map, so the grass thins
and soil shows with no new code in either. A leaf-litter ground set would
look better than bare soil under broadleaves; that is an open item (it
needs a texture download).

**Trunks.** Trees with a trunk of 5 cm or more get `RigidBody::Static`
and a child cylinder collider 4 m tall on the terrain layer (tested with a
ray). Saplings, shrubs and weeds do not stop the player.

Cost so far (Ultra, 1600x900, looking at the forest from the spawn point):
39 FPS, 25.9 ms a frame with the GPU at 12.8 ms, so the frame is bound by
the CPU: 6,403 plants are about 33,000 entities. Step 9 deals with that.

## Wind (`world::vegetation::wind`, `shaders/vegetation/wind.wesl`)

Plants move in the vertex shader, from the one wind field of stage 05
(`world::wind`): the gust texture is read at the plant's foot with the same
offset the grass and the sound use, so a gust front crosses the field, then
the trees in it. The speed is raised with the crown's height (a log
profile; the field is given at 2 m).

Three motions with their own onsets, so a rising wind shows first in the
leaves, then in the branches, then in the crowns:

| Motion | Driven by | Onset |
| --- | --- | --- |
| Flutter of leaves and thin twigs | flutter weight per vertex, phase per leaf | 0.3 m/s; a slow sway that gives way to a fast tremble from 2.5 m/s |
| Limbs swinging about their pivots | angle grows with speed squared, less for stiff limbs, own frequency and phase per limb | visible from about 4 m/s |
| Trunk lean and sway | tip deflection 0.00025 v^2 of the height, levelling off at 10 % | visible from about 8 m/s; reeds and weeds bend up to 16 times as far |

Frequencies are fixed per plant and per limb (from hashes) and the
amplitudes are what change with the speed, so no phase ever jumps when the
wind changes. The prepass runs the same motion with last frame's wind for
the motion vectors (TAA), and the shadow passes move with the main pass.
Impostors lean and sway with the trunk term only, from the same function,
so a tree does not straighten up when it hands over to its card.

The wind and the water on the surfaces reach the shaders in one 64-byte
storage buffer shared by every plant material and rewritten each frame.

## Weather response (`shaders/vegetation/water.wesl`, `render::lod`)

Plants read the same `SurfaceWater` the ground, the grass and the props
shade with (soak, film, rain), from the per-frame buffer of the wind.

- **Wet bark.** Soaked bark loses half its albedo and the film on it cuts
  its roughness to 0.6 of dry. Rain is driven by the wind, so the windward
  side of a trunk and the upper faces of limbs are wettest and the lee side
  holds 55 % as much. Bark stays dark while the ground is soaked (0.6 of
  the soak, as on the props' timber) after the film has dried.
- **Leaf sheen.** Leaves are waxed: they darken by 12 % at most, but their
  roughness falls to 0.32 under a full film, so a wet crown glints under
  the sky. (0.22 was tried first and read as frost under overcast light.)
- **Rain cover.** The leaves of every plant 4 m or taller carry
  `RainCover`, so stage 06's top-down cover map holds the crowns and rain
  streaks and splashes stop under them. The leaves are drawn into the map
  cut to their outlines, so a crown that has dropped its leaves shelters
  nothing. Checked under an oak with the cover on and off. The map looks
  straight down, as built in stage 06: wind-driven rain coming in under the
  edge of a canopy is not modelled.
- **Lightning.** The flash is a shadow-casting spot light and a lift of the
  ambient light (stage 07); the plant shaders light through Bevy's PBR
  functions, so crowns flash and trunks throw the flash's shadows with no
  code of their own. Checked at night with a ground strike 400 m off.
- Impostors take the same darkening and sheen, by how much of each pixel
  is leaf.

Not done: the ground under a crown gets as wet as the open field, and
drips from the leaves after rain are not drawn.

**A fault found here.** The leaf atlases' Low, Medium and High tiers had
heights such as 1021, which is not a whole number of BC7 blocks; the GPU
refuses those and the game quit at any tier but Ultra. `compress_textures`
now rounds every tier to whole blocks (`job::tier_size`, tested) and the
54 files were rebuilt.

## Impostor look and the fade (after Cody's screenshots, 2026-12-21)

Cody's first in-game screenshots (Medium) showed the far birches as pale,
flat blobs and a dot screen on every tree in a hand-over band.

- Impostor textures no longer follow the texture tier one to one. A view
  is a sixteenth of the texture (64 x 128 pixels at Medium), fewer pixels
  than the tree covers on screen where the card takes over. Low now loads
  the `high` files (79 MB for all plants) and every other tier `ultra`
  (313 MB).
- A card has no leaves to shadow each other, so in sun it was evenly lit.
  The baked sky share now also darkens the inside of the crown in direct
  light (`CROWN_SHADE` in `impostor.wesl`).
- The fade between levels is our own (`fade.wesl`): Bevy's 4 x 4 pattern,
  started at a different pixel each frame so temporal anti-aliasing adds
  it up to a blend. With TAA off, and in shadow maps, it stays fixed.

Still open: far crowns are fuller than the meshes (the coverage gain per
mip that keeps thin leaves from vanishing).

## Limb sway (after Cody's note, 2026-12-21)

Cody: large limbs moved far too much, even for heavy wind. A limb turned
about the trunk as a stiff arm, at about 1 Hz, so a 6 m limb's tip went a
metre to and fro in a gale. Now a limb bends as a beam held at the trunk
(nothing at its base, most at its tip), leans downwind more than it
swings, swings at 0.3 to 0.7 Hz, and its bend is about a third of what it
was (`LIMB_SWING`, `LIMB_LIMIT` in `wind.wesl`). Leaves and twigs flutter
as before.

## Foliage audio

Inventory (audio rule: real recordings first). No Sonniss bundle is on
this machine and no CC0 Freesound recordings were fetched, so the set is
Cody's ElevenLabs takes already prepared in stage 5 (`manifest.ron`,
`CREDITS.md`, marked AI-generated): F01 and F02 birch and aspen (breeze,
strong wind), F03 and F04 pines, F05 oak, F07 reeds and dead weeds, F08
trunk creak (8 takes), F09 branches knocking (6 takes), R09 rain on
leaves. F06 and F10 belong to stage 9. If Cody supplies a bundle with
real leaf and pine recordings, they replace these by ID.

How they are used (`src/audio/weather/foliage/`):

- Four voices: broadleaf (birch, aspen, alder, willow, hazel), pine, oak,
  herbs (reeds, weeds). Alder, willow and hazel have no recording of
  their own and share the birch and aspen loops.
- The plants in earshot (80 m for trees, 25 m for herbs) are added up
  every 0.15 s from the placement list, each by its crown area over the
  square of its distance. The sum sets the level through `1 - exp(-3 s)`,
  so one tree overhead is plainly heard and a wood is not ten times a
  treeline. No emitter per tree: 6,400 plants, six loops.
- Each voice has one emitter 6 m from the head towards its plants'
  weighted middle (at the head inside a wood), and takes the wind at that
  middle, raised to crown height (20 % per doubling above 2 m). A gust is
  heard in a treeline when it gets there.
- Creaks and knocks are at one of the eight nearest trees, at random
  moments (up to one creak in 5 s, one knock in 3 s, in a full gale).
- R09 plays by rain rate times the crown directly overhead.

Levels are in `audio_levels.ron`, set by reasoning, not yet by ear.

## Season hooks

No code knows the date. `world::vegetation::season::Foliage` holds, per
leaf set, a `tint`, a `density` and a `fall` rate, starting from
`assets/data/foliage.ron`; writing to the resource changes every plant
the same frame (the materials are updated, nothing is respawned or
rebaked).

- Colour: the tint multiplies the set's colour from `surfaces.ron`. The
  impostors already kept leaf and bark colour apart for this.
- Density: every leaf has a lot from the place where it grows (a hash of
  its base, so the same leaves go at every level of detail) and is moved
  out of view in the vertex shader when its lot is above the density.
  The leaf rank the generator stores was not used: lower levels keep
  only low ranks, so thinning by rank would thin the near mesh and leave
  the far one full. Impostors drop the same share of their leaf pixels,
  in clumps.
- Fall: a rate only. Falling leaves are not drawn and F06 (dry leaves)
  is stage 9; both read this value when they exist.
- Sound: each voice of the foliage audio is scaled by its sets' density,
  down to 15 % for bare twigs.

The start values are mid-October: birch 0.85, aspen 0.8, willow 0.95,
the rest full. The turned birch still comes from its yellow leaf scan,
not from a tint; a full spring-to-winter range would need a tint curve
per set and is left to the system that drives the season.

## Budgets (measured 2026-12-21)

Machine: RTX 5070 (12 GB). Capture runs at 2560 x 1440, vsync off, 1,200
frames of warm-up, then 600 measured. The long warm-up matters: the tree
models and textures take some 15 s to load, and runs measured before
that (all the earlier numbers in this file's history) read 60 to 80 FPS
for scenes that settle near 30.

What was slow: in the wood the GPU was at 99 %. Of 32 ms a frame at
High, 14 ms were the sun's shadows of plants: about 9 ms the impostor
cards (2,500 large cut-out quads in every cascade) and about 10 ms the
meshes (the two overlap). The rain cover camera and the per-frame wind
buffer, the first suspects, cost under 1 ms. The near mesh of a grown
tree is 150,000 to 330,000 triangles, the reduced one about 20,000.

What changed:

| Tier   | Full mesh to | Reduced mesh to | Impostors cast shadows |
| ------ | ------------ | --------------- | ---------------------- |
| Low    | 7 m          | 30 m            | no                     |
| Medium | 9 m          | 40 m            | no                     |
| High   | 12 m         | 50 m            | no                     |
| Ultra  | 20 m         | 90 m            | yes                    |

(before: 12/50, 18/80, 25/110, 35/150 m, shadows from every impostor).
Distances are for a plant at its grown size and scale with it. Without
impostor shadows a tree's ground shadow fades out where its card takes
over; the darker ground under crowns (`GroundMap::shade`) stays.

Results, frame time and FPS:

| View (2560 x 1440)             | Before        | After         |
| ------------------------------ | ------------- | ------------- |
| High, inside the wood          | 32 ms, 30 FPS | 22.6 ms, 44   |
| High, wood, rain 6 mm/h, 8 m/s | 33 ms, 30 FPS | 21.8 ms, 46   |
| High, open field from spawn    | not settled   | 21.8 ms, 46   |
| Medium, inside the wood        | not settled   | 11.8 ms, 85   |
| Ultra, inside the wood         | not settled   | 43.9 ms, 23   |
| High, same spot, no plants     | -             | 18.9 ms, 53   |

The handoff's target, High at 60 FPS at 1440p, is not met, and cannot be
met from the vegetation alone: with no plant in the world the High scene
takes 17 to 19 ms on this machine (terrain, grass, sky, fog, clouds).
The plants now add about 2 to 4 ms to it; they added 13 or more. Medium
has headroom. Run-to-run spread is a few ms, and single runs had spikes
(p99 up to 90 ms) that did not repeat.

Left for later: a shadow-only stand-in (the reduced mesh casting for the
full one; Bevy 0.20 has no shadow-only component), a third mesh level
between 20,000 and 200,000 triangles, cheaper impostor shadows than
none, and vegetation's own quality tier (it follows the grass tier).

Screenshots: `docs/screenshots/08/` (High, 1920 x 1080): three distances,
three wind speeds, dry and wet.

## Cody's answers (2026-12-21)

"If there's any CC0 scans or anything else we can use and recolor or
retexture or remodel ourselves that would be great, otherwise generate our
own but use any high res photorealistic CC0 open source or whatever you can
find." Read as:

- CC0 stays the rule. Sources beyond the two sites are allowed where they
  have a gap (recorded as an exception in `CLAUDE.md`).
- Scans may be recoloured, re-outlined and remodelled by our tools.
- Everything without a scan is generated (`tools/gen_trees`), the pine
  included, textured from the scans.

What a wider search found:

- **Birch bark: cgbookcase "Birch Bark 01"**, scanned, CC0, 6K (the largest
  offered), released 2026-10-23. Taken. Its file server refuses requests
  that do not come from its own pages, so it is a hand download and
  `fetch_textures` only unpacks it.
- Rejected: ShareTextures ("Custom CC0 ... with specific restrictions", no
  automated downloads, 4K), TextureCan birch bark (procedural, 4K), FreePBR
  (2K, own licence), AI-generated texture sites, Sketchfab and CGTrader
  scans (CC BY, CC BY-NC or royalty-free, not CC0).
- No CC0 leaf scans of birch, aspen, alder, hazel or willow turned up, and
  no CC0 tree model of any of the five broadleaf species.

So the leaf plan is **re-outlining**: `gen_trees` builds each species' leaf
outline itself (birch: triangular-ovate, doubly serrate, 4 to 6 cm; aspen:
round with blunt teeth on a long flat stalk; alder: obovate with a notched
tip; hazel: round, doubly serrate, pointed; white willow: narrow
lanceolate, 7 to 10 cm) and fills it with the vein and surface detail of
the nearest scan, warped to the outline, with colour set per species and
season. Oak uses its scans as they are.

Download total for the stage 08 picks, from `fetch_textures --list`: about
9.7 GiB (Poly Haven bark 4.7, ambientCG 4.5, pine twig atlas 0.25, birch
0.07). Props (stumps, logs, roots, nettle) are left for the placement step;
they need model files, which the fetch tool does not take yet.

## Questions as asked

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

## After M3b: detail distances on a ladder

Found in game: after flying about, the ground, the grass and the water
were no longer drawn, for the rest of the run. Bevy 0.20 keeps a GPU
slot for every distinct `VisibilityRange` it has ever seen, 65,535 at
most, and never frees one (`bevy_render::view::visibility::range`).
Each plant's distances were scaled by its own size, so each plant
brought three or four new ranges, and flying streamed plants in until
the table was full ("More than 65535 distinct `VisibilityRange`s" in
the log).

The distances are now snapped to a ladder of eight steps to the
doubling, about 9% apart (`render::lod::snap`): under a hundred
distances whatever the plants' sizes. Checked with a scripted flight
of 40 s out to 1.4 km and back, which lost the world before and keeps
it now. Any other code that gives entities ranges must take them from
a small fixed set for the same reason.
