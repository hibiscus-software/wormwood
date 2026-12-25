# 0043 — The Tysna and the mill brook (handoff M3)

The river and the brook have a surface, a bed, a waterline and a current,
and the player can wade. Everything that asks about water asks
`world::water::Water`; nothing else reads `water.json` or
`river_flow.png`. Nothing is pushed.

**Not seen, not measured.** All of this was checked by tests and by
launching the game to see that every pipeline compiles (0 failed). Nobody
has looked at it on screen, and no frame time was taken: the handoff's
1.5 ms for High is a target that has not been checked. The films the
handoff asks for were not made (Cody's standing instruction: test in
code, he looks in game). The list of what to look at is at the end.

## Where the water is

`Water::at(xz)` gives the surface's height, the depth and the flow, or
nothing. The river is the ground below its level (0 m) within the water's
half width plus 6 m of the centre line; the brook is the ground below its
own surface (which follows the centre line down) within its half width
plus 1 m. The river is asked first, so the brook's mouth is river.

The flow is `river_flow.png` for the river and, for the brook, its
direction along the centre line at 0.4 to 0.8 m/s by its slope (0.2% to
1.2%).

`river_flow.png` was regenerated. As it was, the river ran slower under
the bridge (0.41 m/s) than 300 m upstream (0.54 m/s), the opposite of
what the handoff tests. `tools/map/gen_slice01.py` now counts the piers
and the shallower bed out of the channel's cross-section there. The
height and road rasters came out byte-identical and were left as they
were.

## The surface

One material (`assets/shaders/water/surface.wesl`), drawn in Bevy's
transmissive pass: after the opaque scene, with a copy of that scene and
the prepass's depth. The main camera has `ScreenSpaceTransmission` for
that, and nothing else uses it.

The meshes: the river is flat at its level, cut into 64 m cells, on a
1 m grid within 110 m of the camera (0.5 m on Ultra) and an 8 m grid
beyond, with one strip that carries it 1 km out over the apron. The brook
is a ribbon three vertices across that follows its surface down, and is
lowered 1 cm where it has come down to the river so the two do not fight.
Every vertex carries the flow (m/s), how broken the water is (0 to 1) and
the depth.

### Numbers (`assets/data/water.ron`)

| | |
|---|---|
| Absorption, per metre straight down (R, G, B) | 1.8, 3.0, 6.0 |
| What the water sends back from its depth (albedo R, G, B) | 0.030, 0.026, 0.012 |
| Edge fade | over the last 0.03 m of depth |
| Refraction shift | 0.5 m per metre of depth for a slope of one |
| Roughness of the still surface | 0.03 |
| Reflectance head on | 0.02 (index 1.33) |
| Ripple tiles | 3.7 m and 11 m |
| Ripple steepness in a calm (RMS slope) | 0.012 |
| Steepness the wind adds at 10 m/s | 0.11 |
| Steepness of standing riffles | 0.16 |
| Swell of broken water in the mesh | 0.025 m high, 3.2 m long |
| Visibility under water | 1.5 m (2% left) |

Blue goes first, then green: a metre of water passes 17% of red, 5% of
green and 0.2% of blue, which is the amber of peat water over pale sand
and near black over 2 m. These are chosen numbers, not measured ones;
they are the first thing to change if the river reads wrong.

### Reflection

Bevy's screen-space reflections need deferred rendering and the game is
forward, so the water's shader marches the mirrored ray itself against
the prepass depth: steps that grow by a constant factor from 0.4 m to
700 m (12 on Medium, 24 on High, 48 on Ultra), five halvings to close in
on the strike, a strike accepted when the ray is no further behind what
it hit than 3% of its distance plus 0.3 m, fading out over the last 6% of
the screen. Where the ray strikes nothing, the water shows the
environment map (the sky under the clouds) and the sun's glitter, through
Bevy's PBR functions.

What it cannot reflect:

- anything that is not on screen, or is hidden behind something nearer
  (the underside of the bridge deck, a bank behind the camera, the tops
  of trees cut off by the top of the screen);
- anything that is not in the depth prepass: rain, the other water;
- the shapes of the clouds. The sky in the water is the environment map,
  which has the sky's light and colour but not individual clouds;
- haze on what is reflected. The fog passes run after the water, so the
  far bank in the water is the bank before fog. The fog then lies over
  the water as if the bed were the surface, which is close for shallow
  water and wrong by the depth for deep.

On Low there is no march: the sky and the sun only.

### Refraction

The bed is looked up where the ripples have shifted it, further the
deeper it lies. A shifted sample is used only if what is there is below
the surface; otherwise the straight one. Off on Low.

### The flat surface against the banks

The sheet is not cut at the waterline. It is made of every grid square
with a corner within the water's width plus 6 m of the centre line,
whatever the ground does there, so it runs on under the bank and the
terrain hides it by depth. The waterline on screen is therefore wherever the
terrain that is drawn crosses the surface's height, at any terrain LOD,
and there can be no gap. The surface fades in over the last 3 cm of
depth, taken from the prepass depth of the same frame, so it also follows
the LOD that is drawn. What changes with terrain LOD is where the line
runs (by as much as the LOD moves the ground), not whether it closes.

One real mismatch: the ground's wet band and bed (below) compare the
drawn ground with the surface per pixel, so they follow LOD too; but
`Water::at`, which the player and the wheels ask, uses the full height
data. At a distance where the terrain is coarse the drawn waterline can
be off from the played one. Nobody wades at that distance.

## Movement

- **Current.** The small waves ride the flow in two copies half a cycle
  apart (4 s each), each fading out as the flow has pulled it out of
  shape. Steeper where the water runs faster.
- **Wind.** Two more layers travel downwind; their steepness follows the
  local wind speed from the same gust field as the grass, so gusts cross
  the water as dark patches. Below about 0.6 m/s there are none: glass.
  The wind is not sheltered by banks or the bridge.
- **Rain.** The rings of `weather/ripples.wesl`, within 45 m; beyond
  that they only roughen the surface.
- **Broken water.** Where the mesh says so: by the Froude number of the
  flow over the bed (0.3 to 0.6), which gives the ford; for 14 m behind
  each bridge pier; and within 7 m of the brook's mouth. There: standing
  riffles, quick small waves through them, thin white streaks drawn out
  along the current (four samples along the flow), and a low swell in
  the near mesh. No foam on open water.
- **Far off.** What the mips smooth out of the slopes goes into the
  roughness, so the glitter widens instead of going out.

The ripple texture is generated at start (`world::water::ripples`): 56
plane waves that tile, as slopes. No downloaded water textures.

## Beds, banks, waterline

`world::water::shore` makes a 1024² map (2 m a texel, 16-bit float): the
height of the nearest water's surface, how near it is, its speed, and
river or brook. The ground's shader compares its own height with it per
pixel:

- **Bed.** Under the surface the ground is stones where shallow water
  runs fast (the ford, the riffles, most of the brook), silt where it is
  slow or deeper than about 1.5 m, sand between, in patches.
- **Wet band.** Up to 0.3 m above the waterline the ground is soaked and
  dark, with a sheen; the top of the band wanders with noise.
- No puddle water is drawn under the river.

**The handoff's scans are not in.** `sand_02`, `river_small_rocks` and
`damp_sand` need three more layers, and all 16 layers of the ground's
arrays are taken (15 is held for B6's cobbles). Downloading is also
Cody's to run. Until then the bed uses layers that exist: the sand layer
for sand, the gravel layer for stones, the mud layer (`brown_mud_03` is
already in the manifest) for silt. To finish this: free or add layers,
add the three IDs to `assets/textures/manifest.ron`, run
`tools/fetch_textures`, rebuild the arrays, and point `bed_shares` in
`ground.wesl` at the new layers.

Off the map, over the apron, there is no shore map: the river's surface
runs on but its bed there is the apron's turf.

**Reeds** are as M1 left them and the plant test now checks the
handoff's rule: every reed in water stands in under 0.4 m, within 3.5 m
of reed ground (so none below the town), and none within 1.5 m of the
ford's line.

## Wading (`assets/data/movement.ron`, `wading`)

| Water over the feet | |
|---|---|
| to 0.2 m | full speed |
| 0.5 m | 70% |
| 1.0 m | 40% |
| over 0.4 m | no sprint |
| over 0.7 m | no jump |
| 1.4 m and more | the feet leave the bed |

Treading water, the body is held with 1.4 m of itself under, moves at
0.7 m/s at most and goes with the current at the current's full speed. A
wader is carried by the square of how far the water has come up between
0.2 m and 1.4 m, so the ford (0.65 m at most) only nudges.

`LocomotionState` has `wading` and `treading`, and `surface` is the new
`Surface::Water` in more than 5 cm. Tyres are still told the bed, since
that is what they grip; if one is ever told water it gets mud's grip.

Not done: lying down or crouching in water is not treated differently;
there is no swimming stroke, breath or drowning.

**Wet lower legs: not done.** The character's materials have no wetness
input at all, so there is nothing for the water to drive. It needs that
first.

**Wheels** (`vehicle::dynamics::tyre::water_drag`): each wheel on the
ground in water is dragged against its way through the water by
½ ρ C A v², with C 1.1 and A the tyre's width (0.27 of its diameter)
times the height of it that is under. Half a UAZ wheel at 3 m/s is about
400 N. Only wheels: the hull has no drag or lift and the engine does not
mind water.

## Under the surface

`Submerged` says how much water is over the main camera.

- The camera always carries Bevy's `DistanceFog`, with no density above
  water, so going under does not rebuild every pipeline. Under water it
  has the density for 1.5 m and the water's own colour.
- The surface is drawn from below too: what is above shows through it
  overhead, and past 48.6° from straight up it mirrors the murk.
- The rain is not drawn for a camera under water.
- The world's sound goes through a 450 Hz low-pass. This needed
  bevy_seedling's `effects` feature, which brings five crates into
  `Cargo.lock` (fft-convolver, rtsan-standalone and its two parts,
  tempfile). **Not heard**: the routing compiles and the game starts
  without an audio error, and that is all that is known. If the game is
  silent, `spawn_buses` in `audio/engine/mod.rs` is where to look.

Not done: direct sunlight is not taken away under water (the fog hides
nearly everything past a metre anyway), and with the camera within its
near plane of the surface the view can be half under and half over.

## Sound: hooks only

`WaterSound` (every frame, from the main camera): for the river and for
the brook, the nearest point of the bank, its distance, whether the
listener is between the banks, the flow there and how broken it is; the
depth under the listener; whether the ears are under. The player's
wading depth and treading are in `LocomotionState`, and each `Footstep`
in water has `Surface::Water`. Nothing plays.

Sounds this needs:

1. River, slow and wide, from the bank: loop.
2. River over a riffle or ford: loop.
3. Water round a pier or post: loop.
4. Brook, small, over stones: loop, and a slower variation.
5. The brook's mouth: loop (or 2 and 4 together).
6. Wading steps, shallow (ankle): 6 or more.
7. Wading steps, deep (knee to thigh): 6 or more.
8. Going into water and coming out: 6 or more each.
9. Treading water: loop or a set of strokes.
10. Under water: a low loop.
11. A vehicle driving through water: loop, and the entry splash.
12. Rain on open water: loop, if the rain set's does not serve.

**The Sonniss inventory has none of these, because there is no
inventory.** No bundle has been fetched on this machine
(`assets/audio/manifest.ron` has `sonniss: []`, as 0013 records), so
there are no file lists to search. The only water in the set is S03, the
thaw's dripping. This starts with Cody pointing `tools/fetch_audio` at a
bundle.

## Quality (`Settings → Graphics → Water`)

| | Reflection | Refraction | Small waves | Near mesh |
|---|---|---|---|---|
| Low | sky and sun only | off | one layer stands in for all | 1 m |
| Medium | 12 steps | on | all | 1 m |
| High | 24 steps | on | all | 1 m |
| Ultra | 48 steps | on | all | 0.5 m |

The reflection is at the screen's resolution on every tier that has one;
Ultra's "full resolution" is the longer march. Changing the tier takes
effect at once, and lays the near mesh again when its grid changes.
`QualityLevels` is `serde(default)`, so an older settings file loads with
water on High. Frame cost per tier: not measured.

## What the tests check

- `Water`: a surface at ten points down the river, none 3 m back on
  either bank, the ford no deeper than 0.65 m; the flow under the bridge
  east and faster than 300 m upstream; the brook runs down to the river.
- Meshes: the sheet covers every wet sample; the ford is broken water
  and the pools are smooth; behind a pier and at the brook's mouth it is
  broken, beside and upstream of the pier it is not.
- The capsule, on the real terrain collider: walked along the ford with
  the sprint key down it reaches the far end, never loses its feet, does
  not sprint past 0.4 m, does not jump past 0.7 m, and is no faster than
  the table allows. At X = 0 it leaves its feet, floats with 1.4 m under
  water and is carried east.
- Wheel drag by speed and by how much is under; the wading table; the
  shore map; the tiers; the murk's colour; the bank hook.

## For Cody to look at in game

1. The river from the bank near the bridge, overcast: dark, amber in the
   shallows, the far bank and the bridge in it.
2. The same in a calm (F4, wind to zero) and in a strong wind with
   gusts: glass, then ripples in patches.
3. Rain on the river (number keys with F4 open).
4. The ford: riffles, white streaks, the stones of the bed, the wet band
   on the landings.
5. Behind the bridge piers and at the brook's mouth.
6. The waterline along a bank, close and from 200 m: any gap, any line.
7. Wade the ford; walk into the river at X = 0; go under and look up.
8. Listen with the head under and out again. If there is no sound at
   all, that is the new audio routing.
9. Drive the UAZ through the ford.
10. Settings → Graphics → Water, each tier.
11. The frame time on High at 1080p against the 1.5 ms budget.

## After M3b: leaving the river, and buoyancy

Two faults found in game.

A body treading water could not leave the river. It was held at the
depth it floats at whatever the bed did, so where the bed rose to its
feet it was pressed into the bank and stopped, on every bank. Now it
floats only over a bed its feet cannot reach (the water there deeper
than `tread`, with a few centimetres between finding the feet and
losing them); where the bed comes up it stands and wades out. Test:
`the_river_is_left_on_foot`, five banks.

The water held a body rigidly at its depth, at 1 m/s up or down. Now
it lifts and drags (`wading.buoyancy`, `wading.drag` in `movement.ron`,
in place of `float_speed`): a body that drops in keeps what it came
with, goes under, comes up and settles in about a second. Test:
`a_plunge_goes_under_and_comes_up`. Diving and swimming under water by
the player's own keys are not there: they need keys agreed with Cody.

The report that the river was "only a surface layer" was made while
the ground under it was not being drawn (see 0017, visibility ranges);
the bed, the depth colour and the murk are M3's and were not changed.

## After M4: the surface from underneath

Cody: looking up from under water one should see the sky, as in real
water. The underside used to take what lies above from the copy of the
scene, which has no sky in it (the sky is drawn after the water), and the
camera's fog then took all but the nearest patch of it away.

- Inside the cone the world above is seen in, the sight line is carried
  on into the air and the sky that way is taken from the lights and the
  sky's own map (lit as a mirror facing along the line, which costs no new
  binding). Banks, the bridge and trees over the water still come from the
  copy of the scene.
- The ceiling reckons its own murk and leaves the camera's fog out: light
  from above is scattered forward far more than it is lost, so it carries
  four times as far as a thing in the water is seen (`CEILING_LOSS`), and
  the water is brighter looking up (`CEILING_GLOW`).
- The murk a thing in the water is seen through is unchanged: 1.5 m, the
  peat-brown of `water.ron`.

## After M4: a deeper river

Cody: the Tysna was too shallow for a river this wide. Its deepest line
went from about 3.3 to 4.3 m down to 5.6 to 6.9 m (`depth_max` in
`tools/map/gen_slice01.py`); the ford is as it was, knee deep. The same
water now runs through a larger section, so it runs slower: 0.46 m/s under
the bridge where it was over 0.5. The shallows a reed can stand in are
narrower, about a metre off the bank. The height file's range went from
-6..27 to -8..27 m.

## After M4: under water, second pass

Cody: still not like water. Three more changes:

- The waves show from below as light and dark (each is a lens), across
  the whole ceiling, and the mirror outside the cone throws back the
  dark of the water under it instead of one flat colour.
- The murk darkens with the camera's depth (to a third on the bed of
  the deepest pool).
- `visibility` went from 1.5 to 3 m: at 1.5 the view was a flat screen
  of brown with nothing in it to read as water.
