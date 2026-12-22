# Handoff 08b — Performance, loading and world cells

Runs after step 5 of handoff 08 (`add tree wind`) and before its steps 6 to 9.
Read `CLAUDE.md` and `docs/art-direction.md` first; the standing rules (git
identity and subject-only commits, license header, categorized layout, CC0
textures, verify APIs against Bevy 0.20 before writing) apply here unchanged.

Goal: the same picture, a shorter and honest load, and a frame whose cost
depends on what is near the player and not on the size of the map. Cody: "I do
absolutely want to optimize now since I want this to be a 8x8km open world
with even open buildings." Buildings get their own optimisation later; this
handoff only has to leave room for them.

**Quality rule.** Nothing in this handoff may change what the player sees at
normal play. Every step that touches rendering ends with before and after
captures from the same views, and a difference a person can see in them is a
fault of the step, not a trade.

This handoff was written from a review of the code at `63c6013`. Nothing was
measured on the dev machine. Every cause marked **likely** must be confirmed
in step 1 before it is fixed, and if step 1 contradicts a finding, say so in
the report and skip or reorder the step it belongs to.

## What the review found

Loading:

- **There is no loading phase.** `finish_loading` in `src/app/states.rs`
  leaves `AppState::Loading` on the first frame the `Heightmap` exists.
  Models, textures, sounds and shader pipelines arrive after play starts.
- **The whole stand is planned and spawned in one frame.** `plan_stand` and
  `spawn_stand` (`src/world/vegetation/placement/mod.rs`) run on
  `OnEnter(AppState::InGame)`: 6,403 plants, about 33,000 entities, 2,500
  trunk colliders, then the ground map is rebuilt and uploaded again.
- **Every plant model loads whole.** `PlantSpawner::spawn`
  (`src/world/vegetation/render/lod.rs`) loads primitives by label from one
  `.glb` per plant, so the 150 to 330 thousand triangle `near` mesh of every
  plant is read, parsed and uploaded even though only plants within
  `tree_near` (25 m on High) draw it.
- **Plant vertices carry data nobody reads.** `tools/gen_trees/src/glb.rs`
  writes `TANGENT`; `plant.wesl` builds its tangent frame from derivatives.
  Position, normal, tangent, UV, colour, `_WIND`, `_PIVOT` and `_LEAF` come
  to about 112 bytes a vertex, all 32-bit floats, with 32-bit indices.
- **Every texture of the tier loads at full size before it is needed**, from
  files without supercompression (`tools/compress_textures/src/ktx_file.rs`).
  An 8K BC7 map with mips is about 85 MB, a 16K one about 341 MB.
- **Pipelines compile on first sight, on every launch.** 44 shader files and
  many materials, each with prepass, shadow and main variants. **Likely** the
  cause of hitches when the first tree, card, rain streak or bolt appears.
- **Startup rebuilds the same data on the main thread each launch:**
  heightmap, ground map, gust field (`GustField::generate`), cloud weather
  map, blue noise. Cost unknown; measure before touching.
- **Thunder takes are read whole on the main thread.** `SoundBank::takes`
  (`src/audio/engine/bank.rs`) calls `std::fs::read` on each take at
  `Startup` to find its peak and onset.

Frame:

- **The frame is CPU-bound.** `0017-vegetation.md`: Ultra, 1600 x 900, forest
  from the spawn point, 39 FPS, 25.9 ms a frame with the GPU at 12.8 ms. Each
  plant is a root and up to five mesh entities, each with a
  `VisibilityRange`, each tested against the main view and every shadow
  cascade and extracted on its own.
- **Grass has one entity per 4 m of map.** 16,384 patches, all walked every
  frame by `patches::place`, wherever the camera is.
- **Every tree level casts shadows.** No plant entity carries
  `NotShadowCaster`. The `near` meshes are drawn into every cascade they
  touch (4 cascades to 150 m on High, 250 m on Ultra). **Likely** the largest
  GPU cost in the forest.
- **A level is missing between the `mid` mesh and the card.** `mid` is about
  a tenth of `near` (15 to 33 thousand triangles for a mature tree) and is
  drawn to 110 m on High, 150 m on Ultra. At 100 m a 20 m tree is about 200
  pixels tall at 1440p. At 350 trees a hectare that is roughly 1,300 trees in
  the `mid` range: an estimated 30 to 50 million triangles round the player
  before shadows.
- **Faded-out and uncovered grass still costs its vertices.** Recorded in
  `0003-grass.md` as an accepted cost. Under closed forest and on mud the
  ground map's coverage is near zero and whole patches draw nothing.
- **Nothing hidden behind terrain is skipped.** Frustum culling is Bevy's and
  works. There is no occlusion culling.

Scale:

- **Everything is built for the whole map.** At 8 x 8 km the same design is
  about 1.56 million plants, 8 million plant entities, 4 million grass
  patches, a 64 million sample heightmap and a ground map of about 1 GB.

Video memory: `0014-sky-realism.md` measured 6.35 of 12.2 GB in use on Ultra
before stage 08 and ruled memory out as the cause of the Ultra stutter then.
Stage 08 has since added seven bark sets, the leaf sets, 81 plants' impostor
maps and the plant meshes. Measure again in step 1.

## Read first

- `docs/decisions/0002-terrain-chunks-and-collider.md`, `0003-grass.md`,
  `0006-textures-local.md`, `0014-sky-realism.md` (its stutter section) and
  `0017-vegetation.md`.
- Bevy 0.20 source and examples, for each of these before using it:
  - `VisibilityRange` and how visibility ranges reach the shader
    (`visibility_range_dither`), since step 3 has to reproduce the same fade
    for cards that are no longer separate entities.
  - The 0.20 release note on per-column change ticks
    (`#[component(summary_tick)]`) and what it does for mesh extraction:
    <https://bevy.org/news/bevy-0-20/>.
  - `PipelineCache` and `CachedPipelineState`, and whether wgpu's pipeline
    cache can be saved to disk and loaded in this version.
  - `GltfLoaderSettings`: which `RenderAssetUsages` meshes get by default.
  - Occlusion culling (`OcclusionCulling` under `bevy::render::experimental`
    in earlier versions): where it lives in 0.20, what it needs on the
    camera, and whether meshes drawn by a custom `Material` with vertex
    animation take part.
  - Whether a mesh can cast shadows without being drawn in the main view (a
    shadow-only component, or render layers on lights), and whether texture
    arrays can be bound through `AsBindGroup`.
- How another Bevy project holds its loading screen for pipelines:
  <https://docs.rs/crate/foxtrot/latest/source/src/shader_compilation.rs>.

Write the design to `docs/decisions/0018-performance.md` before coding, and
copy this handoff to `docs/handoffs/08b-performance.md`. Do not fork Bevy.

## Work

All runs are release builds (`cargo run --release`). Frame measurements are
at 2560 x 1440 with `WORMWOOD_CAPTURE`, High and Ultra, 13:00, clear weather,
unless a step says otherwise.

1. **Measure.** Nothing is changed in this step.
   - Startup log: wall time from process start for each startup system that
     takes more than 1 ms, for entering `InGame`, for the first frame drawn,
     for the last asset to finish loading and for the last pipeline to
     compile. One line each, behind an environment variable.
   - Per asset: bytes read and load time for every model and texture, summed
     by kind.
   - Four fixed capture views, added to the capture tool and used for every
     later step: open field from the spawn point, the forest edge from 60 m,
     inside the forest, and a 60 s walk from the field into the forest
     (`WORMWOOD_CAPTURE_PAN` or a new path option). For each: CPU frame time,
     GPU time per pass (`WORMWOOD_CAPTURE_TRACE`), entities, visible mesh
     entities per view, and triangles submitted if the adapter reports them.
   - GPU and system memory in use on High and Ultra after the walk. Follow
     the note in `0003-grass.md`: polling `nvidia-smi` during a timed run
     causes stalls, so take memory from separate runs.
   - One `--features trace` run of startup and of the walk, kept out of git.
   - Shadow cost: the same views with tree shadows off, to size step 4.
   - Write the baseline table and the "before" captures
     (`docs/screenshots/08b/before/`) into `0018-performance.md`, and rank
     the findings above by measured cost.
   Commit: `add load and frame profiling`
2. **Loading phase.**
   - `AppState::Loading` lasts until the world data is built, every asset
     needed within the tree mesh range of the spawn point has loaded at the
     chosen tier, the pipelines for everything that can appear have compiled,
     and a few frames have been drawn behind the screen. A missing file still
     falls back and warns as today; loading never waits on a file that is not
     there.
   - A loading screen in the menu style (`docs/ui/UI_STYLE.md`) with a
     progress bar that only moves forward and a line naming the stage.
   - Pipeline warm-up: while the screen is up, make each material and pass
     variant compile (plants at every level, cards, grass, ground, rain,
     splashes, bolt, fog, clouds). Wait on `PipelineCache` as foxtrot does. If
     0.20 can persist the pipeline cache, save it under a gitignored cache
     directory and load it on the next launch.
   - Take the startup generation that step 1 showed to matter off the main
     thread (`AsyncComputeTaskPool`), or cache its output on disk keyed by
     seed and a version number. Choose per item from the measurements and
     record the choice. The results must stay bit-identical; the existing
     determinism tests must still pass.
   - Move the peak and onset of each thunder take into the audio manifest,
     computed by `tools/prep_audio`; the game stops reading takes itself.
   Commit: `add loading screen`
3. **World cells.** New module `src/world/cells/` (its own plugin).
   - A grid of square cells over the world, 64 m to match `CHUNK_CELLS`,
     keyed by an integer coordinate. An observer component (on the main
     camera now; other players and anything else that needs the world near
     it later) and a system that keeps, with hysteresis, the set of cells
     inside each ring: a detail ring (the tree mesh range plus a margin) and
     a far ring (to the end of the impostors). Cells entering and leaving a
     ring are queued, and the queue is drained within a time budget per
     frame so that no frame pays for more than a few cells.
   - Kinds of content register with the cells (plants and grass now;
     buildings, props and terrain tiles later). Do not build those later
     kinds; make sure the interface does not assume plants.
   - **Plants.** `Stand` keeps its plants bucketed by cell. A plant has mesh
     entities only while its cell is in the detail ring. Entities are reused
     from a pool, not spawned and despawned each time.
   - **Cards.** Beyond the mesh range, all cards of a cell are one mesh and
     one entity. Each card's vertices carry the plant's foot, its extent, its
     views and its scale, and the vertex shader turns the card as
     `impostor.wesl` does now. All plants' views therefore have to come from
     one binding: a texture array is the first choice (`compress_textures`
     writing array KTX2, or layers stacked at load); record the choice. If
     neither works in 0.20, merge per cell and species, measure, and report.
     The card's fade in must match the mesh's fade out exactly: compute the
     same dither from the distance to the plant's foot with the same ranges
     the mesh's `VisibilityRange` uses. Wind lean and sway stay as they are.
   - **Bark and leaves** become one mesh and one material per level and
     plant, with a per-vertex flag in place of the `leaf` switch, so each
     level is one entity and one draw. Bark must still shade as it does now.
   - **Trunk colliders** exist only in cells within one cell of an observer.
   - **Grass.** A pool of patches that follows the camera in place of a
     patch per 4 m of map. Blades must not move, pop or change when a patch
     is reused: the recipe already derives everything from the world
     position, keep it so.
   - Use per-column change ticks where the 0.20 source shows they help
     static content.
   - The plan itself (`placement::plan`) may stay whole-map on this 512 m
     map. Terrain meshes, the heightmap and the ground map also stay
     whole-map here. In `0018-performance.md`, write down what each of the
     four needs so that it can be produced per cell at 8 km. Do not build
     that world generation in this handoff.
   - Test: with a debug option that repeats the stand over a 4 x 4 tiling of
     the map (plan data only, same seed), entity count and CPU frame time at
     the centre stay within 10 % of the single-map figures.
   Commit: `add world cells`
4. **Tree levels and shadows.**
   - `tools/gen_trees` writes a third level, `low`: 3 to 5 thousand
     triangles for a mature tree, less for young ones, holding the outline
     and the leaf cover of `mid` (fewer, larger cards; trunk and first-order
     limbs only). Re-bake nothing: cards still come from `near`.
   - One file per level (`<stem>.near.glb`, `.mid.glb`, `.low.glb`). `near`
     loads when a plant first comes within reach of it and is dropped again
     when no plant of its kind has used it for a while; the hand-over waits
     for the load, so nothing pops.
   - Drop `TANGENT`. Pack the other attributes into the smallest formats
     that Bevy 0.20 meshes accept without a visible change (16-bit indices
     where a level fits). Record bytes per vertex before and after.
   - Choose the level by the plant's height on screen, not by distance
     alone: ranges follow the plant's height, the field of view and the
     vertical resolution, and are recomputed when either setting changes.
     The tier sets the pixel thresholds.
   - Shadows. `near` no longer casts; the next level casts in its place at
     the same position. Beyond a distance set per tier only cards cast, and
     in the farthest cascade nothing smaller than a set height casts.
     Compare shadow captures at 08:00 and 17:00, when shadows are longest;
     the tree's shadow on the ground at the player's feet must still read as
     that tree.
   - Per-tier budgets for all of this go in `QualityBudget`. Step 9 of
     handoff 08 tunes them later with the whole of stage 08 in place.
   Commit: `add tree lod levels`
5. **Memory.**
   - Plant meshes keep no copy in main memory after upload, if step 1 showed
     they do.
   - Report GPU memory by kind (ground, vegetation surfaces, impostors,
     meshes, sky, render targets) on High and Ultra. If Ultra is above 80 %
     of the card, stop and put the options to Cody with their sizes: top
     mips of the largest sets loaded only when the camera is close enough to
     sample them, or a lower cap on a named set. "Ultra uses the full size"
     in `CLAUDE.md` is Cody's rule; do not change it without his answer.
   Commit: `trim plant memory`
6. **Grass under cover.** From the ground map, store per patch the largest
   coverage inside it. Patches with none are not drawn, and a patch takes
   the smallest slot mesh that holds what its coverage can show. Recompute
   when the ground map changes (crown shade). Captures at the forest views
   must not change.
   Commit: `skip bare grass patches`
7. **Trials.** Each is kept only if it gains at least 0.5 ms on a forest or
   forest edge view on High and the captures do not change.
   - Occlusion culling on the main camera. Check grass patches, plants and
     terrain chunks behind a hill, and that wind-moved geometry is never
     culled wrongly at the edge of an occluder.
   - DLSS: do not implement. Report whether 0.20's support works with this
     project's camera stack and custom passes, and what the SDK's licence
     asks of an MIT project. Cody decides.
   Commit, if kept: `add occlusion culling`
8. **Report.** The step 1 table again with the final figures beside the
   baseline, the "after" captures in `docs/screenshots/08b/after/`, and
   `0018-performance.md` brought up to date with what was built.
   Commit: `add performance report`

## Targets

- High, 1440p, RTX 5070: every fixed view at 60 FPS or better, and the CPU
  frame under 8 ms in the forest.
- The loading screen is on the window within 2 s of launch.
- In the 60 s walk, no frame longer than 25 ms after play starts.
- Entities and CPU frame time do not grow with the size of the stand (the
  step 3 test).
- Load time and GPU memory lower than the baseline; report both figures.

If a target cannot be met without changing the picture, stop at that step
and report what the remaining cost is made of.

## Effect on the rest of handoff 08

Steps 6 to 8 of handoff 08 then build on the cells:

- Step 6: trees enter the rain cover map from the `low` level of plants in
  the detail ring, not from `near`.
- Step 7: positional foliage sound takes its sources from the cells round
  the listener.
- Step 8: leaf colour, density and fall must drive all three mesh levels and
  the merged cards alike.
- Step 9 tunes the budgets set here; it does not need to find them.

## Manual steps for Cody

- After step 4, run `cargo run -p gen_trees --release`, then
  `bake_impostors` and `compress_textures` if step 3 changed how card
  textures are stored. The handoff's report will say which.
- Run the game once on Ultra after step 5 and say whether the stutter is
  still there.

## Acceptance

- Before and after captures from the four views, on High and Ultra, with no
  visible difference in trees, grass, shadows or light.
- A walk from the field into the forest with no pop, no late-arriving tree
  and no hitch.
- The targets above met or the shortfall explained with measurements.
- fmt, clippy and build clean; headers present; commits subject-only.

## Report back

For each step: what was measured before and after, and what the cause turned
out to be where this handoff says **likely**. List every finding that step 1
did not bear out, and anything the 8 km map will still need that this
handoff left whole-map.
