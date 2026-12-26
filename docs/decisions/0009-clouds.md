# 0009 — Volumetric clouds

Stage 04 (handoff `docs/handoffs/04-clouds.md`). The handoff names this note
`0004-clouds.md`; 0004 is the render baseline, so it is 0009. Written before
the code from the Bevy 0.20.1 sources (`bevy_pbr/src/atmosphere`,
`bevy_pbr/src/render/pbr_lighting.wesl`, `bevy_pbr/src/decal/clustered.rs`,
`bevy_anti_alias/src/taa`, `examples/shader/compute_shader_game_of_life.rs`),
Schneider 2015 (Horizon Zero Dawn) and Hillaire 2016 (Frostbite).
`evroon/bevy-volumetric-clouds` was read for orientation only; no code is
taken from it.

## Where the clouds sit in the frame

Bevy 0.20 renders the atmosphere inside `Core3dSystems::MainPass`:
`render_sky` runs after the opaque pass and writes
`inscatter + background × transmittance` over every pixel (sky and aerial
perspective on geometry). The stage 02b fog runs after `MainPass`, before
`EarlyPostProcess` (TAA). The clouds go between the two:

```
Prepass → [atmosphere LUTs] → MainPass (opaque, render_sky) →
  cloud march → cloud resolve → cloud composite → height fog → TAA → …
```

- The composite draws over the finished sky, so the sun disc, the moon and
  the stars (the celestial background, drawn at depth 0 before
  `render_sky`) are attenuated by the cloud's transmittance for free:
  `out = scene × T_cloud + L_cloud`. A thick cloud hides the stars; a thin
  one dims the sun to a disc behind haze.
- The fog draws after the clouds, so mist and haze sit in front of low cloud
  bases. That and a soft density ramp at the cloud base make cloud, fog and
  haze read as one air mass.

Once per frame, before any camera renders (`RenderGraph`, before
`camera_driver`), two passes that are not per view:

- noise generation (only on the first frame the pipelines are ready),
- the cloud shadow maps for the sun and the moon (below).

## Noise (`sky::clouds::noise`)

Generated on the GPU at startup by compute shaders, nothing is downloaded or
committed:

- **Shape**, 128³ RGBA8: R Perlin-Worley (Perlin fBm remapped by Worley
  fBm), G, B, A Worley fBm at 4, 8 and 16 cells per tile.
- **Detail**, 32³ RGBA8: Worley fBm at 3 frequencies.
- Both tile: Perlin gradients and Worley cells are hashed on the lattice
  coordinate modulo the period. Full mip chains are built by a 2×2×2 box
  compute pass, so distant samples are filtered instead of aliasing.
- **Blue noise**, 64², generated on the CPU by void-and-cluster (Ulichney
  1993) and animated per frame with the golden-ratio offset (the usual
  spatio-temporal trick). Bevy's own STBN texture sits behind the
  `bluenoise_texture` feature, which would also switch the stock contact
  shadows over to it; the cloud pass keeps its own.

## Weather (`sky::clouds::weather`)

- **Map**: one 1024² RGBA8 texture over 40.96 km, tileable (4D noise on a
  torus, like the gust texture), made on the CPU at startup. R is coverage,
  G cloud type, B and A are free (precipitation is unused). Each channel is
  histogram-equalised, so a coverage threshold of `1 − c` covers exactly a
  fraction `c` of the map. The presets then state their cover in the
  meteorologist's terms (oktas) and the ambient-light model below can use it.
- **Presets** (`1` to `5`): clear, scattered, broken, overcast, low overcast.
  Each sets cover, type (0 stratus, 0.5 stratocumulus, 1 cumulus), layer base
  and top, peak extinction, a fill (overcast has no holes but keeps its
  structure) and the fog: a factor on the time-of-day radiation mist (clouds
  stop the night-time cooling that forms it), haze visibility and height,
  and for low overcast a standing mist. Blending interpolates every field;
  extinctions blend in log space.
- **Default**: broken, drifting to overcast over six game hours. A key press
  blends from the current state to the preset over 20 real seconds and stops
  the drift.
- **Wind**: the cloud mass moves with `world::wind`, at the speed and
  direction aloft: the 2 m wind scaled by a power law (exponent 0.2, about
  ×3.5 at 1 km) and veered 25° clockwise (the Ekman turning in the northern
  hemisphere). The shape noise moves a little faster than the weather map
  and the detail noise rises slowly, so clouds change shape as they drift
  instead of sliding past as rigid stamps. Each offset is integrated every
  frame and wrapped by its own texture's tile, so nothing jumps.
- **Fog**: weather writes `FogState` between `FogSystems::Drive` and
  `FogSystems::Apply`, as 02b provided for.

## Density

Cloud layer on a spherical shell around the atmosphere's planet centre,
between the blended base and top. Heights are taken on the sphere to second
order, h = y + r²/2R (r the horizontal distance from the planet's axis):
within 0.1 m of the sphere out to 100 km, and unlike |p − c| − R it never
subtracts two 6.4e6 m numbers in f32. Layer entry and exit are then exact
quadratics in the ray parameter. Schneider's model:

- shape = remap(Perlin-Worley, Worley fBm − 1, 1, 0, 1) × height gradient
  (a trapezoid per type in normalised layer height: stratus flat and thin,
  stratocumulus rounded, cumulus tall with a long top),
- coverage remap with the weather map, raised by the preset's fill. The
  map's coverage ramp is wide (±0.18 around 1 − cover) so the edge is left
  to the shape noise; a sharp ramp cut vertical walls. Below full cover the
  peak local coverage is 0.62, so covered areas keep gaps between cells,
  and the height gradient is squeezed where coverage is thin, so cells round
  off at their edges,
- erosion by the detail fBm near edges (wispy at the base, billowy above),
- extinction = density × peak extinction. Stratocumulus with 0.3 g/m³ of
  liquid water and 10 µm droplets has σ = 3 LWC / (2 ρ r) ≈ 0.045 /m, so a
  500 m deck has an optical depth near 20, inside the measured 5 to 30.
  Single-scattering albedo 1.

## Lighting

Per sample, in physical units (cd/m², pre-exposed like every other pass):

- **Sun and moon**: each directional light × the atmosphere's transmittance
  LUT at the ray's entry into the layer (a cloud at 2 km stays sunlit while
  the sun is below the observer's horizon, and turns red with the light
  path). Lights whose colour is zero there are skipped, so only twilight
  pays for two lights.
- **Light march**: 6 steps toward the light, lengthening geometrically, plus
  one long sample. Absorption is Beer-Lambert with Schneider's powder term
  for the dark edges facing the light.
- **Phase**: dual-lobe Henyey-Greenstein (forward 0.8, back −0.3, weight
  0.8) on the single-scattered part.
- **Deep diffusion** instead of multiple-scattering octaves: octaves fall off
  exponentially, so the base of a thick deck goes black. Light inside a
  thick non-absorbing cloud diffuses; a slab passes
  `T = 1 / (1 + K τ)` with K = 0.75 (1 − g) (two-stream, Bohren 1987), which
  falls as 1/τ. The mean diffuse radiance at a sample with optical depth
  τ_t towards the lit face and τ_a away from it is
  `(1 + K τ_a) / (1 + K τ) · (1 − e^−τ) / π` per unit irradiance (linear
  between E/π and E·T/π, times the share the column scatters at all, so thin
  wisps stay translucent). For a 30-τ deck that gives 23% of the light
  through the base, matching the Kasten–Czeplak overcast ratio below. The
  same term carries sky light in from the top and ground bounce from below.
- **Ambient**: the atmosphere's sky cubemap (the one the fog samples)
  averaged over the upper hemisphere, plus light bounced off the ground,
  mixed by height in the layer and attenuated by the diffusion term over the
  optical depth above.

## Ray march (`render`)

- Entry and exit on the shell; the march ends at the scene depth, so terrain
  and grass occlude clouds and the fly camera can rise into and through the
  layer (inside, the ray starts at the eye).
- Adaptive steps: coarse probes of the cheap (shape-only) density cross
  empty space at segment / steps; on a hit the march steps back to the last
  empty probe and continues in fine steps of 1% of the distance (at least
  15 m), handing back to coarse after six empty samples. Iterations are
  capped at twice the tier's step count. Blue-noise offset of the first
  step, every frame different (golden-ratio animation). The march stops at
  1% transmittance and counts the rest as opaque, so the sun disc does not
  show through a cloud.
- Noise mips follow the pixel's footprint across the ray (distance × pixel
  angle), not the step length, which is much longer and blurred the shapes.
- Output per pixel: in-scattered light, transmittance, and the
  transmittance-weighted cloud distance (for reprojection and aerial
  perspective).

## Performance path

- Traced at window size ÷ the tier's divisor, rounded up, so the trace
  follows the window and render scale; nothing is a fixed size.
- **Resolve**: temporal accumulation at trace resolution. Each pixel's
  cloud point (at its cloud distance) is moved back by the cloud drift of
  the last frame and projected with last frame's unjittered view-projection.
  The history is clipped to the variance of the current 3×3 neighbourhood
  (Salvi 2016, γ = 1.25) in YCoCg, sampled with five-tap Catmull-Rom so
  the history does not soften when resampled every frame, and rejected
  off-screen or where the march limit moved by more than 10% (sky versus
  geometry, disocclusion). Only pixels with cloud in them take the drift;
  the sky behind does not move. The weather offset wraps by its tile, so the
  drift is taken the short way round. Later (2026-12-26): the box and the
  history take only pixels whose march limit is the pixel's own, which
  removed a pale line at the horizon; see `0057-horizon-line.md`.
- Each frame traces a different point of its pixel (R2 sequence), which the
  accumulation turns into antialiased cloud edges. The two resolved targets
  ping-pong by frame parity under fixed `TextureCache` labels (as Bevy's
  TAA does).
- Bind groups for all three passes are built in `PrepareBindGroups` only
  when every input exists (noise generated, images loaded, sky cubemap
  ready); a view without them skips the composite too, so the first frames
  never blend uninitialised targets over the scene. Camera turns therefore reproject exactly
  and moving clouds carry their history with them: no ghosting by
  construction, and the clip catches what the model misses (shape change,
  parallax inside the layer).
- **Composite**: full resolution, depth-aware upsample. The four nearest
  trace pixels are weighted bilinearly and by how close their march end is
  to this pixel's scene depth; with no compatible neighbour the nearest in
  depth is taken (Bavoil's nearest-depth upsampling). Terrain edges against
  cloud stay sharp.
- **Aerial perspective**: the cloud's light is attenuated by the
  atmosphere's transmittance to the cloud distance (transmittance LUT ratio)
  and the lost part is filled with the sky's own radiance in that direction
  (sky cubemap): `L = L_c T_ap + (1 − T_c) S (1 − T_ap) / (1 − T_sky)`,
  where T_sky is the transmittance of the whole path to space (S is the
  in-scattering of the whole path; only the part in front of the cloud
  counts). Rays below the horizon use the reversed path (cloud towards
  space through the eye). The LUT ratio is ill-conditioned for short,
  near-horizontal paths (it drew a bright line along the horizon from
  inside the layer), and the true effect over the first kilometres is a few
  percent, so it fades in between 1 and 4 km. Clouds near the horizon fade
  into the haze like distant terrain does. The height fog runs after the
  composite and covers sky pixels too, so low bases sink into the mist.
- **Sun, moon and stars** are drawn at depth 0 before the clouds; the
  composite multiplies the scene by the cloud transmittance, so they dim
  through thin cloud and vanish behind thick cloud with no extra pass.

## Cloud shadows (`shadows`)

The handoff asks for a top-down transmittance map sampled by the terrain and
grass materials. Bevy 0.20 has `DirectionalLightTexture` (feature
`pbr_light_textures`): a texture projected along a directional light and
multiplied into that light inside `apply_pbr_lighting`, which the terrain,
grass and every other PBR surface already call. So the map is made in the
light's own frame instead of top-down: each texel holds the transmittance
along the light direction through the layer. It is exact on slopes and at
any terrain height, and no material changes.

- One map per celestial light (sun, moon), centred on the camera and snapped
  to whole texels so it does not swim as the camera moves. The light's
  transform carries the translation and scale (half the map extent); Bevy's
  cascades use only its rotation. `tiled` is on, so outside the map nothing
  goes black.
- The fog samples the same maps in its own bind group, so sun breaks also
  move through the haze.
- (Superseded by 0014, step 10: the maps are now 4 km across, traced with
  the full density and blurred to the penumbra; the fog uses the maps' mean
  beyond them.) Each texel's transmittance is 16 samples of the shape
  density (no detail noise, finer than a texel) along its line from where it
  rises
  through the base to where it leaves the top, cut at 20 km for low suns.
  Below 0.02 sine of altitude a light casts no map. The light's rotation is
  now set alone in `celestial::lights` (`aim`), so the translation and scale
  written here survive.
- Overcast lowers direct light through the maps and raises ambient. The
  ground's global illuminance follows Kasten & Czeplak (1980), `1 − 0.75
  C^3.4` of the clear-sky global; the direct beam reaches the ground only
  through the gaps, `(1 − C)` of the clear direct on average, so the diffuse
  light is what remains. With `f_d` the clear-sky diffuse share (`0.12 +
  0.6 e^(−alt/8°)`, 1 below the horizon) the atmosphere's environment light
  is scaled by `(K(C) − (1 − C)(1 − f_d)) / f_d`, clamped to 0.2–6, and the
  fog's sky light by the same factor. At a 30° sun this is about 2× under
  full overcast: flat, shadowless light. At night it only dims (0.25×). The
  exposure meters the reduced global illuminance, as a camera would.
- Fallback: without binding arrays (`clustered_decals_are_usable` false) the
  light textures are not drawn; the ambient model still applies and a
  warning is logged.

## Budgets (`settings`)

`QualityLevels` gains a clouds tier with its own resource (`CloudQuality`),
so a change does not rebuild anything else. Per tier: trace divisor, primary
steps, light steps, shadow map size, history weight. Target at High: 2 ms or
less at 2560 × 1440.

Re-measured 2026-12-21 after handoff 04b (`0014-sky-realism.md`, step 13),
every feature on the same tier, broken preset, 13:00, looking 8° up into the
deck (the costliest view: rays cross the whole layer with gaps between
cells). GPU means over 600 frames after 300 warm-up frames, milliseconds.
"Clouds" is march + resolve + composite (with the high layer) + shadow maps
(with their penumbra blur). "Fog" is every fog pass, "sky" the atmosphere
LUTs, the sky draw and the ambient pass, "scene" the main opaque pass and
its prepass (mostly grass).

Budgets: High went from 72 to 60 steps in step 13, and the fine step from
1 % to 1.2 % of the distance on every tier.

| Tier   | trace | steps | light steps | shadow map |
|--------|-------|-------|-------------|------------|
| Low    | ¼     | 40    | 4           | 256²       |
| Medium | ⅓     | 56    | 5           | 512²       |
| High   | ½     | 60    | 6           | 512²       |
| Ultra  | ½     | 112   | 6           | 1024²      |

1920 × 1080:

| Tier   | march | resolve | composite | shadows | **clouds** | fog  | sky  | scene | GPU frame |
|--------|-------|---------|-----------|---------|------------|------|------|-------|-----------|
| Low    | 0.29  | 0.00    | 0.06      | 0.05    | **0.40**   | 0.27 | 0.23 | 1.80  | 3.4       |
| Medium | 0.45  | 0.01    | 0.06      | 0.10    | **0.62**   | 0.39 | 0.45 | 2.86  | 5.1       |
| High   | 0.85  | 0.02    | 0.06      | 0.10    | **1.04**   | 0.52 | 0.80 | 5.66  | 8.9       |
| Ultra  | 1.31  | 0.02    | 0.06      | 0.31    | **1.70**   | 0.78 | 0.97 | 7.63  | 11.9      |

2560 × 1440:

| Tier   | march | resolve | composite | shadows | **clouds** | fog  | sky  | scene | GPU frame |
|--------|-------|---------|-----------|---------|------------|------|------|-------|-----------|
| Low    | 0.41  | 0.01    | 0.13      | 0.06    | **0.61**   | 0.45 | 0.26 | 2.64  | 4.9       |
| Medium | 0.72  | 0.02    | 0.10      | 0.10    | **0.94**   | 0.64 | 0.49 | 3.79  | 6.8       |
| High   | 1.50  | 0.04    | 0.10      | 0.10    | **1.75**   | 0.90 | 0.84 | 6.58  | 11.1      |
| Ultra  | 2.33  | 0.04    | 0.10      | 0.32    | **2.79**   | 1.34 | 0.99 | 8.46  | 14.6      |

3840 × 2160 (the trace stops growing at the 1440p pixel budget; the
composite and the fog do not):

| Tier   | march | resolve | composite | shadows | **clouds** | fog  | sky  | scene | GPU frame |
|--------|-------|---------|-----------|---------|------------|------|------|-------|-----------|
| Low    | 0.41  | 0.01    | 0.22      | 0.06    | **0.70**   | 1.01 | 0.38 | 4.97  | 8.6       |
| Medium | 0.72  | 0.02    | 0.22      | 0.11    | **1.07**   | 1.45 | 0.60 | 6.35  | 11.1      |
| High   | 1.53  | 0.04    | 0.22      | 0.11    | **1.90**   | 1.99 | 0.97 | 8.99  | 15.6      |
| Ultra  | 2.33  | 0.04    | 0.22      | 0.32    | **2.91**   | 3.01 | 1.11 | 10.79 | 19.6      |

Under the overcast preset High costs 1.63 ms at 1440p and 1.75 ms at 4K.
The grass, not the sky, dominates the frame at every tier.

Time-lapse (broken, every two game hours): `docs/screenshots/04/`.

## Why not

- **The evroon crate**: newest supported Bevy is 0.18, fixed 1920 × 1080,
  drawn on the skybox without depth.
- **Bevy's `VolumetricFog` with a 3D density texture**: a box, lit only
  inside the shadow cascades (02b found the same wall).
- **A cloud pass inside the sky LUTs**: the sky-view LUT is low resolution
  and has no depth; clouds need their own parallax when flying.

## Later: the trace no longer knows the trees (2026-12-24)

- Seen by Cody: bright white specks round trees that stand against cloud,
  flickering, worst on the distant impostor trees; and the whole sky shaking.
- The shake was the trace's ray moving to a different point of its pixel
  each frame (removed: the ray goes through the pixel's middle).
- The specks were holes in the cloud. A trace pixel on a tree's edge ended
  its march at the tree, so the sky pixels beside the leaves got no cloud and
  showed the bright clear sky behind; under TAA the depth along the edge is
  different every frame, so the holes flickered and the resolve dropped its
  history there.
- Now a ray that climbs is marched as sky whatever stands in it, and only a
  ray that falls ends at the scene (the ground). The composite is a plain
  bilinear upsample in which each pixel decides for itself: on a surface a
  cloud farther than the surface is left off; on the sky, trace pixels that
  ended at the ground do not count. This replaces the depth-matched weights
  described under "Composite" above.
- Cost: rays behind trees and roofs are marched where they were skipped, at
  most what an open sky costs. Not measured.
- Known limit: rain haze under the cloud is not drawn in front of things
  that stand above the horizon line (it is still drawn in front of the
  ground). A cloud that a surface cuts through is all or nothing.
- The clouds still hopped to and fro, with the eye's sway on foot and with
  every turn of the free camera, and the high layer with them (measured in
  Cody's clip: 0.3 to 0.5 px a frame). The view ray was a point of the near
  plane less the eye, both in world metres through the inverse
  view-projection: a kilometre from the origin that difference is good to
  about a pixel. `CloudView::ray_from_clip` is now the inverse projection
  turned by the camera, without its place, and the ray is its direction.
  `sky::fog` still makes its ray the old way (`fog_resolve.wesl`); its haze
  is too smooth to show it.
