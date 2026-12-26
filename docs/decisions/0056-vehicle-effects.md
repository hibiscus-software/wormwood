# 0056 — Vehicle effects (handoffs V10 and VT1b)

What a vehicle leaves in the air and on the ground: exhaust, steam and
drips, what its wheels throw, the glow and the beams of its lamps, rain
on its glass, a wet body. Everything is driven by state and messages the
vehicle already had; nothing here changes how it drives.

**Not seen.** Nothing of this was looked at in the game: tests and
figures only, as Cody asked (16 new tests; the 915 that were there are
unchanged and run as before, 911 passing and 4 ignored, the weapons'
among them). Every brightness, alpha and size is
a first value set by reasoning. What only an eye can judge is the list
at the end.

## Where things are

- `src/effects/mod.rs` (step 0): one name, `crate::effects`, for the
  pooled quads the weapons built (`pool`, `sheet`, `draw`). The files
  are still under `src/weapon/effects/`; moving them is for after W6.
- `src/vehicle/effects/`: `exhaust`, `steam` (steam, drips and stains,
  pouring), `wheels`, `lamps`, `glass`, `wet`, `draw`, `sheet`. Vehicles
  have their own pools, sheets and meshes, so a burst of rifle fire and
  a convoy cannot take each other's quads.
- `src/vehicle/definition/effects.rs`: the `effects` block of a
  vehicle's data file. A vehicle without it has no effects (the wreck).
  Nothing in code names the jeep.
- `assets/data/vehicle_effects.ron`: the sizes of the pools and what
  each kind of ground throws from under a wheel (the ground is the
  world's, not a vehicle's).
- `src/vehicle/debug/effects.rs`: the Vehicle tab's Effects page.

### What was added to the weapons' pool, in place

A separate commit, and no weapon behaviour changes (the weapons' tests
pass untouched):

- `Particle.tag` (a byte nothing in the pool reads), so that quads can
  be counted by kind; `Pool::retain`.
- `Buffers::clear`, `quad`, `pad` and `draw::put` made public.
- `sheet::image_from`: a sheet of whatever is to be in each cell;
  `sheet::image` is now that, of the weapons' cells. The texture it
  makes is the same.

The pool already had what the handoff thought it might lack: a quad
that lies along the way it flies, a tint, gravity, and a quad fixed to
a body that moves.

## Step 1. Exhaust

From the end of the tailpipe, a point in the data (the model's
`exhaust` node is the whole pipe, with its origin amidships). It leaves
with the vehicle's speed and the gas's own (1.5 m/s at idle to 8 m/s at
4,000 rpm) and takes the speed of the air, so it trails behind a moving
jeep, rises from a standing one and goes with the wind.

- Running: a haze, 10 quads a second at idle to 28, alpha 0.03.
- Cold: white vapour besides. All of it with the coolant at 35 °C or
  less (none at 50 °C) or the air at 0 °C or less (none at 5 °C).
- `WearState.smoke`: blue-grey smoke; at no load 0.4 of what it is at
  full load.
- A puff of 6 quads at `EngineStarted`, and when the throttle opens
  faster than 3 a second (at most every 1.5 s). `Backfire`: a flash, a
  light for a twentieth of a second (from a pool of two) and a puff.
- `fuel` in the data is the colour under load. Petrol has none (alpha
  0); a diesel sets a black one and the load it begins at.

## Step 2. Steam, leaks, pouring

- Steam by `WearState.steam`, 22 quads a second at 1, from the grille,
  the hood's two sides and its back edge; with the hood open most of it
  rises from the engine and there is 1.8 times as much. A burst of 10
  at `SteamStarted`.
- A leak drips: coolant 2 drops a second from under the radiator, oil
  one every two seconds from under the sump, fuel 1.5 from under the
  tank that leaks (`Parts.wear.fuel_leak`).
- A parked vehicle (slower than 0.3 m/s, on ground that says what it
  is) stains the ground where each drop lands: one stain grows from 6
  to 45 cm; a vehicle keeps 4 and the oldest is used again; 48 in all.
- Pouring: `PourStarted` to `PourStopped`, a stream of 40 quads a
  second from 22 cm above the filler (`fittings.fluids`), coloured by
  what is poured.

## Step 3. Wheels

What each ground throws is a table in `vehicle_effects.ron`: a dry and
a wet list, each entry with a rate for a wheel that rolls (quads a
second for each m/s above a speed) and one for a tread that slides. The
wet list takes over between a wetness of 0.15 and 0.5. What a rolling
wheel lifts is let go behind it with a share of the vehicle's speed
(under half, so the jeep's own dust stays behind it). What a sliding
tread throws goes the way the tread moves over the ground: back from a
wheel that spins, ahead and low from one that is locked.

Quads a second a wheel, as tested (spinning is a tread 6 m/s faster
than the road):

| Ground | Rolling at 20 / 50 / 80 km/h | Spinning at 20 / 50 / 80 km/h |
| --- | --- | --- |
| Tarmac, dry | 0 / 0 / 0 | smoke 15 / 15 / 15 (only from 3 m/s of slide) |
| Tarmac, wet | 0 / spray 11 / spray 27 | spray 10 / 21 / 36 |
| Gravel, dry | dust 4 / 12 / 20 | dust 20 / 29 / 30, stones 12 |
| Gravel, wet | 0 / spray 6, stones 2 / spray 13, stones 5 | spray 10 / 16 / 23, stones 12 / 15 / 17 |
| Grass, dry | 0 / 0 / 0 | grass 15 |
| Grass, wet | 0 / 0 / 0 | clods 18 |
| Mud, dry | clods 2 / 6 / 10 | clods 24 / 28 / 32 |
| Mud, wet | clods 2 / 6 / 10, spray 1 / 6 / 11 | clods 24 / 28 / 32, spray 15 / 20 / 24 |
| Sand, dry | dust 4 / 13 / 22 | dust 23 / 30 / 30 |
| Sand, wet | dust 0 / 2 / 4 | dust 8 / 10 / 10 |

Dust lives 3 to 5.5 s and opens to about 3 m (sand 4 m); spray under a
second and a half.

- Water (a river's, by `world::water::Water::at`, or a puddle's, by the
  puddle map): a bow wave at each front wheel, 3 quads a second for
  each m/s, whole at 35 cm deep; a splash once on going in. In water a
  wheel throws nothing else.
- A hard landing (a wheel's load crossing 2.2 times its load at rest,
  the rule the bump's sound uses): 8 quads of dust from under the body
  on dry gravel and sand, fewer on grass and tarmac, none on mud or wet
  ground.
- Sparks on tarmac from a flat tyre and, four times as many, from a
  bare drum. A burst (`TyrePunctured`, not a slow one): one puff.
- `ImpactTaken`: dust at the struck zone, a quad for each 3 km/h; from
  25 km/h sparks as well. `LampBroken`: 8 fragments from the lens.
- Skid marks on tarmac, from 1.3 times the tyre's peak slip with the
  tread sliding faster than 1 m/s: a pooled strip, a piece each 30 cm or
  more, fading over a minute, 512 pieces in all. It cost little and is
  in.
- Nothing is drawn inside the cab: quads that drift into the cab the
  eye is in are taken out (the cab's box is the sound's, `audio.cabin`).

## Step 4. Lamps and beams

- **Lens glow.** A soft round glow on each lit lens: headlamps (dipped
  and main), tail and brake lamps, front and rear indicators, lit by
  the same `Cab` fields that light the lenses, so the indicators blink
  in step. From far off it is never smaller than 4 thousandths of its
  distance (4 m across at 1 km, a few pixels), so a vehicle a kilometre
  away at night is two points of light. It is full within 50° of the
  way the lens faces and gone at 88°; the fog between dims it; a broken
  headlamp has none. Drawn to 3 km, whatever the vehicle's reach.
- **Beams.** A cone of added light from each lit headlamp, 14 sides,
  fading toward its end and, seen from the side, at its edges. Its
  strength is the air's: fog (nothing at an extinction of 0.0006 per
  metre, which is above the clear air's haze; all at 0.012), rain (0.5
  to 20 mm/h, 0.6 of the whole) and dust or spray hanging in the beam
  (3 to 40 quads, 0.7). In clear dry air there is none.
- Both have a `day` share (0.2): the glow and the beam are drawn
  relative to the picture's white, not to the scene's light, so without
  it they would be as bright at noon as at night.

**Not done:** a beam does not fade where it meets geometry. It is cut
by the depth of what is in front of it, which is a hard line on a wall
or a bank. Fading it would take either a ray a lamp a frame or the
depth buffer in the material; neither was added. Listed to look at.

## Step 5. Rain on the glass

- Each pane has a map of how wet each part is (24 by 10 cells): rain
  fills it (25 s to full at 10 mm/h, faster in heavier rain), it dries
  in 4 minutes, and a wiper's blade empties the cells it passes over as
  the arm moves (the live angle, from `Cab.wiper_sweep` and the arms of
  `chassis.controls.wipers`; the pivots are the model's nodes). It fills
  again behind the blade.
- The jeep's wipers hang from the top of the frame and sweep 120°
  downward and outward: tested, they clear a little over half the
  windshield and leave the lower corners and the lower edge wet.
- Drops are drawn from the map: a cell shows as many as it is wet
  (1,800 a square metre full), in places that change each time it is
  wiped, with a faint film over the wet cells. On the windshield they
  are drawn out upward above 29 km/h; on the door glass they run down.
  Door glass has no wipers and catches 0.35 of the rain.
- Only the vehicle the eye is in or nearest to, within 12 m, has drops.
  The others have none (not "plain wet glass": nothing).
- **The drops are quads standing 4 mm off the glass, not in the glass's
  material.** The handoff asks for the material. That needs a shader on
  the hull's glass, which cannot be tried without the game running, and
  a broken one would take the windshield with it. The map and the
  wipers are as asked; only the drawing differs. Putting the map into a
  material extension is a follow-up once this has been seen.
- The rear window (in the canvas) has no pane.
- **A wet body.** The hull's meshes are `Wettable` by their material's
  name: body paint (loses 5 % of its colour soaked), canvas (30 %),
  wheels (12 %). The cab's inside and the lenses are not named and stay
  dry. (`world::Wettable` is now exported from `world`.)
- **Rain stays out.** Found: it did not. Nothing of a vehicle was
  `RainCover`, so streaks and splashes fell through the roof. The
  body's and the canvas's meshes are now cover, and the rain's cover map
  has the hull in it. Nothing takes the soft top off yet, so it is
  always cover.

## Cost

Beyond `reach_m` (250 m) a vehicle has no effects but its lens glow.
With more than `crowd` (2) vehicles within reach each makes `crowd`
over their number of what the data says.

Measured in tests, not in the game: the CPU time of the effects' own
systems and of filling the meshes. **GPU time (overdraw of the dust)
was not measured**; that needs the game.

Release build, one run, by `the_pools_never_exceed_their_counts`
(dry gravel at 60 km/h, night, rain, lamps and wipers on, a worn cold
engine); other sessions may have been compiling, so read them as about:

| Case | CPU a frame | Pooled quads alive | Other quads | Lights |
| --- | --- | --- | --- | --- |
| One jeep | 0.033 ms | 786 | 3,362 | 0 (2 at most) |
| Five jeeps | 0.064 ms | 1,536 (the dust pool's limit) | 3,850 | 0 (2 at most) |
| Pools at their limits | 0.153 ms | 192 added, 1,536 lit | 4,320 on glass | 2 |

"Other quads" are the drops on the nearest vehicle's glass (most of
them), lens glows, beam sides, stains and skid pieces. The only lights
are the backfire's, a pool of two, each lit for a twentieth of a
second. The CPU figure for one and five jeeps is the effects' logic;
the last row is a frame's step of every pool and the filling of all
five meshes. The limits: 192 added quads, 1,536 lit, 48 stains, 512
skid pieces, 96 lens glows, 12 beams, 6,000 drops; a test holds the
pools to them with five jeeps for 20 s.

## Flipbooks to make

The sheets are stand-ins made at start-up, 8 by 8 cells of 128 texels.
The vehicles use the weapons' cells (list in 0051: smoke wisp, dust
puff, thrown earth, splinter, chip, glass fragment, spark, flash ball)
and need besides:

1. Exhaust smoke and vapour: a longer, softer flipbook than the muzzle
   wisp (16 frames or more).
2. Steam: billowing, 16 frames.
3. Road dust plume: 8 puffs of 8 frames, large and soft.
4. Wheel spray: fine mist, 8 of 4 frames; and a sheet of droplets.
5. Mud clods and wet soil: 8, with a wet shine.
6. Grass and leaf litter: 8 (now the wood splinter, tinted green).
7. Bow wave and splash: 8 of 8 frames.
8. Tyre smoke: 8 of 8 frames.
9. Water drop on glass: 8, with a normal map; a streak: 4.
10. Stains: oil, coolant, fuel, 4 each.
11. Tyre mark: a tread pattern that tiles along its length, 2.
12. Lens halo: one, with a faint cross of rays; beam side: a soft
    gradient with noise in it.

## The trucks (handoff VT1b)

`gaz66.ron` and `ural4320.ron` have an `effects` block each, the jeep's
with their own points and sizes. Every point was measured on the
full-detail model's meshes (the pipe's open end, each lens, each pane,
each wiper's spindle and blade); every strength is the jeep's scaled
by reasoning. **None of it was seen in the game.** The wrecks have no
block.

### What the code gained

Nothing names a vehicle; each of these is a field of the data.

- **`exhaust.backfire` may be left out.** A diesel has no flash at its
  pipe: the `Backfire` message then makes nothing.
- **`wheels.follow`** (1 if left out, so the jeep is as it was). A wheel
  with another wheel ahead of it within a tyre's width of its own track
  lifts this share of what the ground's table says a rolling wheel
  lifts. What a sliding or spinning tread throws is not reduced.
- **Lamp kinds `Marker`, `Brake`, `Reverse`, `Fog`, `Spot`**, and a
  lamp's own `colour`. The handoff asked for the markers as `Tail`
  lamps in their own colour. A `Tail` lamp swells to the brake's glow
  with the pedal, lights on or off, which is right for the jeep's one
  red lens a side and wrong for a roof marker, and both trucks have
  brake lenses apart from their tail lenses. So: a `Marker` is lit
  with the lights at the tail lamp's strength and does nothing with
  the brake (the trucks' red tail lenses are markers too); a `Brake`
  lamp is lit by the pedal alone; `Reverse` with the gear. `glow` has
  `reverse`, `fog` and `spot` (left out by a vehicle without them:
  loading refuses a lamp whose glow is missing).
- **`Cab.reverse`, `Cab.fog`, `Cab.spot`**, and `Cab::lit_by`. The
  lenses (`controls::lamps`), the glows and the beams now ask one
  place what is lit. `controls.lamps.fog` and `.spot` name what
  lights the fog and the spot lamps (`Lights`, `Bright`, ...,
  `Nothing` if left out), and a lens group may be lit `by: Fog` or
  `by: Spot`.
- **`beam.fog_lamp`**: a fog lamp's cone, if the vehicle has fog lamps.
  Spot lamps and searchlights have a glow and no cone.
- **`effects.cabin`**: the box nothing is drawn in for an eye inside
  it. The jeep's is its `audio.cabin`; the trucks have no `audio`
  block yet, so they have this.
- **Wipers on a windshield in two panes.** `glass::arms` gave every
  wiped pane every arm and kept the arms' last angles in one list for
  all panes, so with two wiped panes the second pane's arms never
  moved and the first pane was wiped by both. An arm now sweeps the
  wiped pane its spindle is nearest, and its last angle is kept by the
  arm. The jeep's one pane is as it was. Loading checks that
  `blades_deg` has an angle for each arm.
- The Effects page: "Hold a state" has "Fog lamps" and "Spot lamps"
  (their glows and the fog lamps' beams; the lenses stay as the cab
  has them), and the named strengths list `exhaust.fuel.alpha` and
  `wheels.follow`.

### The fog and spot lamps have no switch

The handoff says their state should follow "whichever switch VT1
mapped them to". VT1 mapped them to none: `LampFog`, `LampSpot` and the
GAZ-66's `LampSearch` were `by: Nothing`, and every dashboard control
of the Ural is a guess (0055). So the whole chain is in place and ends
in one line of data a truck: `controls.lamps.fog: Nothing` and
`spot: Nothing`. Set `fog: Lights` and the Ural's fog lamps' lenses,
glows and beams come on with the headlamps; `spot: Bright` would put
the spot lamps on with the main beam. Until Cody says which, they are
dark in play and can be looked at with the two "Hold a state" boxes.

### Values

Points are in the vehicle's frame (x right, y up, z back), metres.

| | GAZ-66 | Ural-4320 | Jeep |
| --- | --- | --- | --- |
| Pipe's end | (-0.920, 0.862, 1.069), blowing left: ahead of the left rear wheel | (1.089, 0.861, 0.436), blowing right: behind the cab | rear, left |
| `full_rpm` | 3,300 | 2,275 | 4,000 |
| `speed_ms` | 1.5 to 9 | 2 to 10 | 1.5 to 8 |
| `rate` /s | 12 to 34 | 14 to 40 | 10 to 28 |
| Smoke, worn | blue-grey 0.32, to 1.6 m | grey (0.45, 0.45, 0.46) 0.34, to 1.9 m | blue-grey 0.32, to 1.3 m |
| `fuel` | none (alpha 0) | black, alpha 0.30 from load 0.5 | none |
| Puff | grey 0.30, 8 quads | black (0.06) 0.40, 10 quads | 6 quads |
| Backfire | flash 0.30 m, 50,000 lm | none | 0.25 m, 40,000 lm |
| Steam `rate`, burst | 26 /s, 12 | 30 /s, 14 | 22 /s, 10 |
| Steam vents | grille (±0.25, 1.30, -2.54); out from under the cab at its sides (±1.00, 0.95, -1.75) and behind it (0, 1.05, -0.95) | grille (±0.30, 1.45, -3.22); the hood's sides (±0.84, 1.80, -2.55); its back edge (0, 2.04, -1.93) | grille, hood edges |
| Steam, open | panel `cab` (tilted), from (0, 1.45, -1.64) | panel `hood`, from (0, 1.80, -2.45) | `hood` |
| Drips | coolant (0, 0.75, -2.26); oil (0, 0.66, -1.50); fuel (±0.80, 0.55, 0.08), a tank a side | coolant (0, 0.85, -3.00); oil (0, 1.00, -2.40); fuel (-0.78, 0.70, -0.05), one tank | |
| `wheels.throw` | 1.5 | 1.8 | 1.0 |
| `wheels.follow` | 1 | 0.5 | 1 |
| `body_at`, `body_half` | (0, 1.35, 0.13), (1.17, 0.95, 2.88) | (0, 1.55, 0.38), (1.30, 1.00, 3.72) | |
| Lenses | 15 | 19 | 8 |
| `cabin` | (-1.10, 0.95, -2.45) to (1.10, 2.35, -1.00) | (-0.95, 1.25, -1.95) to (0.95, 2.62, -0.55) | its `audio.cabin` |

`throw` is by tyre width (12.00-18 and 14.00-20 against the jeep's
8.40-15); everything else of the wheels is the jeep's with more quads
for a landing, a burst and a blow.

**One rut.** Measured by `a_rut_gives_less_than_three_jeeps_dust`, at
50 km/h on dry gravel: the jeep's two wheels of one side ask for 24
quads of dust a second, the GAZ-66's two for 36 (1.5 times), the Ural's
three for 44 (1.83 times; with `follow: 1` it would be 2.7 times). The
front wheel lifts the whole and each of the two behind it half.

**Lamps.** GAZ-66: 2 headlamps; at each rear corner four lenses side
by side (indicator, brake, tail, reversing, outermost first); an
indicator repeater on each side of the cab; an amber marker over each
headlamp; the searchlight on the left of the cab (`Spot`). Ural: 2
headlamps; tail and reversing lenses at the frame's end and brake
lenses on the platform's rear corners; a front indicator beside each
headlamp; three amber roof markers and one on each wing; 2 fog lamps on
the bumper; 2 spot lamps on the cab's roof corners. **The Ural's model
has no indicator lens at the rear**, so nothing blinks behind it. The
markers' amber is (1.0, 0.53, 0.13), the hue of the model's own lens
emission. New glows: `reverse` white 2.0 / 0.3 m, `fog` 3.0 / 0.45 m,
`spot` 8.0 / 0.8 m (brightness times the picture's white, size). The
fog lamp's cone is 14 m long, 24° each way, 5° down (dipped: 28 m,
14°, 2.5°). Lens materials given a colour to light with: `LampFog`
(400, 290, 170) and `LampSpot`, `LampSearch` (3000, 2150, 1250); they
had none while nothing lit them.

**Glass.** Each windshield is two flat panes, each `wiped`.

| | GAZ-66 | Ural-4320 |
| --- | --- | --- |
| Windshield pane | 0.836 by 0.478 m, 14° back from upright | 0.734 by 0.458 m, 16° back, each turned 7° outward |
| More panes | door drop glass; the fixed quarter lights (they tilt with the cab) | curved corner panes (taken as flat, not wiped); door drop glass and quarter lights |
| Spindles | above each pane's upper edge, 81 mm inboard of its middle | below each pane's lower edge, 104 mm outboard of its middle |
| Blade | 0.145 to 0.510 m along the arm | 0.131 to 0.437 m |
| Parked (`blades_deg`) | hanging down and inboard: -55.8, -124.2 | along the lower edge pointing inboard: 10.4, 169.6 |
| Sweep | 72° outboard (VT1's, from the archive) | **100° up and outboard (new)** |
| Pane swept | 50 % | 60 % |

**The Ural's sweep, and what was used.** The archive gives none and
VT1 left the wipers parked. From the model: the spindle's place, the
blade's far end (0.437 m from the spindle) and the pane's edges. A
blade turning up and outboard from where it is parked stays on its
pane for 117.5°; 100° keeps its tip 5 cm inside the glass. The two
arms are mirrored, as their parked blades are. The model's spindles lean 41° off the
glass they stand on, so `wiper_l` and `wiper_r` now have a `pivot`
whose axis is the pane's inward normal in the spindle's own frame,
(±0.1185, -0.6408, 0.7585): turned about the node's own Z the blade
would lift a hand's breadth off the glass. `controls.wipers.arms` is
`("wiper_l", 0, 100)`, `("wiper_r", 0, -100)`. A test holds the blade's
heel and tip to the pane at every degree and the spindle's axis to the
glass's normal, for both trucks.

**The GAZ-66's needles** stay at rest: its archive gives no sweeps and
the dial faces were not read.

**Wet and cover.** Materials that get wet: `Cab` 0.05, `Platform` 0.25,
`Canvas` 0.30, `Wheel` 0.12, and the frame (`Chassis` 0.08 on the
Ural; `Powertrain` 0.08 and the repainted finishes' `Powertrain_Paint`
0.05 on the GAZ-66). Cover: `Cab`, `Platform`, `Canvas`. A truck
spawned without its `cover` option has the canvas's nodes hidden, and
the rain's depth view does not draw what is hidden, so the canvas
needs no rule of its own. Checked in
`rain_stays_out_of_the_cabs_and_from_under_the_cover` by casting
straight down, as that view does, through the cover materials'
triangles of the full-detail model: 162 of 162 points through each cab
are under cover from the windshield's upper edge back; the bed is dry
under the canvas at five points of its deck and open to the rain at
the same five without it; under the deck is dry either way.

### Known

- **The strip under the windshield.** Glass writes no depth, so it is
  no cover: rain falls through each windshield onto the dashboard, the
  front 0.42 m of the GAZ-66's cab and 0.37 m of the Ural's. The jeep
  has the same strip. Making glass cover means a depth-only draw of
  it into the rain's view.
- The lamps on the GAZ-66's cab are where they are with the cab down;
  with the cab tilted their glows stay there.
- The Ural's corner panes are curved and are drawn on as flat panes.
- One pipe a truck, as modelled.

### Cost

Release build, by `the_pools_hold_with_a_jeep_and_both_trucks`: the
jeep's busy scene (dry gravel at 80 km/h, night, rain and fog, every
lamp lit with the fog and spot lamps held on, a worn cold engine at
0.9 load, steam, a leak, a backfire message every half second) for
20 s. The figure is the middle frame of 1,200, with the empty app's
own frame taken off, so other work on the machine does not move it;
CPU only, as above.

| Case | CPU a frame | Pooled quads alive, most | Other quads, most |
| --- | --- | --- | --- |
| The jeep alone | 0.037 ms | 784 | 3,362 |
| The GAZ-66 alone | 0.038 ms | 880 | 3,363 |
| The Ural alone | 0.046 ms | 1,303 | 3,364 |
| A jeep and both trucks | 0.082 ms | 1,538 of 1,728 | 3,370 of 6,108 |

Nothing held more than its count at any frame. With the three
together the lit pool (dust, smoke, steam) is at its limit of 1,536:
they are more than `crowd` (2), so each makes two thirds of its own,
and the oldest quads give way to new ones. That scene is everything
at once; whether the thinning shows is on the list. The three have 42
lenses between them against 96 glows.

## Left out, and known

- Beams do not fade where they meet geometry (above).
- Drops are quads, not in the glass's material (above); vehicles other
  than the nearest have no wet glass at all.
- The rear window has no drops.
- Stains and skid marks are laid in the world: on a bridge or a slab
  that is static they are right; nothing checks for a body that moves
  beyond "its wheels stand on ground that says what it is".
- A stain's height is the mean of the wheels' contacts: on a steep bank
  it can float or sink by centimetres.
- Smoke does not know about shelter: it takes the wind inside a barn
  (as the weapons' does).
- Dust is not carried into the cover map: it drifts through walls.
- A wet body gets as wet under a roof as in the open (as props do).
- Sounds, dirt on the body, ruts, fire, breaking glass: out of scope.

## Named strengths

In the jeep's `effects` block; the Effects page lists them with their
values. All are first values.

| Name | Value | What |
| --- | --- | --- |
| `exhaust.haze.alpha` | 0.03 | warm exhaust |
| `exhaust.vapour.alpha` | 0.24 | cold exhaust |
| `exhaust.smoke.alpha` | 0.32 | worn engine, at smoke 1 and full load |
| `exhaust.puff.alpha` | 0.30 | start and foot down |
| `exhaust.backfire.brightness` | 5.0 | flash, times the picture's white |
| `exhaust.backfire.lumens` | 40,000 | its light |
| `steam.look.alpha` | 0.28 | steam |
| `steam.rate` | 22 /s | steam at 1 |
| `leaks.stain_alpha` | 0.75 | stains |
| `wheels.throw` | 1.0 | times the ground table |
| `wheels.skid_alpha` | 0.55 | skid marks |
| `glow.dipped.brightness` / `size_m` | 4.0 / 0.5 m | dipped headlamp |
| `glow.main.brightness` / `size_m` | 10.0 / 0.9 m | main beam |
| `glow.tail.brightness` / `size_m` | 1.2 / 0.25 m | tail lamp |
| `glow.brake.brightness` / `size_m` | 3.0 / 0.4 m | brake lamp |
| `glow.turn.brightness` / `size_m` | 2.5 / 0.3 m | indicator |
| `glow.day`, `beam.day` | 0.2 | share of both by day |
| `glow.least_mrad` | 4.0 | least size from far off |
| `beam.brightness` | 0.35 | beam at the lamp, thickest air |
| `beam.main_more` | 1.6 | main beam over dipped |
| `beam.fog_share` / `rain_share` / `dust_share` | 1.0 / 0.6 / 0.7 | what each gives |
| `glass.alpha` | 0.5 | drops |
| `glass.film_alpha` | 0.10 | film over wet glass |
| `glass.drops_m2` | 1,800 | drops on full glass |

The dust, spray and clods' own alphas and sizes are in
`vehicle_effects.ron`, an entry a ground.

## Debug

F4, Vehicle tab, Effects page: how many vehicles are within reach and
how much each makes; "Hold a state" (cold engine, smoke, steam, each
leak, a ground and its wetness under every wheel, water among them,
rain on the glass, the fog and the spot lamps), which holds every
vehicle's effects in that state whatever it is doing; each effect with a switch, its strength now, its
live quads and how many were asked for; and the named strengths.

## To check in game

All with F4, Vehicle, Effects open where a state is to be held.

1. **It starts at all**: no error at start-up about `vehicle_effects.ron`
   or the jeep's `effects` block, and the jeep looks as it did.
2. **Cold start**: hold "Cold engine", start it. A puff, then white
   vapour from the tailpipe (rear, left). Is it too much, too little,
   the right place?
3. **Warm idle**: let go. The haze should be barely there. Rev it: a
   puff as the foot goes down.
4. **At speed**: the exhaust trails behind; standing, it rises; in a
   wind it leans with the grass.
5. **A worn engine**: hold "Smoke" at 0.3 and at 1: blue-grey, thicker
   under load.
6. **Overheat** (Wear page, "overheat", or hold "Steam"): steam from the
   grille and the hood's edges; open the hood: more, from the engine.
7. **Leaks**: hold each. Drops under the engine and the tank; parked, a
   stain that grows. Drive off: the stain stays. Does it sit on the
   ground, not float or flicker?
8. **Pouring**: pour fuel and water from a can: the stream meets the
   filler.
9. **Each ground, dry**, at 20, 50 and 80 km/h: tarmac nothing; a dirt
   road a plume that hangs and drifts; grass almost nothing; mud clods;
   sand a lighter, larger plume. From the seat the dust stays behind.
   From outside: is the plume too thick, too square, too brown?
10. **Each ground, wet** (hold a ground with wetness 1, or rain): spray
    on tarmac from 30 km/h; stones and dirty spray on gravel; brown
    spray on mud.
11. **Wheelspin and a locked wheel** on each: more, thrown back when
    spinning, ploughed ahead when locked. Tyre smoke and black marks in
    a hard skid on tarmac; the marks fade in a minute.
12. **A hard landing** off a bank on dry gravel: a puff from under it.
13. **A flat tyre and a bare drum** on tarmac (Wear page, burst): the
    puff, then sparks.
14. **A wall at 30 km/h**: dust and sparks at the front; a broken lamp
    throws glass and its glow goes.
15. **A ford**: the bow wave at the front wheels, the splash going in.
16. **Headlamps at night in clear air**, from in front: a glow on each
    lens; main beam brighter and larger; no beam in the air. From the
    seat: nothing new in the view.
17. **From far away** (500 m, 1 km): two points of light; tail lamps
    red from behind; nothing from the side; indicators blink.
18. **Fog, then rain**, at night: a faint cone from each headlamp, from
    outside and from the seat. Where a beam meets a wall or a bank
    there will be a hard edge: how bad is it?
19. **By day**: glows and beams at a fifth. Still too much?
20. **Heavy rain, wipers off**, from the seat: drops and a film over the
    whole windshield; the view clearly worse. Do the drops read as
    water, or as grey dots? At speed they draw out upward.
21. **Wipers on**: clear where the blades go, wet in the corners and
    along the bottom; drops come back behind the blades. Do the cleared
    sectors match the blades?
22. **Door glass**: drops, running down; none with a door open.
23. **Rain stays out**: sitting in the jeep, no streaks or splashes
    inside the cab; rain splashes on the hood and the roof.
24. **A wet body**: the paint darker and glossier in rain, the canvas
    darker still; the cab's inside unchanged.
25. **Five jeeps** driving on gravel: frame time, and whether the dust
    thins too visibly.

### The trucks (handoff VT1b)

The same list on each truck; these are what is theirs. Spawn them from
the Vehicle tab with and without "Bed cover".

26. **Where the exhaust comes out.** GAZ-66: on the left, ahead of the
    rear wheel, blowing sideways. Ural: on the right, just behind the
    cab, blowing sideways. Does the smoke start at the pipe's end, not
    beside it or inside the frame?
27. **The Ural under load**: drive it hard uphill or put the foot
    down. Black smoke from half throttle up, a black puff at each
    stab of the pedal and at the start; next to none at a steady idle.
    Too black, too much, too long in the air? Hold "Smoke": grey, not
    blue. No flash at the pipe, ever.
28. **The GAZ-66's exhaust**: as the jeep's, a size larger; a backfire
    still flashes.
29. **Steam.** Ural: from the grille and along the hood's edges; lift
    the hood: more, from the engine. GAZ-66: from the grille between
    the headlamps and out from under the cab at its sides and behind
    it; tilt the cab: more, from the engine. Does any come up through
    the cab's floor into the seats?
30. **Drips**: under each radiator and sump; under the Ural's one tank
    (left, behind the cab) and each of the GAZ-66's two. Do the drops
    start under the truck, not beside it or in mid-air?
31. **Dust behind the Ural** on a dry dirt road against the jeep at
    the same speed: more, but not a wall. If it is still too much,
    `wheels.follow` (0.5) and `wheels.throw` (1.8) are the two lines.
32. **Every lens, at night, from outside.** Lights on: headlamps, red
    tail lamps, the amber markers (Ural: three on the roof, one on
    each wing; GAZ-66: one over each headlamp). Brake: the brake
    lenses beside the tail lamps flare and the markers do not.
    Reverse: two white lamps. Indicators: front and rear on the
    GAZ-66 and the repeaters on its cab; **front only on the Ural**
    (its model has no rear indicator lens). Is each glow on its lens,
    and is the amber right?
33. **Fog and spot lamps.** They have no switch. Hold "Fog lamps" and
    "Spot lamps" on the Effects page: a glow on each of the Ural's two
    fog lamps (bumper) and two spot lamps (roof corners) and on the
    GAZ-66's searchlight; in fog a low wide cone from each fog lamp.
    Say what should switch them and it is one line of data a truck.
34. **Wipers, from the seat, in rain.** Ural: each blade swings up and
    outward from the lower edge through 100 degrees and back. Does it
    stay on the glass and flat against it, or does it lift off, dig in
    or cross the centre post or the corner pane? Should the two run
    in parallel instead of mirrored? GAZ-66: the blades hang from
    above and swing outward. On both: the cleared sector is where the
    blade went, on each of the two panes.
35. **Drops on the door glass and the quarter lights**; none on a
    door's glass while the door is open, none on the GAZ-66's
    windshield while its cab is tilted.
36. **Rain stays out.** Sit in each cab in heavy rain: no streaks or
    splashes on the seats or the floor. Expect some over the dashboard
    under the windshield (known, as on the jeep): how visible is it?
    Stand in the bed under the cover: dry. Spawn the truck without the
    cover: rain falls onto the deck.
37. **Wet trucks**: paint darker and glossier, boards and canvas
    darker still, the cab's inside unchanged.
38. **From the driver's seat** at speed on a dusty road: none of the
    truck's own dust, smoke or steam drawn inside the cab.
39. **A jeep and both trucks** driving together on gravel: frame time,
    and whether each one's dust thins too visibly.
