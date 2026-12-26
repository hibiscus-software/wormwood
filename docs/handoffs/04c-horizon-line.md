# 04c: Remove the pale line across the screen at the horizon

Written 2026-12-26 from Cody's four screenshots (11:06:55 to 11:07:00, the
Ural on the road at map X 1470, Y 664, 18:14 to 18:15 on 15 October,
OVERCAST, 1920 x 1080) and a read of `main` at `1ee05c4`. Nothing here was
run. Small: it can run beside any handoff that does not touch
`assets/shaders/clouds/` or `src/sky/clouds/`.

Standing rules as always: CLAUDE.md, no films, commit at the commit points,
do not push.

## What Cody sees

A thin pale blue-white line right across the screen at the height of the
horizon. It is bright on things near the camera (the truck, near trunks),
faint on the far forest and the far road, and its brightness changes from
frame to frame.

## What the screenshots measure

Read this before the code; it rules a lot out.

- **Where.** Rows 497 to 502 of 1080 in all four shots, moving by one row
  between shots as the view moves. It follows the horizon, not the screen.
- **Shape.** About 6 px: two full rows in the middle, then 0.86 and 0.32
  of that above, 0.87 and 0.46 below (shot 11:07:00, columns 620 to 760).
  That is one row of a half-resolution image upsampled bilinearly (0.25,
  0.75, 0.75, 0.25) and flattened a little by the tone curve, or two such
  rows. The clouds trace at half resolution on High and Ultra
  (`trace_divisor: 2`). The fog's direct light is also half resolution, but
  `direct_weight` is 0 under a closed deck at dusk, so those passes are
  skipped. Bevy's aerial-view table is 48 rows for the whole screen: far
  too coarse to draw a 6 px line.
- **Colour.** On the truck it is about (0.35, 0.38, 0.53) in display
  linear, which is the colour of the sky in the same shot. Not white, not
  NaN black.
- **Depth.** It is in every column, strong where the surface is near and
  weak where it is far: about 0.35 on the truck at 10 m, 0.04 to 0.08 on
  the forest. So it is added **before** the height fog, which then takes
  it away with distance like everything else.
- **Gaps.** It is missing where near and far things mix inside a few
  pixels (the cab, the spare wheel, the frame behind the cab) and whole
  on plain surfaces (the bed's side, trunks).

Passes that draw before the fog: Bevy's atmosphere (`render_sky.wesl`) and
the cloud composite. Bevy's pass can only darken a surface (its
transmittance is `min(ratio, 1)`), and its in-scatter is from the coarse
table. That leaves the clouds.

## Lead suspect: the cloud resolve leaks the row above the horizon into the row below

Not proven. Step 1 proves or kills it in a few minutes.

- `march.wesl` marches a ray that climbs as sky (limit 60 km) and ends a
  ray that falls at the scene. So the trace has a hard edge at the horizon:
  the last climbing row can hold light (rain haze under the deck, the
  shower veil, a low deck), the first falling row over a near surface holds
  nothing and has `depth = (limit, limit)` with a limit of a few metres.
- `resolve.wesl` accepts history for a pixel when the march limit of
  `previous_pixel` matches. For the first falling row it does, as long as
  the surface is continuous. But the history's light is then read with
  `sample_history`, a Catmull-Rom footprint that reaches into the climbing
  row whenever `previous_uv` is not exactly on a texel centre, which is
  any frame the camera moves. The 3 x 3 variance box is built from all
  nine neighbours whatever their limits, so it spans from "nothing" to
  the climbing row's light and clips nothing.
- With a blend of 0.1, a steady half-texel shift settles at about 0.8 of
  the climbing row's light; a tenth of a texel at about 0.5. With the
  camera dead still it decays by 0.9 a frame. That is the flicker.
- The resolved `depth.x` of that row stays the near limit, so in
  `composite.wesl` the test `traced.x > BEHIND * distance` keeps the
  light on the surface. The second falling row has no lit neighbour, its
  box is a point, and the leak stops: one trace row.
- Where near and far mix, the limit differs by more than
  `LIMIT_TOLERANCE` and the history is dropped: the gaps.

What this needs and I could not confirm: light in the last climbing row.
Under the Overcast preset alone (base 600 m, no rain) a level ray does not
reach the deck inside 60 km, so that row is empty. The simulated weather
at 18:14 may have had rain haze (`shafts` in `march.wesl` is on for any
`rain_extinction`, `rain_local` or storm cell) or a lower base. Step 1
finds out.

## Step 0: reproduce it

Use the capture run (`src/debug/capture.rs`), not Cody's time.

- `WORMWOOD_CAPTURE_TIME=18.25`, `WORMWOOD_CAPTURE_QUALITY=High`, a
  position on the forest road with trunks within 10 m
  (`WORMWOOD_CAPTURE_POS`, 2 m above the ground), a level view
  (`WORMWOOD_CAPTURE_VIEW=<azimuth>,-3`) and
  `WORMWOOD_CAPTURE_PAN=2` so the camera moves every frame.
- Try `WORMWOOD_CAPTURE_WEATHER=overcast` first, then `showers`, `rain`
  and `low-overcast`, and overcast with `WORMWOOD_CAPTURE_RAIN=0.05`. Note
  which ones show the line.
- Find the line in the PNG by rows, not by eye: a row whose mean
  brightness on near surfaces is several times that of the rows 4 px
  above and below.

If none of these shows it, stop and report that with the screenshots;
ask Cody for the weather panel's numbers (F4) the next time he sees it.
Do not guess further.

## Step 1: say which pass draws it

With a setup that shows the line, change one thing at a time and capture:

1. Clouds on Low (`trace_divisor: 4`). If the line gets about twice as
   thick, it is the cloud passes. If it does not change, it is not; go to
   step 3.
2. `WORMWOOD_CLOUD_VIEW=transmittance`. The composite then returns the
   resolved clouds as they are: the line shows as a dark row over the
   surfaces.
3. No pan (`WORMWOOD_CAPTURE_PAN` unset, warm-up long enough). If the
   line is gone with a still camera and back with the pan, it is the
   resolve's history.
4. `history_blend` forced to 1.0 for one run (no history). Line gone:
   the resolve, confirmed. Line still there: the march or the composite
   puts it there in one frame; go to step 3 with that.

Write the four answers in the record.

## Step 2: the fix, if step 1 says the resolve

In `assets/shaders/clouds/resolve.wesl`:

1. **The variance box takes only neighbours of the same kind.** A
   neighbour counts when its march limit (`trace_depth.y`) is within
   `LIMIT_TOLERANCE` of this pixel's. The centre always counts; divide by
   the number that counted. A pixel with no like neighbour then has a
   box that is its own value, and history cannot carry anything in.
2. **The history is read only from texels of the same kind.** Before
   `sample_history`, load `history_depth` at the four texels round
   `previous_uv`. If all four limits match this pixel's, sample as now. If
   some do not, take the bilinear mean of the ones that match, weights
   renormalised. If none match, return the current frame. The check on
   `previous_pixel` alone goes.
3. `out.depth.x` mixes with a previous distance from the same set of
   texels, not from `previous_pixel` alone.

Keep: the YCoCg clip, `CLIP_GAMMA`, the blend, the drift of the cloud
mass. Do not widen `LIMIT_TOLERANCE`, do not add a blur, do not fade the
clouds at the horizon to hide it.

In the record, say whether the same leak is possible between two falling
rows with different limits (a near trunk against far ground with rain
haze); the two changes above should cover it.

## Step 3: if it is not the resolve

Do not patch the symptom. Find the pass first:

- Still a cloud pass (step 1.1 yes, 1.4 no): write the trace's two
  outputs for the rows round the horizon over a near surface to the log
  for one frame (light, transmittance, distance, limit) and find the
  row that has light with a near distance. `march.wesl` should never
  give a falling ray light in front of a surface unless `rain_local` is
  above 0.
- Not a cloud pass: capture with the height fog's `aerial_slices` forced
  to 0 (the `aerial_under_clouds` term in `fog.wesl` off), then with the
  atmosphere off. Report which one removes it and stop there; the fix
  gets its own short handoff.

## Checks

- A test beside the resolve's Rust side is not possible for a shader; so
  the proof is captures. Before and after, same setup as step 0 with the
  pan: the row statistic from step 0 for 3 azimuths. After: no row within
  10 px of the horizon is more than 1.15 times the mean of the rows 4 px
  either side, on surfaces nearer than 30 m.
- Ghosting is no worse: `WORMWOOD_CAPTURE_PAN=20` under `scattered` at
  noon, the sky above a tree line, before and after.
- Cost: the clouds' GPU time from the capture summary, High at 1440p,
  before and after. Budget unchanged (2 ms).
- `cargo test` as it stands.

## Commit points

1. `fix cloud history at the horizon` (or what step 3 found).
2. `record horizon line`: a decision record with the next free number
   (0050 and 0052 are each in use twice until VT1b renumbers; take the
   number after the highest in `docs/decisions/` when you commit), a copy
   of this handoff in `docs/handoffs/`, and a line under "Aerial
   perspective" or "Temporal" in `0009-clouds.md` that points to it.

## Report

- Which weather shows the line and which does not.
- The four answers of step 1.
- What was changed, with the before and after row figures.
- Not seen by Cody until he says so.
