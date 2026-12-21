# Handoff 04b — Sky, fog and cloud cost and realism

Runs after stage 04 and before stage 05. Read `CLAUDE.md` and
`docs/art-direction.md` first; the standing rules (git identity and
subject-only commits, license header, categorized layout, CC0 textures, verify
APIs against Bevy 0.20 before writing) apply here unchanged.

Goal: bring fog and sky under the cost of the clouds, remove the Ultra
stutter, hold the cloud budget at 4K, and make the clouds and the light under
them read as a photograph of a northern autumn sky. Cody's verdict on stage
04: "the clouds and sky do not look photorealistic enough."

This handoff was written from a review of the code at `3745f40` and of
`docs/screenshots/04/broken_0800.png`, `_1200.png` and `_1600.png`. File and
line references below are to that commit. Nothing here was measured on the dev
machine; every cause marked **likely** must be confirmed before it is fixed.

## What the review found

Performance:

- **Fog does per-pixel work that is the same for every pixel.**
  `assets/shaders/sky/fog.wesl` calls `sky_light()` in the fragment shader: 19
  cubemap reads whose result does not depend on the pixel. The `arriving`
  light colours and `ground_irradiance` are also per-frame values computed per
  pixel. Inside the segment loop, `direct_source` evaluates three
  Henyey-Greenstein lobes per light per segment, although the phase depends
  only on the view ray and is constant along it.
- **Fog marches at full resolution.** High runs 24 + 8 segments per pixel,
  Ultra 40 + 12, each with a cascade shadow read and a cloud shadow read.
  `0002b-fog.md` measured 0.82 ms on High at 1600 x 900; 1440p has 2.56 times
  the pixels, which accounts for most of the 2.6 ms now reported.
- **Ultra's sky cost is the ray-marched mode.** `settings_for` in
  `src/sky/atmosphere/mod.rs` sets `AtmosphereMode::Raymarched` with 32
  samples on Ultra only. `0005-sky.md` measured it at 1.12 ms at 1600 x 900,
  which scales to about 2.9 ms at 1440p. The environment map adds about
  0.65 ms on every tier because Bevy rebuilds it each frame.
- **The cloud trace divisor is fixed per tier** (`update_views` in
  `src/sky/clouds/render/mod.rs`, `size.div_ceil(divisor)`), so the march cost
  grows with the window: 1.56 ms at 1440p and 3.1 ms at 4K on High.
- **Nothing in the project's own code runs on a 20-frame schedule.** The
  stutter is not explained by reading the source. See step 2.

Realism, from the screenshots and the code:

- **The deck is a featureless near-white sheet.** The layer has a flat base
  and a flat top (`height_gradient` in `medium.wesl`), and the only variation
  is 3D noise inside it. Summed through 800 m, 3D noise averages out, so the
  optical depth of the column is almost the same everywhere and the base has
  no light and dark cells. Real stratocumulus varies in thickness.
- **Too little fine detail for clouds this low.** The shape noise is 25 m per
  voxel and the detail noise 12.5 m. With a base at 600 to 800 m (180 m for
  low overcast) and from above the deck, that reads as smooth blobs. There is
  no curl-noise distortion; the Horizon paper uses a 128^2 curl texture to
  break up the detail noise.
- **Light under cloud is clear-sky blue.** `light_under_clouds` in
  `src/sky/clouds/shadows/mod.rs` scales the atmosphere's clear-sky
  environment map by one number (up to 6). The level is right; the colour is
  blue sky. That is why grass under overcast reads dark and blue, and why the
  fog's sky light and the distant ground band are blue-grey under a white
  deck. This is a lighting fault, not a grading one.
- **Cloud shadow texels are 47 m.** `HALF_EXTENT` is 12 km and the map is
  512^2 on High (1024^2 on Ultra: 23 m). The world is 512 m across. Adding
  detail noise to the shadow march cannot help at that texel size.
- **Gaps look like flat slits.** Near the horizon the breaks have straight,
  hard outlines. Likely the squeeze of the height gradient to a fifth of the
  layer at field edges (`coarse_density`), seen edge-on over a perfectly flat
  base.
- **One layer only.** The Horizon paper draws alto and cirro cloud as 2D
  scrolling textures above the volumetric layer. There is none here.
- **The sky sits on the tone curve's shoulder.** Exposure meters the ground.
  A uniform overcast sky is about 2.5 stops above mid-grey, where AgX
  compresses contrast, so whatever structure the deck has is flattened.

## Read first

- "The Real-Time Volumetric Cloudscapes of Horizon Zero Dawn" (Schneider and
  Vos, SIGGRAPH 2015), in full, with the speaker notes:
  <https://advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf>.
  Note what stage 04 left out: the curl noise (slides 33, 37), cone-shaped
  light samples (slide 83), the 2D high clouds (slides 73, 86, 87), density
  increasing with height and reduced at the bottoms (slides 35, 36), and
  updating 1 of 16 pixels per frame (slides 92, 93).
- "Nubis: Authoring Real-Time Volumetric Cloudscapes with the Decima Engine"
  (Schneider, SIGGRAPH 2017) for the revised density remap and lighting.
- `docs/decisions/0002b-fog.md`, `0005-sky.md` and `0009-clouds.md`.
- Bevy 0.20 source: how `AtmosphereEnvironmentMapLight` feeds
  `GeneratedEnvironmentMapLight`, whether the filtering can run less often
  than every frame, and what `AtmosphereMode::Raymarched` changes in the sky
  draw. Do not fork Bevy.

Write the design to `docs/decisions/0011-sky-realism.md` before coding, and
copy this handoff to `docs/handoffs/04b-sky-realism.md`.

## Work

Measure everything at 2560 x 1440 with `WORMWOOD_CAPTURE`, same view and
settings as the table in `0009-clouds.md`, unless a step says otherwise.

1. **Judging tools.** Add a debug view selector to the cloud march (off in
   normal play): transmittance only, optical depth towards the sun, direct
   light only, ambient only, step count. Add a capture option that offsets
   exposure in stops. Add fixed capture views: ground looking 10 and 45
   degrees up, straight up, and from 300 m above the deck looking 20 degrees
   down. Capture all five presets at 08:00, 13:00 and 17:00 as the "before"
   set in `docs/screenshots/04b/before/`. If `docs/reference/sky/` holds
   photographs (see manual steps), use them for every comparison below; if
   not, continue and say so in the report.
   Commit: `add cloud debug views`
2. **Ultra stutter.** Reproduce it first: focused window, exclusive or
   borderless fullscreen, 1440p, Ultra, clock running at 1x. Log per-frame CPU
   time and per-pass GPU time for 600 frames and find which one spikes. Check,
   in this order:
   - Frame pacing. `0005-sky.md` records the compositor flipping an unfocused
     window between uncapped and 60 Hz. Confirm the spike exists with the
     window focused and with vsync both on and off.
   - Video memory. Ultra sets `max_texture_size` to `u32::MAX` and 4096^2
     shadow maps with four cascades. Compare memory in use with the card's
     budget; if it is over, that is the cause.
   - Each Ultra-only setting on its own, starting from High: ray-marched sky,
     texture size, shadow tier, grass tier, cloud tier.
   - The sun light's stepped rotation (`ROTATION_STEP` in
     `src/sky/celestial/lights.rs`), which changes the shadow cascades about
     eight times a second at 1x.
   Fix the cause. Do not hide it by smoothing frame time. Record what it was.
   Commit: `fix ultra stutter`
3. **Fog cost.** In this order, measuring after each:
   - Move `sky_light()`, the `arriving` colours and `ground_irradiance` out of
     the per-pixel path: compute them once per frame and pass them in.
   - Hoist the phase terms out of the segment loop.
   - Split the pass. Full resolution keeps transmittance (already closed
     form) and the ambient in-scatter with a few segments and no shadow reads.
     The shadowed direct term (the light shafts) moves to a half-resolution
     target, jittered and accumulated over frames, then upsampled against
     depth the way `composite.wesl` upsamples the clouds.
   - Skip the direct term entirely when no light that casts shadows is
     bright enough to show shafts.
   Targets: 1.0 ms on High, 1.5 ms on Ultra. The 07:00, 13:00 and 17:30
   captures from stage 02b must match their originals; no banding, no wall,
   no flicker when the camera moves.
   Commit: `cut fog cost`
4. **Sky cost.** Put Ultra on the lookup-table sky with a larger sky-view
   table, and compare against the ray-marched captures at noon, sunset and
   twilight. Keep the ray-marched mode only if a difference is visible, and
   then only as an opt-in setting. If Bevy allows the environment map to
   refresh less often than every frame, spread it over frames; the sun moves
   0.25 degrees per second at 1x. Target: Ultra's sky within 0.3 ms of High's.
   Commit: `cut ultra sky cost`
5. **Cloud trace budget.** Replace `trace_divisor` with a pixel budget per
   tier, equal to what the tier traces today at 2560 x 1440. Above that
   window size the trace stops growing. Base it on pixel count, not height,
   so ultrawide windows behave; the ratio need not be a whole number, so
   check the resolve and composite for integer assumptions. If High at 4K is
   still over 2.0 ms, trace a rotating subset of pixels each frame as the
   Horizon paper does. Target: 2.0 ms on High at 3840 x 2160, edges matching
   the 1440p capture.
   Commit: `cap cloud trace by pixels`
6. **Light under the clouds.** Replace the single scale on the clear-sky
   environment map with a sky that contains the clouds. Preferred: a small
   pass that writes the environment source as clear sky blended, per
   direction, with the cloud base radiance from the same diffusion model the
   march uses (sun colour after the atmosphere, sky light from above, ground
   bounce), weighted by cover. Keep the Kasten and Czeplak level. The fog's
   sky light and the clouds' own ambient read the same source. Then check the
   distance haze: under full cover the air below the deck must not be lit by
   unshadowed sun. If Bevy's aerial perspective cannot be told about cloud
   cover without a fork, record that and carry the difference in the fog
   pass, which already reads the cloud shadow maps.
   Test with the grey card from `debug::calibrate`: under the overcast preset
   at 13:00, with grading off, its red, green and blue must be within 5% of
   each other, and its level within 5% of the Kasten and Czeplak value.
   Commit: `light the ground from the cloud deck`
7. **Deck structure.** Give the layer real thickness variation. Use the free
   B and A channels of the weather map (or a 2D cell pattern at 0.5 to 2 km)
   to move the base and the top per column, so column optical depth varies by
   about a factor of five across a broken or overcast deck. Reduce density
   towards the base and raise it with height, as the paper does. Revisit the
   edge squeeze in `coarse_density` so breaks stop reading as flat slits.
   Use the optical-depth debug view to confirm the variation before judging
   the lit result.
   Commit: `vary cloud deck thickness`
8. **Fine detail.** Add the curl-noise distortion of the detail lookup, and a
   second, finer detail octave that fades in within about 3 km of the camera,
   so cloud surfaces near the eye and from above the deck carry structure
   down to a few metres. Check `FINE_STEP_PER_METRE` and `MIN_STEP` (15 m)
   from inside and just above the layer: steps must be short enough to
   resolve the new detail there. Generated noise only, nothing downloaded.
   Commit: `add fine cloud detail`
9. **Cloud lighting.** With structure in place, retune against the
   references using the debug views: spread the light samples in a cone
   (paper, slide 83) so neighbouring density softens the result; check the
   balance of the direct, diffusion, sky and ground terms so bases under
   thick cloud are clearly darker than thin areas and edges towards the sun
   are bright. Then look at the image with exposure lowered by one and two
   stops. If structure is visible there but not at normal exposure, the loss
   is in the tone curve: try a weather-keyed exposure bias of up to -0.7 stop
   at full cover and compare. Keep physical units; no hand-painted colours.
   Commit: `retune cloud lighting`
10. **Cloud shadows.** Shrink the shadow maps to cover what matters: about
    4 km across, giving 4 to 8 m texels, and include the detail noise in the
    shadow march. Soften the result to the sun's real penumbra, 0.0093 times
    the distance along the light from the cloud to the ground (about 14 m for
    a 1,500 m base with the sun overhead, wider at low sun). Edges should be
    ragged and soft, not sharp. The fog reads the same maps out to 20 km;
    beyond the map it should fall back to the mean transmittance for the
    cover, not to tiled repeats. Note in the decision record what the planned
    8 km map will need.
    Commit: `sharpen cloud shadow maps`
11. **High cloud layer.** A 2D layer of cirrus and altostratus above the
    volumetric layer, generated procedurally, scrolled by the wind aloft at
    its own speed and direction, lit by the sun and moon through the
    atmosphere, and hidden by the volumetric layer below it. Cover is set per
    preset. Target: 0.15 ms or less.
    Commit: `add high cloud layer`
12. **Grass under overcast.** Only after step 6. Recapture the overcast
    ground views. If grass still reads dark or blue with a neutral grey card,
    check that ambient light reaches the blade's diffuse transmission and how
    much ambient occlusion is applied when all light is diffuse. Any
    remaining correction goes in `render::grading` as a small weather-keyed
    adjustment, with values in `settings.ron`, inside the art direction's
    "subtle post-processing" rule.
    Commit: `grade overcast grass`
13. **Budgets.** Re-measure every tier at 1080p, 1440p and 4K and update the
    tables in `0009-clouds.md`. Clouds on High must stay at 2.0 ms or less at
    1440p with the new detail and lighting. Capture the "after" set with the
    step 1 views into `docs/screenshots/04b/after/`.
    Commit: `tune sky budgets`

## Acceptance

- Ultra shows no frame above twice the median over 60 seconds at 1440p.
- Fog: 1.0 ms or less on High and 1.5 ms or less on Ultra at 1440p. Ultra's
  sky is within 0.3 ms of High's. Clouds on High are 2.0 ms or less at both
  1440p and 4K.
- Under the overcast preset the grey card is neutral, grass reads olive and
  straw, and distant terrain fades to grey.
- From the ground, a broken or overcast deck shows light and dark cells and
  ragged breaks. From above, the deck shows structure at close range and does
  not read as blobs.
- Cloud shadows on the grass have ragged, soft edges and drift with the
  clouds.
- No banding, ghosting, shimmer or resolution-dependent artefacts at 1080p,
  1440p and 4K, judged in motion as well as in stills.
- Before and after captures for every view in step 1 are in
  `docs/screenshots/04b/`.
- fmt, clippy and build clean; headers present; commits subject-only.

## Manual steps for Cody

Optional but strongly recommended: put eight to ten reference photographs in
`docs/reference/sky/` before starting. Useful subjects: autumn stratocumulus
from the ground, a broken sky with sun breaks, low stratus with mist, a deck
seen from above, cloud shadows on open fields, sunset under broken cloud. Use
your own photographs or CC0 images. They are for comparison only and are not
committed unless they are CC0.

## Report back

For each step: what was measured before and after, and what the cause turned
out to be where this handoff says **likely**. List anything the references
still show that the renderer does not.
