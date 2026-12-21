# 0003 — Grass and ground

Stage 03: dense short autumn grass over a blended PBR ground. Written before
the code, then corrected where the implementation differed.

## Rendering approach

**Blades are procedural geometry drawn through a custom Bevy `Material`.**
A handful of shared *patch meshes* hold blade *slots*; the vertex shader
turns every slot into a curved, tapered blade from a seed. Nothing per blade
is stored on the CPU or the GPU.

- **Patches.** The terrain is covered by 4 m × 4 m grass patches, children of
  their 64 m `TerrainChunk`. Each patch is an ordinary entity: `Mesh3d` (one
  of the shared LOD meshes), `MeshMaterial3d` (one shared grass material), a
  `Transform` at its corner and a hand-set `Aabb` (terrain height range plus
  the tallest blade), with `NoAutoAabb`. Bevy frustum-culls patches on the
  CPU and batches all of them, since mesh and material are shared, into a few
  multi-draw-indirect calls.
- **Slots.** A patch mesh has N slots. Slot *i* has a position in the unit
  square from the R2 low-discrepancy sequence and a rank `(i + 0.5) / N`.
  Every prefix of the sequence is evenly spread, so "draw the first k slots"
  is a uniform thinning. The LOD meshes are prefixes of each other (same
  slots, fewer of them, fewer vertices per blade), so a blade keeps its place
  and shape across LOD changes.
- **Per patch variety.** Every patch uses the same slots, so the shader
  breaks the repetition with a per-patch toroidal offset and one of the 8
  square symmetries (both keep the sequence evenly spread), plus a small
  jitter per blade. Every other attribute comes from a hash of the blade's
  world cell, so no two patches look alike.
- **Generation (`grass::generation`)** is the deterministic, seeded recipe:
  position on the heightfield (an `R32Float` copy of the heightmap, read with
  the same triangle split as the collider), facing, height, width, bend,
  stiffness, clump id (Voronoi cells pull blades towards their centre and
  share a height, lean and colour), living or dead, colour variation, and
  the blade type (grass, dead stalk, weed leaf). Coverage comes from the
  ground map (below). The Rust side keeps a mirror of the recipe for tests
  (height distribution, accent share), so the numbers in the handoff are
  checked, not hoped for. Because it is evaluated on the GPU when drawn,
  there is no generation step and no hitch when chunks enter range.
- **Shape.** Quadratic Bezier per blade (root, control point, tip from
  height, lean and bend), 15, 7 or 3 vertices by LOD, width tapering to a
  point. Normals are rounded across the width and blend towards the terrain
  normal with distance, so far grass shades like the ground it fades into.
- **Lighting.** The fragment shader fills Bevy's `PbrInput` and calls
  `apply_pbr_lighting` and `main_pass_post_lighting_processing`, so blades
  get the sun, moon, environment light and cascaded shadows exactly as every
  other surface does. Backlighting uses Bevy's diffuse transmission (the
  `STANDARD_MATERIAL_DIFFUSE_TRANSMISSION` path, pushed in `specialize`).
  The atmosphere, aerial perspective and the stage 02b fog are screen-space
  passes over depth, so grass sits in the haze like the terrain without any
  extra work.
- **Prepass and shadows.** The same vertex function runs in the prepass
  (depth and TAA motion vectors, with wind evaluated at the previous frame's
  time) and in the shadow pass. LOD and density are computed from the *main
  camera* position, passed in a per-frame buffer, not from the view being
  rendered, so the blades that cast shadows are the blades that are drawn.
  Only patches within the shadow range cast (`NotShadowCaster` beyond it).
- **LOD and thinning.** A patch takes the LOD mesh for its *nearest* point
  to the camera. Per blade, the shader compares the blade's rank to a density
  fraction that falls with distance and fades the blade out by shrinking it.
  Widths grow as density falls to keep coverage. LOD switch distances are
  chosen so that the slots a coarser mesh drops have already faded to zero.
  No blade appears or vanishes at once.

### Stability and cost (found while building)

- **Minimum width.** Real blades (4 to 8 mm) are under a pixel past a few
  metres; they aliased and crawled as they swayed, which TAA cannot settle.
  The root width is never less than one pixel of the main camera (its pixel
  angle is in the per-frame buffer), as in Ghost of Tsushima.
- **No normal flip at edge-on.** Turning the face normal towards the viewer
  jumps when a swaying blade passes edge-on, which showed as dark flicker.
  Edge-on blades shade with the terrain normal (both sides agree there) and
  the normal is kept on the viewer's side.
- **Depth in the main pass.** The main pass only draws where its depth is
  at least the prepass depth. The two passes build the blade in separate
  shader modules, and when rounding put the main pass a hair farther the
  blade was rejected and the pixel stayed black: black flicker on swaying
  blades. The grass's main-pass pipeline gets a small depth bias towards
  the camera; near-black pixels in a test view fell from 379 to 5.
- **Shadow offset.** Shadow lookups offset along the terrain normal; along
  the blade's own face a swaying blade shadowed itself on and off.
- **Specular.** Roughness has a floor that rises with distance, so the
  cuticle sheen does not sparkle on sub-pixel blades.
- **Energy.** Bevy takes the diffuse-transmission share out of the front
  diffuse; the base colour is divided by (1 - transmission) so blades
  reflect the palette albedo from the front, as a leaf does.
- **Early out.** Thinned-out slots of a patch are rejected from the slot
  position before the clump search, ground map and heightfield reads (a
  lower bound on distance), and the prepass builds the blade once and bends
  it for both frames. Together they halved the prepass.

### Why not the alternatives

- **A custom render phase with instance buffers** (Bevy's
  `custom_shader_instancing` pattern): grass would be outside the prepass,
  shadow and TAA paths, which would all need rebuilding by hand.
- **CPU-generated blade buffers per chunk:** about 32 bytes per blade. With
  millions of blades in range that is hundreds of MB, regenerated when LOD
  changes, and one material (one bind group) per chunk breaks batching.
- **A GPU compute pass writing instances each frame** (Ghost of Tsushima's
  own method): the best fit at very large scale. In Bevy 0.20 it needs
  indirect draws outside the material system, with the same costs as the
  custom phase. The procedural vertex shader gets the same "no stored data,
  no hitch" result inside the engine path.

### Costs accepted

- The vertex shader evaluates the blade recipe for every vertex, in every
  pass (prepass, shadow cascades, main). Blades within the shadow range are
  drawn up to 6 times a frame. Mitigated by few vertices per blade at range
  and a short shadow range.
- Faded-out slots still cost their vertices (they are collapsed, not
  skipped) until the patch drops to a smaller LOD mesh.
- Per-frame values (camera position, wind now and last frame) live in a
  `ShaderBuffer` asset bound as read-only storage, rewritten in place each
  frame. They cannot go in the material uniform: changing a material asset
  makes Bevy re-extract every mesh that uses it (`mark_meshes_as_changed_if_
  their_materials_changed`), about 16k patches a frame.

## Budgets

Per tier in `GraphicsQuality` (`core::quality`): blades per square metre at
full density, the radius that keeps full density, the far limit and the
shadow range. LOD switches follow from them (15 vertices to 1.2 × the
full-density radius, 7 to 4 ×, then 3).

Measured offscreen at 2560 × 1440 (`WORMWOOD_CAPTURE_SIZE`), RTX 5070,
13:00, eye level at (30, 40) looking 60° / -8°, vsync off, mean over 1200
frames. Blades are those the main camera's frustum holds, counted with the
CPU mirror of the recipe and thinning (`grass::render::stats`). GPU frame
is the whole frame from render-pass timestamps; the main opaque pass also
holds the terrain (about 2.3 ms of it at this size). GPU memory is the rise
in the card's used memory over the run, for the whole game; it is mostly
the ground textures of the tier, the grass's own meshes are the last column.

| Tier   | Density | Full to | Range | Shadows | Blades in view | Vertices | GPU frame | Opaque / prepass | GPU memory | Grass meshes |
|--------|---------|---------|-------|---------|----------------|----------|-----------|------------------|------------|--------------|
| Low    | 400/m²  | 5 m     | 60 m  | 8 m     | 0.16 M         | 2.2 M    | 5.9 ms    | 3.3 / 0.2 ms     | +2.7 GB    | 4.8 MiB      |
| Medium | 900/m²  | 7 m     | 90 m  | 12 m    | 0.71 M         | 8.7 M    | 7.9 ms    | 3.9 / 0.7 ms     | +4.0 GB    | 10.9 MiB     |
| High   | 1600/m² | 9 m     | 120 m | 16 m    | 2.04 M         | 23.9 M   | 11.6 ms   | 5.3 / 1.9 ms     | +4.8 GB    | 19.3 MiB     |
| Ultra  | 1800/m² | 10 m    | 150 m | 24 m    | 3.17 M         | 34.1 M   | 17.8 ms   | 6.4 / 2.7 ms     | +6.9 GB    | 21.7 MiB     |

High meets the target: about 2 M blades in view at 60 fps at 1440p with
5 ms to spare. Ultra is for faster cards than the RTX 5070, where it runs
at about 56 fps. A first Ultra of 2000/m² out to 160 m (4.5 M blades,
49 M vertices, 20.8 ms) stalled the frame for 100 to 300 ms every few
seconds; the budget above has none. Wall-clock frame times are not listed:
the compositor paces the unfocused capture window to 60 Hz. Polling
`nvidia-smi` during a run also caused stalls, so frame times come from runs
without it and memory from separate runs.

The vertex shader dominates: a flat-colour fragment took the main pass on
High at 1600 × 900 from 3.8 to 2.4 ms. Shadows cost little because only
blades within the shadow range cast.

Screenshots (High, 1600 × 900): `docs/screenshots/03/`, at eye level
(07:00 morning mist, 13:00, 17:30 into the sun, 23:00 under the full moon
of 26 October) and from the fly camera 25 m up (07:00, 13:00, 17:30).

## Ground

`world::terrain::ground`: a custom material on the terrain chunks.

- **Sets:** three CC0 Poly Haven scans: `grass_ground` (16K; dead and living
  turf, under the grass), `brown_mud_02` (8K; dark damp soil, thin cover and
  bare ground), `brown_mud_03` (8K; wet mud, hollows). Each ships as three
  KTX2 maps per tier: albedo (BC7 sRGB), normal (BC5, renormalised every
  mip) and a packed roughness / AO / height map (BC7 linear).
- **Ground map.** One RGBA8 texture over the whole terrain (0.5 m texels),
  generated from the seed at startup. R is grass coverage (noise, slope,
  hollows), G is wetness (low ground), B is trampled (worn paths) and A is the
  dead fraction. The grass reads the same map, so bare patches in the grass
  line up with soil and mud underneath.
- **Blend.** Set weights from the map, sharpened with each set's height so
  mud fills the hollows of the soil instead of cross-fading.
- **Anti-tiling.** Hexagonal stochastic sampling (three offset taps blended
  on a triangle grid) for every map, plus a macro variation of brightness
  and hue at 20 to 70 m scales.
- **Relief.** Parallax occlusion mapping on the blended height, within about
  15 m, with its step count falling with distance.
- **Grass match.** Where the grass thins with distance, the ground albedo
  under it moves towards the expected colour of the grass canopy, computed
  from the same palette the blades use. So the far fade does not change the
  colour.
- **Fallback.** Missing KTX2 files give small procedural textures per set
  and a warning naming the file. The game never waits on textures.

## Wind

`world::wind::Wind` is the single source: direction, base speed, gust
strength, and a gust offset integrated each frame from the wind velocity (so
speed changes never make the pattern jump). Gusts come from a tileable 2D
noise texture made at startup and scrolled by that offset. Grass now and
clouds in stage 04 sample the same texture with the same offset, through
`shaders/wind/field.wesl`. The texture is 4D Perlin noise sampled on a torus,
so it repeats every 120 m with no seam; both offsets wrap by the same whole
tiles, so their difference (used for motion vectors) is unchanged by the
wrap.

fBm noise bunches around its mean, so each layer is stretched to put its
5th and 95th percentiles at 0.1 and 0.9; without that the gust threshold was
almost never crossed and fronts did not show.

Blades respond with a steady lean from drag (speed squared over stiffness,
capped) plus a flutter whose phase travels downwind. Only the tip and the
control point move, each kept at its distance from the root, so blades bend
without stretching and the root never swims. The prepass evaluates the
same blade at the previous frame's wind time and offset for TAA motion
vectors.

## Player push

- Blades within 0.55 m of the player's feet lean away from them (full lean
  inside a third of that). The push is added to the wind push before the
  blade is bent, so it keeps the blade length like the wind does.
- The feet go into the per-frame buffer with last frame's position too, so
  motion vectors (TAA) stay right while walking. The push fades out once the
  feet are more than about half a metre off the ground, so jumping lets the
  grass stand back up; the fly camera does not push anything.

## Textures

Cody approved running `fetch_textures` and `compress_textures` for this
stage (about 4.8 GiB of sources). Sources and KTX2 stay local per
`0006-textures-local.md`.
