# 0014 — Sky, fog and cloud cost and realism

Stage 04b (handoff `docs/handoffs/04b-sky-realism.md`). The handoff names
this note `0011-sky-realism.md`; 0011 is the weather simulation, so it is
0014. It also says the stage runs before stage 05; stage 05 is already in, so
the cloud state now comes from `weather::WeatherState` and the presets live
in `weather::state::presets`.

Written before the code, from the code at `bc39353`, Schneider 2015 and
2017, and the Bevy 0.20.1 sources (`bevy_pbr/src/atmosphere/environment.rs`,
`bevy_pbr/src/light_probe/generate.rs`, `bevy_render/src/lib.rs`,
`bevy_pbr/src/render/pbr_lighting.wesl`). Measurements and outcomes are added
per step as the work lands.

## Constraints of the dev machine

- The monitor is 1920 × 1080 at 60 Hz. 1440p and 4K budgets are measured
  offscreen (`WORMWOOD_CAPTURE_SIZE`), as stage 04 did. The fullscreen
  stutter test runs at 1080p in a focused window; its GPU side is checked
  offscreen at 1440p as well.
- No reference photographs: `docs/reference/sky/` does not exist. Comparisons
  are against the art direction and the published measurements cited below.

## What Bevy 0.20 allows (read, not assumed)

- **Environment map order.** `AtmosphereEnvironmentMapLight` inserts an
  `AtmosphereEnvironmentMap` (the compute pass `atmosphere_environment`,
  inside `Core3d` after the prepass) and a `GeneratedEnvironmentMapLight`
  over the same cubemap. The filter (`downsampling_system`,
  `filtering_system`) runs in `Render` after `PrepareBindGroups` and before
  `RenderSystems::Render`, so before `Core3d`. The filtered light has always
  been one frame behind the sky.
- **Skipping the refresh.** Both passes run for every entity that has their
  bind-group component (`AtmosphereProbeBindGroups`, `GeneratorBindGroups`),
  re-inserted each frame in `PrepareBindGroups`. A render-world system
  ordered after that set and before `downsampling_system` can remove them on
  frames that should not refresh. The outputs are persistent images, so the
  last result stays bound. No fork.
- **A cloud-aware source.** `GeneratedEnvironmentMapLight::environment_map`
  is a plain handle. Pointing it at a second cubemap B, written by our own
  pass from the atmosphere's cubemap A, changes what the PBR ambient sees
  while A stays the clear sky the clouds and composite need.
- **Light textures.** Outside a non-tiled `DirectionalLightTexture` the light
  is zero, so the cloud shadow maps stay tiled; they are centred on the
  camera and the terrain never leaves them.
- **Aerial perspective.** The mesh view bind group carries only the
  transmittance LUT. `AtmosphereTextures` (public fields) holds the
  aerial-view LUT, which our passes can bind themselves. Bevy has no input
  that tells its aerial perspective about cloud cover.

## Step plans

**1. Judging tools.** `CloudFrame` gains `debug_view`; the march writes, in
place of the lit result: transmittance, optical depth towards the sun
(transmittance-weighted, log scale), direct light only, ambient only, step
count and (added for step 7) the view ray's optical depth. Grey views are
written opaque and bypass the composite's aerial perspective. Selected by
`WORMWOOD_CLOUD_VIEW` (any run). Captures gain an exposure offset in stops
(`WORMWOOD_CAPTURE_EV`, through a public `ExposureBias` in `sky::exposure`,
which step 9 can reuse), a quality override (`WORMWOOD_CAPTURE_QUALITY`) so
Cody's own `settings.ron` stays untouched, a frame count, and named shots
(`WORMWOOD_CAPTURE_SHOT`: `ground10`, `ground45`, `zenith`, `above`; `above`
holds the camera 300 m over the current deck top).

**2. Stutter.** A per-frame trace (`WORMWOOD_CAPTURE_TRACE=<csv>`: CPU frame
time, GPU total and every top-level pass) with the clock running. Then the
handoff's checklist in its order. Nothing is fixed until the spike is found.

**3. Fog.** A one-pixel-row "sky constants" pass, once per frame before the
clouds, computes what is the same for every pixel: the sky's mean radiance
and horizontal irradiance, each light's colour after the atmosphere, the
ground irradiance through the cloud gaps at the eye. The fog and the cloud
march read it with `textureLoad`. The phase lobes depend only on the view
ray, so they move out of the segment loop. The pass then splits: full
resolution keeps the closed-form transmittance and the ambient in-scatter
(a few segments, no shadow reads); the direct term (cascade and cloud shadow
reads) runs at half resolution, jittered, accumulated with reprojection
through its depth and a neighbourhood clip, and is upsampled against depth as
the cloud composite does. Light shafts need a beam: the direct term fades out
with the beam-to-diffuse ratio from the Kasten–Czeplak model, and its passes
are skipped once the fade reaches zero, so overcast pays nothing for it.

**4. Sky.** Ultra moves to the lookup-table sky with a larger sky-view table.
Ray marching stays only if the noon, sunset and twilight captures differ. The
environment map is generated on one frame and filtered on another (the
removal trick above), so neither cost lands every frame.

**5. Trace budget.** Each tier gets a pixel budget equal to its trace at
2560 × 1440; the trace scale is `min(1 / divisor, sqrt(budget / pixels))`,
so it never grows past that size and is independent of aspect ratio. The
passes already work in normalised coordinates; integer assumptions are
checked.

**6. Light under the clouds.** A small compute pass writes cubemap B from
the atmosphere's A: above the horizon `(1 − c(e)) A + c(e) L_base`, below it
A scaled by the cloudy global fraction. `c(e)` is the cover seen at
elevation e (gaps close towards the horizon). `L_base` is the deck's base
radiance from the march's diffusion model: sun and moon after the atmosphere
at the layer plus clear sky from above, through a slab of the deck's optical
depth (`T = 1 / (1 + K τ)`), with the ground–base bounce. Its level is then
normalised so the diffuse horizontal irradiance plus the beam through the
gaps equals Kasten–Czeplak's global; the model sets the colour and the
distribution, the measurement sets the level. The fog's sky light reads B
(the scale factor goes); the clouds' ambient reads the same constants. The
haze: Bevy's aerial perspective stays sun-lit under cloud, so the fog pass
carries the difference using the aerial-view LUT. Verified with the grey card
under overcast at 13:00 (`debug::calibrate` gains a weather and time).

**7. Deck structure.** The weather map's B channel becomes a 2D cell field
at about 1 km (Worley-like, equalised) and A a smoother thickness field.
Together they move each column's base down and top up in thick cells and
pinch thin ones, aiming at a factor of five in column optical depth. Density
rises with height and is reduced at the bottom (paper, slides 35 to 36). The
edge squeeze (tops falling to a fifth of the layer at field edges) gives way
to the local base and top meeting in the middle, so breaks are lens-shaped,
not flat slits.

**8. Fine detail.** A generated 128² curl-noise texture distorts the detail
lookup, more at the base. A second detail octave at four times the frequency
fades in within 3 km. The minimum fine step drops from 15 m to a few metres
near the eye.

**9. Lighting.** Cone-spread light samples (six offsets, the last far),
then a retune with the debug views, then the exposure check at −1 and −2
stops; a weather-keyed bias (at most −0.7 stop at full cover, through
`ExposureBias`) only if structure is lost in the tone curve.

**10. Shadows.** Maps 4 km across (7.8 m texels on High). The shadow march
uses the full density. A separable blur sized to the solar penumbra
(0.0093 × path length from the deck to the ground) softens it. Beyond the map
the fog falls back to the mean transmittance for the cover.

**11. High cloud.** A procedural 2D layer (cirrus streaks along the wind
aloft, altostratus sheets) at 7 km, drawn in the cloud composite at full
resolution behind the volumetric layer's transmittance, lit through the
atmosphere at its height, scrolled by the wind at its height. Cover per
preset: a new `WeatherState` field.

**12. Grass.** After step 6, recheck the blades' ambient transmission and AO
under fully diffuse light; any remaining correction is a small weather-keyed
grade in `settings.ron`.

## Outcomes

**1. Judging tools.** Built as planned. Captures for comparison render
offscreen at 1920 × 1080 on High and are stored as JPEG (quality 92, no
chroma subsampling, about 0.25 MB each against 1.5 MB as PNG), sixty per
set. The "before" set is `docs/screenshots/04b/before/`
(`<preset>_<hhmm>_<shot>.jpg`). It shows what the review said: an even white
overcast at the zenith, smooth blobs from above the deck, blue-grey grass
under cloud. The view-depth view is nearly uniform across a broken deck.

**2. Stutter: not reproduced, nothing fixed.** Per-frame traces of CPU frame
time and GPU passes (`WORMWOOD_CAPTURE_TRACE`), clock running, focused window,
release build, no frame above twice the median in any of: borderless 1080p
vsync off (600 frames, CPU 25.8 / GPU 15.5 ms median) and on (25.3 / 15.0),
exclusive fullscreen (24.8 / 14.4), and Cody's own setup, windowed 1600 × 900
vsync off (1200 frames, 22.8 ± 0.7 ms, max 29.2, after step 3). No period in
the frame times (autocorrelation below 0.3 at every lag). The checklist:

- Pacing: no spike focused, vsync on or off. 1440p could not be tested on
  screen (the monitor is 1080p); offscreen 1440p runs show none either.
- Video memory: 6.35 of 12.2 GB in use on Ultra. Not the cause.
- Each Ultra setting alone from High (median CPU / GPU ms, 400 frames):
  High 16.0 / 9.9; fog 18.9 / 12.6; textures 16.1 / 10.0; shadows 16.4 /
  10.0; grass 22.2 / 12.0; clouds 16.6 / 10.5. Three CPU-only 48–53 ms frames
  appeared in these runs (textures twice, clouds once) and did not recur in a
  600-frame Chrome trace of the same setup.
- `ROTATION_STEP`: the shadow maps are redrawn every frame whether or not the
  light turned, so a step costs nothing. The handoff's "eight times a second"
  assumed 0.25°/s; the clock runs at 3× (an 8-hour day), 0.0125°/s, a step
  every 2.4 s.

A Chrome trace (`--features trace`) of Ultra shows the main thread waiting on
the render thread, which waits for a swapchain image: the frame is GPU-bound
at about 24 ms while the timed passes sum to 14 ms. The rest is mostly the
shadow-map draws, which Bevy records outside the `per_view_shadow_pass`
timestamps, so the capture's GPU total under-reports Ultra. Grass on Ultra
alone adds 6.2 ms of frame time for 2.1 ms of timed GPU work.

What Cody sees is most likely the frame rate itself: about 40 fps on a 60 Hz
panel, so frames stay up for one or two refreshes unevenly (with vsync) or
tear (without). That is judder at a steady frame time, not a spike, and no
code change smooths it. It shrinks with the cost cuts in steps 3–5 (fog
alone saves 3 ms on Ultra at 1440p). If Cody can name what stutters (camera,
clouds, shadows) and how often, the trace tooling is in place to follow it.

**3. Fog.** Built as planned, in one pass rather than three measured
sub-steps. 2560 × 1440, 13:00, broken, ground looking 10° up, 120 frames:

| tier  | before (`height_fog`) | after (`sky_ambient` + `fog_direct` + `fog_resolve` + `height_fog`) |
|-------|------|------|
| High  | 2.58 ms | 0.82 ms (0.60 direct at half resolution, 0.20 full-res ambient, 0.02 resolve) |
| Ultra | 4.30 ms | 1.25 ms (1.02 direct, 0.21 ambient, 0.02 resolve) |

`sky_ambient` (the 12-texel constants row) stays under 0.01 ms. When the
beam is weak against the diffuse light (overcast, dawn), the direct passes
are skipped: at 07:00 clear the fog costs 0.07 ms against 0.51 ms. The
image against the committed shaders at the 02b views (07:00, 13:00, 17:30,
1600 × 900): mean absolute difference under 0.5 / 255 per channel. Frame to
frame difference with the clock stopped is unchanged (1.47 → 1.50 / 255,
most of it grass and TAA), so the jittered half-resolution term does not
flicker. Moving-camera ghosting could not be checked unattended (the capture
camera is fixed); the resolve rejects history on a 10 % change in ray
length.

**4. Sky.** Ultra now uses the lookup-table sky with a 768 × 384 sky-view
table (High 512 × 256) and High's aerial-view table (48 × 48 × 32, 16
samples). The ray-marched and table skies are indistinguishable on Ultra at
13:00, 18:00 (sunset) and 18:36 (twilight): mean pixel difference under
2.4 / 255, frame means within 0.6 / 255, no visible change in the horizon
gradient. So ray marching was removed rather than kept as an option. A
64 × 64 × 32 aerial table buys nothing here: it reaches 4 km and the world
is 512 m, where the fog does the haze.

The image-based light is refiltered on alternate frames
(`sky::atmosphere::environment`): the filter's bind groups are removed after
`PrepareBindGroups` on odd frames, so Bevy's downsample and filter passes
skip and the last filtered maps stay bound. The sky cubemap that the clouds
and fog read is still written every frame. Frame-to-frame difference with
the clock stopped is unchanged (1.49 / 255).

2560 × 1440, 13:00, clear, 8° up:

|                      | before | after |
|----------------------|--------|-------|
| Ultra `render_sky`   | 3.25 ms | 0.09 ms |
| Ultra `atmosphere_luts` | 0.94 ms | 0.86 ms |
| High `atmosphere_luts` | 0.66 ms | 0.68 ms |
| Ultra sky above High | 3.4 ms | 0.18 ms |
| Light-probe filter (every tier) | 0.67 ms | 0.34 ms |

The capture's GPU accounting was also wrong for skipped passes: Bevy hands
over one frame's timings at a time, not on every frame (about one frame in
three at 1440p), and the store keeps a pass's last value when it did not
run. The capture now counts only frames with fresh timings, and within them
only passes stamped with that frame's instant; the per-frame trace leaves
the GPU cells empty elsewhere. Means taken before this change are still
fair (stale values sample the same distribution), but the per-frame GPU
column of the step 2 traces repeated values, so only its CPU column is
evidence there.

**5. Trace budget.** Each tier keeps its divisor for windows up to
2560 × 1440 and gains `trace_pixels`, the pixels that divisor traces there
(High and Ultra 1280 × 720). Above it the trace is scaled down by area to
the budget, aspect ratio kept (`CloudBudget::trace_size`, tested at 4K and
5120 × 1440). The march reads depth at one point per trace pixel and the
resolve and composite sample in normalised coordinates, so non-whole ratios
need no other change. High, 13:00, broken, 10° up (march + composite +
shadows + resolve):

| window | before | after |
|--------|--------|-------|
| 2560 × 1440 | 1.84 ms | 1.82 ms |
| 3840 × 2160 | 3.43 ms | 1.93 ms |

Under 2.0 ms at 4K without a rotating subset. Cloud edges at 4K, downscaled,
match the 1440p capture (sky mean difference 1.3 / 255).

**6. Light under the clouds.** Built as planned, with three changes found
on the way.

- *Cubemap B.* An observer on `Insert<GeneratedEnvironmentMapLight>` keeps
  the atmosphere's cubemap (A) in `SkyMaps` and points the light at B,
  which `sky_under_clouds` writes after the constants pass. Bevy filters B on
  its next refresh, one or two frames later. The clouds, their composite and
  the constants keep reading A; the old intensity scale
  (`light_under_clouds`, up to 6×) and the fog's `sky_light_scale` are gone.
- *Level.* The base radiance is set so that the diffuse light under the
  deck, plus the beam through the gaps, matches Kasten–Czeplak. Matching it
  with a beam of `(1 − C)` left the grey card 2 to 10 % low and different
  morning and evening, because the shadow maps pass more or less than
  `1 − C` where the deck is thin. The beam is now the shadow maps' mean
  transmittance over 64 points within 1 km of the eye, so the ground's
  mean is Kasten–Czeplak's for the clouds actually drawn. A side effect:
  under the clear preset (6 % cover) a sunlit card reads 1.15 of the table,
  because the sunlit cloud bases add light while shadowed ground gets less.
  That is the cloud enhancement pyranometers record; the area mean is
  unchanged.
- *Colour.* The model's colour (light on top of the deck: sun through the
  haze plus clear sky) left the card under overcast 20 % warm, the same as
  under a clear sky at 30° (26 %, about 5500 K against this renderer's D65
  white, which is right for sun plus sky). Real overcast light is about
  6500–7000 K. A per-channel estimate of the light trapped between the deck
  and the air above it brought it to 13 % and went magenta at low sun, so it
  was dropped. The colour now moves from the model's towards neutral with
  the square of the cover: the model sets it for a thin sunlit deck, the
  measurement for a full one, as Kasten–Czeplak sets the level.
- *The march* now reads the clear-sky irradiance and each light at the eye
  from the constants (nine cubemap reads and four transmittance-table reads
  fewer per trace pixel) and runs after the constants pass.
- *Haze.* Bevy's `render_sky` lays the clear sky's aerial perspective, lit
  by an unshadowed sun, over the terrain before our fog runs, and cannot be
  told about the cover. The fog composite samples the same aerial-view table
  (`AtmosphereTextures` is public) and replaces that share with one dimmed
  to the cloudy global fraction and turned towards the colour of the sky
  under the clouds as the cover closes. The direct fog term already reads
  the cloud shadow maps.

Grey card (`WORMWOOD_CALIBRATE_WEATHER`, grading off; ratio to the table
illuminance × Kasten–Czeplak, and (max − min) / mean of R, G, B):

| preset | sun | level | colour spread |
|--------|-----|-------|---------------|
| overcast | 30° (13:00) | 0.981 | 0.0 % |
| overcast | 15° | 0.950 | 2.1 % |
| low overcast | 30° | 0.981 | 0.0 % |
| broken | 30° | 0.93 (card in shadow) | 4.4 % |
| clear | 30° | 1.15 (card in sun) | 26 % |

The level steps are 8-bit readings (about 1 % apart). Costs at 1440p:
`sky_ambient` 0.05 ms (the shadow-map means), `sky_under_clouds` under
0.02 ms; fog and clouds unchanged. Grass under overcast and broken cloud is
olive instead of teal; distant terrain fades into grey.

**7. Deck structure.** Built as planned, with two changes found on the way.
The weather map's B is a periodic Worley field (1 − F1, cells 1024 m) and A
a two-octave thickness field; both are equalised. Their mix sets each
column's thickness (20 % of the layer in the thinnest lanes, all of it in the
thickest cells), and at a field's edge base and top meet at 45 % of the
column, so breaks are lens-shaped. Liquid water grows with height above the
*local* base, in metres, as in adiabatic ascent, so a column's optical depth
goes as its thickness squared, and one gain (3.3) keeps the deck's median
where it was.

- *Bases stay low.* Raising thin columns' bases by 40 % of what they lose hung
  the thick cells below the deck as smooth domes (mammatus, not
  stratocumulus). The condensation level is nearly even across a deck, so the
  base now takes 10 % of the loss and the top the rest: tops dome, bases stay
  flat, and from below thick cells read as darker patches between bright
  thin lanes.
- *The view-depth view* broke off where transmittance fell under 1 %, which
  capped it at an optical depth of 4.6. It now marches on in that view
  only.

Column optical depth, view-depth view from 8 km straight down, 13:00:

| preset   | p10 | p50 | p90 | p90 / p10 |
|----------|-----|-----|-----|-----------|
| overcast, before | 11.7 | 14.9 | 18.0 | 1.5 |
| overcast, after  | 4.8 | 14.5 | 21.9 | 4.6 |
| broken, before (cloud only, p50 / p90) | | 6.0 | 8.0 | |
| broken, after | | 6.7 | 15.9 | |

High, 2560 × 1440, 10° up: `cloud_march` 1.63 → 1.31 ms (broken) and
1.38 → 1.26 ms (overcast), because empty space over thin columns is
skipped. The cells are still smooth, regular ovals; step 8 breaks them up.
Captures gain `WORMWOOD_CAPTURE_RAW=1` (neutral grading, no bloom, grain,
vignette, tonemapping or dither) for reading debug views as numbers.

**8. Fine detail and edges.** The plan's three parts are in, and three more
came out of Cody's note that cloud edges looked squared off and not puffy.

- *Curl noise* lives in the detail volume instead of a 2D texture: its three
  Worley octaves are combined into R at generation, and G, B, A hold the curl
  of three Perlin fields (two cells per tile, swirls of about 100 m). No new
  binding. The detail lookup is displaced by 0.12 tile (48 m) at a column's
  base and 0.04 at its top; the displacement fades out as a sample's
  footprint passes 6 to 10 m (about 4 to 6 km away on High, and all of the
  light march), where it is under a pixel, and the lookup is skipped.
- *Near octave.* The detail volume again at four times the frequency
  (3 m voxels), weight 0.3, fading in as the footprint falls from 5 to 2.5 m
  (about 3 km to 1.5 km on High at 1440p). Keyed to the footprint, not the
  distance, so it follows resolution.
- *Fine step.* The fine march's floor is 4 m (was 15 m); coarse probes keep
  15 m. It costs nothing measurable from the ground.
- *Sharp rims.* The transmittance view showed why edges read as blur: the
  density of thresholded noise climbs over 100 m or more, so a cloud's rim
  was a wide translucent ramp and the detail erosion had nothing to carve.
  Density now steps up by 0.35 within 0.06 of zero (not in the lowest third
  of a column, so bases stay soft), and the noise's variation rides on the
  step. A first version that lifted thin density to a floor flattened the
  shape noise inside the cloud and left the column cells as hard ovals.
- *Erosion acts on the density before the column gain.* Step 7 multiplied
  the coarse density by its gain before the erosion and the 0-to-1 clamp, so
  views were clamped and barely eroded while the light march and shadow maps
  were not clamped. The gain (now 2.5) is applied after the erosion in both.
  Erosion strength is 0.5 and is reduced by up to 60 % with the preset's
  fill, so a closed deck's thin lanes do not open to the sky.
- *Cells.* The weather map's cell field is bent by a domain warp (0.45 cell)
  and uses a smooth minimum, so cells are irregular with rounded lanes; the
  thickness contrast drops from 2.0 to 1.4 and the cells and the smooth field
  weigh the same, because the higher contrast clamped into flat plateaus.

Column optical depth as in step 7 (cloud fraction is the share over 0.5):

| preset   | cloud fraction | median in cloud | p90 / p10 |
|----------|----------------|-----------------|-----------|
| overcast, before 04b | 1.00 | 14.9 | 1.5 |
| overcast, after      | 1.00 | 13.6 | 4.3 |
| broken, before 04b   | 0.82 | 6.3 | |
| broken, after        | 0.80 | 5.8 | |

High, 2560 × 1440, 13:00, 10° up, all four cloud passes: broken 1.97 ms
(march 1.79), overcast 1.77 ms (march 1.59). The near octave and the curl
lookup cost about 0.12 ms each; the sharp rims save 0.4 ms (rays stop at an
opaque rim instead of crossing a ramp); the light march reads the detail
volume on its first step only (the second, 80 m, sees a nearly flat mip).
At 3840 × 2160 the march is unchanged (1.87 ms before the last two cuts)
and the composite is 0.17 ms.

Still open for step 9: lobes are evenly lit, so rounded rims read less
puffy than they are, and the overcast top is featureless from above. A
vertical streak a few pixels wide shows in the `above` shot where the ray
grazes the top of a near cloud; it predates this handoff.

**9. Lighting.** The debug views put the fault in the sun's diffuse term,
not in the balance of terms or the tone curve: the direct share carried
almost all of the image, and every surface got the same light whichever way
it faced.

- *Cone samples.* The six light samples keep their doubling distances
  (20 m to 1.9 km) and are spread across a cone of half-width 0.25 per unit
  distance (fixed kernel, the first on the axis, the far one close to it).
- *Flux that enters the cloud.* The two-stream term gave the lit face a
  radiance of E / π for a beam of irradiance E at any elevation. A level
  deck receives E sin(elevation): at 13:00 in mid-October (30°) the deck was
  twice too bright, top and base. The diffuse share of each light is now
  multiplied by the flux that feeds it: the layer's sin(elevation) inside
  the cloud; the whole beam in the lit skin, where the first light sample
  finds nothing sunward; less than the layer's share where much denser cloud
  lies sunward (a face turned away). The measure is the density one light
  step sunward against the density at the sample, which the light march
  already has, so it costs no lookups. The skin's optical thickness shrinks
  with the sun's elevation by itself, so a level top still dims as the sun
  drops while sun-facing flanks stay bright.
- *Check against the ground light.* Under the overcast preset at 13:00 the
  deck's base now works out at about 0.063 of the beam's irradiance per π
  (sun through the slab 0.039, sky from above 0.015, ground bounce 0.009)
  against 0.057 from Kasten–Czeplak, which step 6 uses for the ground; the
  old lighting gave about 0.10. The drawn deck and the light it sheds now
  agree within about 10 %.
- *Exposure.* Overcast, green channel, 5th to 95th percentile of the sky:
  from the ground 32 / 255 at normal exposure, 39 at −1 stop, 40 at −2; from
  300 m above the deck 10, 16 and 18. From the ground the tone curve costs a
  fifth of the contrast, and a stop of bias would buy back less than that
  at full cover while darkening the ground, so no weather-keyed bias was
  added. Above the deck the top is near white and does lose structure in
  the shoulder; that view is not reachable in play.

Result: bases under thick cloud are grey against bright thin lanes and
rims; scattered cumulus has lit lobes and shaded bases; at 17:00 flanks
towards the sun are bright and the top is modelled from above. High,
2560 × 1440, 13:00, 10° up, four cloud passes: broken 2.03 ms (march 1.86),
overcast 1.84 ms. Broken is 0.03 ms over the target; step 13 settles it.

**10. Cloud shadows.** Built as planned.

- *Size.* The maps cover 4 km around the camera instead of 24 km: 7.8 m
  texels at 512 (Medium, High), 3.9 m at 1024 (Ultra), 15.6 m at 256 (Low),
  against 47 m on High before.
- *March.* 16 samples of the full density (shape and detail) per texel. The
  noise is read at the texel's footprint, not the step's, so the edges keep
  their detail and neighbouring texels stay coherent; at 10 m the medium
  skips its curl and near-octave lookups.
- *Penumbra.* Two blur passes (13 taps each, through two scratch textures)
  apply a Gaussian with the standard deviation of a disc
  0.0093 × base / sin(elevation) across: 15 m under an 800 m base at 30°,
  wider at low sun, capped at four texels of standard deviation. The map
  lies across the light, so the disc is round in it.
- *Beyond the map.* Bevy's light-texture lookup either wraps or returns
  black outside the texture, and cannot be given a fallback without a fork,
  so the maps stay tiled for the lighting; all terrain lies inside them. The
  fog's own lookup reaches 20 km: over the outer sixth of the map it blends
  to the maps' mean transmittance around the eye (a new texel of the sky
  constants, 64 points within 1 km), which is the mean for the cover as
  drawn, so far haze is evenly dimmed instead of repeating a 4 km tile.

Scattered cloud, 12:00 and 14:00, from 250 m above the terrain: the shadow
edge was a smooth ramp about 100 m wide and is now a lobed outline a few
metres soft. High at 1920 × 1080: `cloud_shadows` 0.05 → 0.09 ms,
`sky_ambient` 0.04 → 0.06 ms, `fog_direct` unchanged within noise (0.39 →
0.41 ms). Ultra's 1024² map costs 0.25 ms.

*What an 8 km map will need.* Twice the edge at the same texel means four
times the texels: 1024² on High for 7.8 m (about 0.35 ms at today's cost per
texel), 2048² on Ultra. That is too much to redraw whole every frame; the
cheaper routes are to redraw a quarter of the map per frame (the clouds move
under 15 m/s, a texel or two a frame) or to nest a coarse 8 km map around
the fine 4 km one and choose per lookup, which Bevy's single light texture
cannot do: the terrain shader would have to sample the maps itself, as the
fog does. Whichever is chosen, all terrain Bevy lights must lie inside the
map, because its lookup has no fallback.

**11. High cloud.** Built as planned, in the cloud composite (full
resolution, sky pixels only).

- *Weather.* `WeatherState::high_cloud` is the layer's cover, set per preset
  (0.2 clear, 0.25 scattered, 0.35 broken, 0.5 overcast, 0.9 rain). It moves
  with `weather::wind::wind_high`: 2.5 times the gradient wind and veered
  20° further than the low cloud's wind, so the two layers cross.
- *Pattern.* No new texture: the weather map's uniform noise fields are read
  in the frame of the wind at 7 km, stretched five times along it, so they
  become fibres (60 × 12 km per repeat) with strands in them (20 × 4 km),
  inside patches (600 × 300 km) whose pattern also bends the fibres across
  the wind. The frame slides along the wind (travel wrapped at 600 km, a
  whole number of every period). Below a cover of 0.45 the layer is cirrus
  (optical depth up to 0.3); by 0.85 it has merged into an altostratus sheet
  (up to 1.5) that keeps the streaks as texture. The map has no mips, so
  each lookup fades to its mean as a pixel's footprint on the layer passes
  its feature size (towards the horizon).
- *Light.* A thin layer: the share of the view path it scatters, times each
  light's irradiance after the atmosphere at 7 km (four new texels of the
  sky constants, so a sun below the ground's horizon still lights it, red)
  and an ice phase function that turns even as the path thickens, plus the
  clear sky's irradiance. Aerial perspective as for the volumetric layer,
  over the distance to the shell (up to 300 km at the horizon).
- *Order.* Its light is added through the volumetric layer's transmittance
  and its own transmittance dims what is behind it: the sky, the sun's disc,
  the stars.
- *Not done.* The layer does not dim the ground's light: under a closed
  altostratus sheet the sun's disc is veiled but the ground and the low
  clouds are lit as under a clear sky. The presets with a thick sheet (rain,
  thunderstorm) have a closed low deck that hides it.

`cloud_composite` on High, 13:00: 2560 × 1440 0.08 → 0.13 ms, 3840 × 2160
0.17 → 0.26 ms, so the layer costs 0.05 and 0.10 ms.

### 12. Overcast grass

No grading change was needed, so `render::grading` has no weather-keyed
adjustment and `settings.ron` no new values.

- *Card.* Recalibrated after steps 7 to 11 (`WORMWOOD_CALIBRATE`, grading
  off): overcast and low overcast read 0.981 of Kasten–Czeplak at 30° with
  0.0 % colour spread, 0.95 at 15° with at most 2.1 %. Clear is unchanged
  (26 % at 30°, the sun's own colour).
- *Grass.* Looking down at the sward at 13:00 (`WORMWOOD_CAPTURE_VIEW=200,-20`,
  near third of the frame, mean sRGB): overcast 70 / 66 / 53 graded and
  68 / 62 / 49 ungraded, clear 64 / 57 / 44 and 64 / 55 / 42. Under overcast
  the grass is a little brighter than under a clear sky (auto exposure) and
  less warm (blue to green 0.81 against 0.78): olive, neither dark nor blue.
  The blue cast of the handoff was the sky's light before step 6.
- *Transmission.* The blade material sets
  `STANDARD_MATERIAL_DIFFUSE_TRANSMISSION`, and with it Bevy adds the
  environment map's diffuse light for the reversed normal, unoccluded, times
  the transmitted colour (`pbr_functions.wesl`). Ambient light does reach
  the back of the blade.
- *Occlusion.* 0.5 at the root rising to 1 at 80 % of the blade's height,
  times 40 % of the texture's occlusion. It applies to the ambient light of
  the lit face only. Left as it is: under all-diffuse light it is what
  keeps the sward's depth.
- *Calibration tool.* The first reading of a run was taken 24 frames after
  startup, before the sky and cloud pipelines had compiled, and read 0 or a
  blue card (the 30° morning row). The first step now waits 300 frames.

### 13. Budgets

Tables for every tier at 1080p, 1440p and 4K are in `0009-clouds.md`.

With the detail, lighting, shadow blur and high layer of steps 7 to 11, High
measured 2.00 ms at 1440p and 2.14 ms at 4K (broken, 8° up). Two changes
brought it under the line:

- High's primary steps 72 → 60. Alone this saved only 0.06 ms: most of the
  march is lit samples, not probes.
- The fine step 1 % → 1.2 % of the distance from the eye, every tier
  (0.13 ms on High). 1.4 % saved nothing more: past about 12 km the fine
  step is already capped by the coarse one.

Against the same view at the old settings the picture differs by 1.7 / 255
on average from the ground and 0.14 / 255 from above the deck.

| target | measured |
|---|---|
| fog, High, 1440p ≤ 1.0 ms | 0.90 |
| fog, Ultra, 1440p ≤ 1.5 ms | 1.34 |
| Ultra sky within 0.3 ms of High | 0.99 against 0.84 |
| clouds, High, 1440p ≤ 2.0 ms | 1.75 (overcast 1.63) |
| clouds, High, 4K ≤ 2.0 ms | 1.90 (overcast 1.75) |
| Ultra, no frame above twice the median over 60 s | 4000 frames, 90 s, release, borderless 1080p, clock running: median 22.5 ms, p99 24.6, max 27.6 |
| overcast card at 30°, grading off | level 0.981, colour spread 0.0 % |

The "after" set is `docs/screenshots/04b/after/`, same sixty views as
`before/`.

Still visible in the captures:

- From above the deck (`*_above`), faint arcs of constant distance in the
  near cloud tops (the fine step's rings, not fully hidden by the jitter)
  and the thin vertical streak where a ray grazes a near top.
- The overcast zenith is darker and greyer than before but still nearly
  even: the base's variation in optical depth (4.3 times between the 10th
  and 90th percentile) shows as broad soft shading, not as the ragged
  structure of a real stratocumulus base.
- Fog at 4K is 2.0 ms on High and 3.0 ms on Ultra; the handoff set its
  target at 1440p only.
