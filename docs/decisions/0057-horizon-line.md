# 0057 — The pale line at the horizon (handoff 04c)

A thin pale line lay across the screen at the height of the horizon,
bright on things near the camera. It was the cloud resolve's history
carrying the last row of sky into the first row below it. Fixed in
`assets/shaders/clouds/resolve.wesl`.

**Not seen by Cody** in play since the fix. He saw the line in one of the
capture runs before it.

## Reproducing it

Capture runs at 1920 x 1080, High, 18:15 on 15 October, the camera 2.4 m
up with a Ural side-on 9 m ahead, so that the horizon lies across its
plain canvas.

The handoff's pan (`WORMWOOD_CAPTURE_PAN=2`) cannot show it. A turn about
the vertical moves the horizon along its own row, so the history is read
exactly on a row and nothing crosses. The line needs the view to tilt, as
it does from a moving truck. `WORMWOOD_CAPTURE_PAN` therefore takes a
second number, the tilt in degrees per second; the runs here used
`0,0.5`.

The figure is the mean brightness of a row across the canvas against the
mean of the rows 4 px above and below it; the largest within the canvas.

| Weather | Before | After |
|---|---|---|
| low-overcast | 3.48 | none (the canvas falls off evenly) |
| showers | 2.19 | none |
| overcast | none | |
| overcast, rain 0.05 mm/h | none | |
| rain (tilting) | none | |
| the simulated weather of that hour | none | |

So it needs light in the last climbing row: a deck low enough for a level
ray to reach it inside 60 km (low overcast), or shower shafts. Under the
plain Overcast preset that row is empty, as the handoff supposed. The
weather Cody drove in was labelled overcast but simulated; its base must
have been lower than the preset's.

On the south road (world 470, 384) at 20:00 and at 06:00, which Cody
suggested, the picture is black before and after: nothing to compare.
Only one azimuth was measured, the one with the truck in it.

## Which pass (the handoff's step 1)

1. Clouds on Low (trace at a quarter): the line is about twice as thick,
   9 rows for 4 to 5. A cloud pass.
2. `WORMWOOD_CLOUD_VIEW=transmittance`: no dark row showed. The grey views
   turn the shafts off and return early for a ray with no cloud, so this
   view does not exercise the case; it says nothing either way.
3. Camera still: no line.
4. History off (blend forced to 1 in the shader for one run): no line.

The resolve's history, as suspected.

## The fix

- The variance box is built only from the neighbours whose march limit is
  within `LIMIT_TOLERANCE` of the pixel's own. The centre always counts.
- The history is read from the four texels round the reprojected place.
  All four of the pixel's kind: Catmull-Rom as before. Some: the bilinear
  mean of those, weights renormalised. None: the current frame.
- The previous cloud distance comes from the same texels.

The clip, `CLIP_GAMMA`, the blend, the drift and `LIMIT_TOLERANCE` are as
they were. Nothing is blurred or faded.

The same leak between two falling rows of different limits (a near trunk
against far ground under rain haze) was possible before by the same
route, and both changes cover it: the test is on the limit, not on
climbing against falling.

One thing left as it is: with all four texels alike, Catmull-Rom still
reaches one texel further out, with small negative weights. What that
could bring in is clipped to the box of like neighbours.

## Checks

- Ghosting: `scattered` at noon, the sky over a tree, panning 20° a
  second. Clean before and after, by eye.
- Cost at 1080p, High (Cody plays at 1080p; 1440p was not measured):
  `cloud_resolve` 0.019 to 0.024 ms before, 0.027 to 0.032 ms after. The
  march is unchanged.
- The figures are from the debug build that was to hand, while another
  session was compiling in the same tree: good for row ratios, rough for
  milliseconds.
