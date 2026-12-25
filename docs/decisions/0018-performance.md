# 0018 — Performance, loading and world cells

Handoff 08b (`docs/handoffs/08b-performance.md`). Written before the code;
each section is corrected as its step is built.

Status: **step 1 (measure) is done; the handoff is paused there** at
Cody's word (2026-12-21), until more of the game exists. Steps 2 to 8 are
not started. "Ranking" below says what to do first when it resumes.

## Where the handoff and the repository differ

The handoff was written from the code at `63c6013` (`add tree wind`) and
expects to run before steps 6 to 9 of handoff 08. Those steps were already
committed when this work began (`3e8138a` to `3829584`), so:

- Rain cover, foliage sound and the season hooks exist and are carried over
  to the cells in step 3, not built on them afterwards.
- Step 9 of handoff 08 already shortened the mesh ranges (High: full mesh
  to 12 m, reduced mesh to 50 m; the handoff quotes 25 and 110 m) and took
  shadows off the impostors below Ultra.
- `0017-vegetation.md` ("Budgets") measured the wood at High as bound by
  the GPU (99 %), with 17 to 19 ms of the frame spent on a scene with no
  plants at all. The handoff's "the frame is CPU-bound" comes from an
  earlier, unsettled measurement in the same file.

Step 1 measures again and ranks the findings; see "Baseline".

## What the Bevy 0.20.1 source says

Read from `~/.cargo/registry/src/` (bevy 0.20.1, wgpu 30.0.2), not from
memory.

- **Visibility ranges.** `check_visibility_ranges` (`bevy_camera`,
  `visibility/range.rs`) tests each entity against each camera by the
  distance from the camera to the entity's translation. Cascades use the
  camera's result. The four range numbers reach the shader as one `vec4`
  per distinct range, indexed from the mesh flags;
  `get_visibility_range_dither_level` (`bevy_pbr`, `mesh_functions.wesl`)
  turns the distance from `view.lod_view_world_position` to the model's
  origin into a level from -16 to 16, and `visibility_range_dither`
  (`pbr_functions.wesl`) discards by a 4 x 4 pattern. Shadow passes never
  dither: casters are cut at the outer ends of the range. Our own
  `fade.wesl` already replaces the fragment half (the pattern moves each
  frame for TAA), so merged cards only need the level, computed in their
  vertex shader from the plant's foot and the same four numbers.
- **Per-column change ticks** (`#[component(summary_tick)]`) exist in
  `bevy_ecs` but nothing in the renderer uses them: no engine component
  opts in, `Changed<T>` filters do not read them, and
  `extract_meshes_for_gpu_building` is still a full table scan with
  `Changed` filters (its own comment says so). They only pay for our own
  components read through `Query::contiguous_iter`. What does help static
  meshes is to leave `Transform`, `Mesh3d` and visibility alone, and to
  have few entities.
- **Pipeline cache on disk: not possible without forking.** wgpu 30 has
  `create_pipeline_cache` (Vulkan only, which is the backend Bevy picks on
  this machine), but Bevy's `PipelineCache` builds every pipeline with
  `cache: None` and has no hook. Pipelines compile on other threads
  (`synchronous_pipeline_compilation` is off), so the loading screen can
  wait for them; the driver's own shader cache is what makes later launches
  faster. Bevy's `examples/showcase/loading_screen.rs` shows the wait
  (count `waiting_pipelines()` in `ExtractSchedule`, hold for some frames
  after it reaches zero, since pipelines are only queued once a mesh with
  that material has been seen).
- **glTF.** Loading one labelled primitive parses and builds every mesh of
  the file. `GltfLoaderSettings::load_meshes` defaults to main and render
  world, so every plant mesh keeps a copy in main memory. Settings are
  passed with `asset_server.load_builder().with_settings(..)`; a second
  load of the same path with other settings is ignored.
- **Vertex formats.** `Mesh` checks the standard attributes' formats
  (position and normal `Float32x3`, UV `Float32x2`, colour `Float32x4`);
  custom attributes may be `Snorm16x4`, `Unorm8x4` and the like, and the
  glTF loader keeps normalised integers as they are for custom attributes.
  0.20 has its own mesh compression (`MeshCompressionArgs`: positions as
  `Snorm16x4` in the mesh's bounds, octahedral normals, `Unorm16` UVs, 16-
  bit indices), applied by the glTF loader when asked; a custom vertex
  shader must then decode as `forward_io.wesl` does
  (`VERTEX_POSITIONS_COMPRESSED` and the rest). `KHR_mesh_quantization` is
  not accepted.
- **Texture arrays.** `#[texture(n, dimension = "2d_array")]` works in
  `AsBindGroup`, and the KTX2 loader reads layered files into a `D2Array`
  view, BC7 and BC5 included, with Zstandard supercompression (the `3d`
  feature brings `ktx2` and `zstd_rust`). There is no way to stack separate
  compressed images with mips at run time, so the array is written by
  `compress_textures`.
- **Shadow-only meshes.** No component for it. Render layers do it: a mesh
  on a layer the main camera lacks and the light has is in the cascades
  (`check_dir_light_mesh_visibility` tests the light's layers) and not in
  the main view.
- **Occlusion culling** is `bevy::render::occlusion_culling::
  OcclusionCulling`, on a camera with a depth prepass (ours has one), two-
  phase against a depth pyramid, for every mesh whatever its material. It
  tests the entity's `Aabb`, which knows nothing of the wind, so bounds
  must hold the sway.

## Step 1: what is measured, and how

- `WORMWOOD_PROFILE=1` (`core::profile`, `debug::profile`): wall time from
  the first line of `main` for every startup system of a millisecond or
  more, entering the game, the first frame drawn, the last asset ready and
  the last pipeline compiled; files, bytes and load time by kind; every
  batch of pipelines that compiles after play has begun, with the length
  of the frame it landed in. Set to a folder, it also writes `assets.csv`.
  Bevy times systems only under its `trace` feature, so the startup
  systems carry a guard of their own.
- Four views in the capture tool (`WORMWOOD_CAPTURE_SHOT`): `field` (the
  spawn point, looking south-east over the open field), `edge` (60 m south
  of the forest's north edge, looking at it), `forest` (55 m inside, among
  the trees) and `walk` (60 s at 2.5 m/s from the field into the forest;
  measured for its length, not for a frame count).
- At the end of a capture: entities, mesh entities and triangles in the
  main view and in each cascade (after CPU culling), frames over 25 ms.
- `WORMWOOD_DEBUG_TREE_SHADOWS=0` stops plants casting shadows and
  `WORMWOOD_DEBUG_GRASS_SHADOWS=0` the grass.
- `cargo build --profile profiling` is release without the long link
  (22 s after a change against 5 to 9 minutes). Good for anything the GPU
  bounds; figures written down come from `--release`.
- Memory is read once from `nvidia-smi` and the process at the end of
  separate runs, never during a timed one (`0003-grass.md`).

### A fault in the capture tool, fixed here

Offscreen captures (`WORMWOOD_CAPTURE_SIZE`, the only way to measure
1440p on this machine's 1080p monitors) drew into no window, so with
vsync off nothing made the CPU wait for the GPU. The "frame time" was the
CPU's loop alone, and where the GPU was slower its queue grew without
limit: 25 to 33 GB of memory within a minute, against 6.7 GB (High) and
14.1 GB (Ultra) for the game played in its window, which holds steady
(5 minutes on Ultra, flat). Offscreen captures now wait, before drawing,
for the GPU to finish the frame before (`wait_for_gpu`), as a swap chain
does. Frame times in `0003-grass.md` and `0017-vegetation.md` taken with
`WORMWOOD_CAPTURE_SIZE` were measured the old way and read low wherever
the GPU was the limit.

Bevy's GPU spans also hide the shadow passes: every cascade reports under
one name (`per_view_shadow_pass`) and only the last, an empty one, is
kept. Shadow cost below is therefore taken by switching casters off.

## Baseline

2026-12-21, release build, RTX 5070 (12 GB), i9-12900K, 48 GB. 2560 x 1440
offscreen, 13:00, clear, vsync off, 900 frames of warm-up and 600
measured; one run each, run to run spread about 0.5 ms.

### Frame

| View            | High             | Ultra            |
| --------------- | ---------------- | ---------------- |
| Open field      | 20.1 ms, 50 FPS  | 30.2 ms, 33 FPS  |
| Forest edge     | 22.9 ms, 44 FPS  | 34.1 ms, 29 FPS  |
| Inside forest   | 26.2 ms, 38 FPS  | 38.9 ms, 26 FPS  |
| Walk, warmed up | 24.7 ms, 41 FPS  | not run          |

Frames are steady once loaded (inside the forest on High: p99 27.9 ms,
worst 28.8 ms). The target (High, 60 FPS in every view) is missed in all
four.

Where the time goes, High, inside the forest:

| Part                                             | ms    |
| ------------------------------------------------ | ----- |
| Main pass (grass, ground, plants)                | 7.2   |
| Prepass                                          | 2.5   |
| Sky, fog, clouds, light probes, post-processing  | 3.9   |
| Shadows of the grass                             | 5.1   |
| Shadows of the plants                            | 4.0   |
| Rest (other shadows, CPU not covered by the GPU) | 3.5   |

Shadows, by switching casters off (High; frame ms):

| View          | All  | No plant shadows | No grass shadows | Neither |
| ------------- | ---- | ---------------- | ---------------- | ------- |
| Open field    | 20.1 | 19.6             | 16.7             | -       |
| Forest edge   | 22.9 | 22.4             | -                | -       |
| Inside forest | 26.2 | 22.3             | 21.1             | 17.1    |

On Ultra inside the forest the plants' shadows cost 8.8 ms (38.9 to
30.2). The 16.7 and 17.1 ms figures may be the compositor's 60 Hz pace
and not the true cost; they are upper bounds.

What is drawn (High; mesh entities after CPU culling, millions of
triangles):

| View, where         | Grass       | Plants      | Terrain  |
| ------------------- | ----------- | ----------- | -------- |
| Field, main view    | 928, 14.3   | 411, 0.5    | 25, 0.2  |
| Field, cascade 0    | 41, 10.2    | 10, 0.0     | 4, 0.0   |
| Field, cascade 1    | 66, 15.0    | 249, 0.5    | 6, 0.1   |
| Field, cascade 2    | 66, 15.0    | 702, 1.3    | 18, 0.2  |
| Field, cascade 3    | 66, 15.0    | 832, 1.5    | 44, 0.4  |
| Forest, main view   | 598, 13.8   | 944, 2.5    | 8, 0.1   |
| Forest, cascade 0   | 54, 13.3    | 163, 2.9    | 3, 0.0   |
| Forest, cascade 1   | 70, 16.1    | 546, 4.7    | 4, 0.0   |
| Forest, cascade 2   | 70, 16.1    | 1,033, 6.2  | 14, 0.1  |
| Forest, cascade 3   | 70, 16.1    | 1,262, 6.6  | 43, 0.4  |

The grass within its shadow range (16 m on High) is some 70 patches at
full density, and they are drawn into all four cascades: about 60 million
triangles of grass shadow a frame, four times the grass in view. The
world holds 54,900 entities, 33,400 of them with a mesh (16,384 grass
patches, about 17,000 of plants).

### Load

Wall time from the first line of `main` (High; Ultra in brackets where it
differs):

| Moment                                    | s           |
| ----------------------------------------- | ----------- |
| Plugins built                             | 0.65        |
| `spawn_terrain` done (it takes 1.5 s)     | 2.4         |
| Entered the game, first frame drawn       | 2.5 to 2.9  |
| Last asset ready                          | 6.7 to 7.0 (9.9)  |
| Last pipeline compiled                    | 7.4 to 7.6 (10.4) |

Startup systems over 1 ms: `spawn_terrain` 1,480 to 1,510 ms (heightmap,
ground map, 64 chunk meshes and the collider, not yet split), the cloud
weather map 202 ms, thunder takes 91 to 97 ms, the gust field 43 ms,
`plan_stand` 39 ms, `spawn_stand` 36 to 63 ms, blue noise 17 ms, the
audio layers 5 to 22 ms each. The window shows its first frame at 2.6 s,
all but 0.6 s of it terrain.

Assets read:

| Kind     | Files | On disk (High)  | Read         | Note |
| -------- | ----- | --------------- | ------------ | ---- |
| Models   | 68    | 643 MiB         | 2,571 MiB    | every `.glb` is opened four times |
| Textures | 181   | 1,069 MiB (Ultra 4,146 MiB) | the same | the three 16K ground maps are 341 MiB each |
| Sounds   | 133   | 737 MiB         | the same     | |
| Shaders  | 185   | 0.3 MiB         | -            | |

The walk begun as play begins (no warm-up): on High nine frames of 325 to
683 ms and a dozen more over 100 ms in the first 5 s, then steady; on
Ultra the same to 7.5 s, worst 785 ms. Pipelines: 97 to 99 compile during
those seconds and none after, but for one at the screenshot. No hitch was
seen on the walk itself once loaded (worst frame 46 ms).

### Memory

Played in its window, read once after a minute: High 6.7 GB committed
(4.2 GB in use); Ultra 14.1 GB committed (7.0 to 7.7 GB in use), with
the card at 8.3 of 12.2 GB including about 0.9 GB of the desktop: about
60 %, under the 80 % at which step 5 stops. Not done: video memory on
High, and memory by kind.

### Not done in step 1

- The `--features trace` run of startup and of the walk.
- Memory after the walk with the corrected capture tool (the figures
  above are from the game standing at the spawn point).
- The Ultra walk warmed up.

## Ranking

What the handoff found, against what was measured:

| Finding | Measured |
| ------- | -------- |
| The frame is CPU-bound | **Not borne out.** The GPU is the limit in every view; the CPU loop alone ran the forest at 23.7 ms while the GPU needed 26.2. |
| Every tree level casts shadows: the largest GPU cost in the forest (likely) | **Half right.** 4.0 ms on High, 8.8 ms on Ultra. The grass's shadows cost more on High (5.1 ms) and are in every view. |
| A level is missing between `mid` and the card | **Not borne out for the main view** after handoff 08's step 9: plants are 0.5 to 2.5 M triangles of 15 M. In the cascades they are up to 6.6 M. |
| Faded and uncovered grass costs its vertices | **Borne out, and the largest item:** 14 M triangles in view and 10 to 16 M in each cascade. |
| Grass has one entity per 4 m; plants are 33,000 entities | True, but the cost is under the GPU's and was not separated (no trace run). |
| No loading phase; pipelines compile on first sight (likely) | **Borne out:** 5 to 7.5 s of frames up to 785 ms after play begins, with all the pipelines compiling in them. None compile later. |
| The stand is spawned in one frame | True, but small: 36 to 63 ms. |
| Every plant model loads whole | **Worse:** whole, and four times over (one load per labelled primitive asked for before the first finishes). |
| Startup generation on the main thread | Terrain 1.5 s; the rest together 0.4 s. |
| Thunder takes read on the main thread | 91 to 97 ms. |
| Video memory | 60 % of the card on Ultra. Not the limit. |

In order of what they would buy on High:

1. **Grass shadows** (5.1 ms in the forest, at least 3.4 ms in the open).
   Near patches go into every cascade at full density. Keep them to the
   cascades that can resolve a blade, with fewer slots beyond; it has to
   pass the capture comparison. Not a step of the handoff as written;
   belongs with its step 6.
2. **Plant shadows** (4.0 ms; 8.8 ms on Ultra): step 4's stand-ins.
3. **The load** (5 to 7.5 s of hitches): step 2, and loading each `.glb`
   once, which is a quarter of the model reads.
4. **Grass in view** (most of the 7.2 ms main pass): step 6.
5. **The base scene**: with no shadow from grass or plants the forest
   still takes up to 17 ms. Sky, fog, clouds and probes are 3.9 ms of it.
6. **World cells** (step 3) buy little on the 512 m map; they are what the
   8 km map needs. Per-column change ticks do not help (see above).

## Design

Not built. Written before the baseline and to be reread against
"Ranking" when the work resumes.

### Loading (step 2)

- `AppState::Loading` gains stages, each a named line under a bar that
  only moves forward: world data, assets near the spawn point, pipelines,
  settling frames.
- A warm-up scene behind the screen holds one of everything that can
  appear (each plant level, a card, grass, ground, rain, splashes, a bolt)
  so that every pass variant is queued; loading waits until
  `waiting_pipelines()` has stayed empty for some frames.
- No pipeline cache of our own (see above).
- Startup generation moves off the main thread or to a disk cache only
  where the baseline shows it matters.
- Thunder takes: peak and onset are written to the audio manifest by
  `prep_audio`.

### World cells (step 3)

- `world::cells`: 64 m cells keyed by `IVec2`, observers, a detail ring
  and a far ring with hysteresis, a queue drained within a time budget,
  and a registry of content kinds (a trait with enter and leave per ring)
  that knows nothing of plants.
- Plants: bucketed by cell; mesh entities from a pool while the cell is in
  the detail ring; one merged card mesh per cell beyond, its textures in
  one array; bark and leaves in one mesh per level; trunk colliders only
  within one cell of an observer.
- Grass: a pool of patches round the camera.

### Tree levels and shadows (step 4)

- A third level, `low`; one file per level; `near` loaded on approach.
- Attributes packed; tangents dropped.
- Levels chosen by height on screen.
- `near` does not cast; a shadow-only copy of the next level (render
  layers) casts in its place.

### Memory, grass under cover, trials, report (steps 5 to 8)

As the handoff has them.

## What the 8 km map still needs

To be written with step 3: the plan, the terrain meshes, the heightmap and
the ground map, each per cell.

## 08c

The short handoff that replaces what was left of 08b. Measured on High at
1920x1080 borderless (Cody plays at 1080p, so the 26.2 ms baseline above,
taken at 1440p, is not the one to compare with), vsync off, 13:00 clear,
300 frames after 300 of warm-up, p50 frame time. Other sessions were
building while these were taken, and a run that lands near 16.7 ms may
have been held there by the desktop compositor: the first `field` and
`farbank` figures were, and were retaken.

| view | before | after |
| --- | --- | --- |
| `forest`, test512 | 21.05 ms | 17.38 ms |
| `field`, test512 | 16.32 ms (held) | 13.80 ms |
| `farbank`, slice01 | 15.90 ms (held) | 13.45 ms |

### Far wood

Beyond `stand_range` each 64 m cell draws one mesh of cards, a card for
each plant of `Stand::cell` taller than 4 px at `stand_range` at 1440p:
0.85 m on High. The cut is taken when the map is planned, not again on a
change of tier. The slice has 42,576 cards in 822 cells, built in 26 ms
inside the plan task. The cards run through `impostor.wesl` itself under
the def `FAR_WOOD`, which swaps the per-plant textures for one array a
map (`compress_textures`, `stacks`, from the bakes already there) and the
per-plant uniform for vertex attributes. A cell's mesh shows exactly while
not all of its plants stand with their cards ready, casts nothing and ends
at `IMPOSTOR_END`. `farbank` with it 13.45 ms, with its textures taken
away 13.42 ms.

M1's `keep_cells` indexed `standing` by a cell that need not be there and
panicked on slice01 whenever more than 256 plants waited in a frame; it
now asks with `get`.

### Grass shadows

The first attempt folded the blades away in the vertex shader for the
cascades too coarse to hold them, and gave under 1 ms: the cost is in
sending the triangles, not in shading them. Built instead: after Bevy has
listed the casters of each cascade, a caster with a `ShadowReach` is taken
off the lists of the cascades that begin beyond it
(`render/shadow_reach.rs`). On High that is the grass in cascades 2 and 3
(from 17 m and 45 m; grass shadows are read to 21 m). The middle cascade
was not thinned: it is the one that draws the grass shadow that is seen.
`forest` 21.05 ms to 18.25 ms; the 08:00 still is the same to the eye.

### Plant shadows

For plants of 2 m and over `near` no longer casts; a copy of `mid` on
`SHADOW_ONLY_LAYER` (9; lights have it, cameras do not) casts until `mid`
itself is drawn. The rain cover stays on the drawn crown. Plant triangles
in the four cascades went from 2.87 / 4.60 / 5.97 / 6.39 M to 1.02 / 2.75
/ 4.12 / 4.54 M. `forest` 18.25 ms to 17.08 ms; at 08:00 the still is the
same to the eye, at 13:00 only the finest dappling under a crown differs.

Together the two steps give 3.7 ms at 1080p, not the 6 ms asked for at
1440p. With no grass or plant shadow at all the view runs at 11.96 ms, so
5.4 ms of shadow is left: 29.4 M triangles of grass in cascades 0 and 1,
which draw the grass shadows that are seen, and 12.4 M of plants.

### Plant files

Asking for a file's four primitives by label started four loads of the
whole file. `PlantModels` asks for each file once, whole, with meshes for
the render world only (nothing reads a plant's mesh on the CPU: trunk
colliders are cylinders) and no materials; a plant stood before its file
has been read gets its meshes when it has. The loading bar counts files by
path, so its count is as before: 113 model files. Model bytes read at
load: 2,622.0 MiB in 317 opens to 693.6 MiB in 113. Frame time is not
changed by it (17.08 ms to 17.38 ms is run to run).
