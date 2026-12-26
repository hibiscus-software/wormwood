# 0052 — Vehicle effects (handoff V10)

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

## What the trucks need in their `effects` blocks

The block is the jeep's with their own points and sizes; nothing in
code is the jeep's.

- **Exhaust.** `pipe` and `way` for a stack behind the cab pointing up
  (the Ural) or a pipe under the frame (GAZ-66). There is one pipe in a
  block; a truck with two needs `pipe` made a list, a small change in
  `exhaust::pipe_of`. A diesel sets `fuel` (black, alpha about 0.3,
  from a load of 0.5) and larger `rate`, sizes and `puff_quads`.
- **Wheels.** Six wheels need nothing: the effects go over the
  definition's wheels. `throw` above 1 for bigger tyres. `body_at` and
  `body_half` for the zones of a blow. Twin rear wheels on one hub are
  one wheel here.
- **Lamps.** A `lamps` entry a lens: headlamps (`Head(0)`, `Head(1)`),
  as many tail, brake and indicator lenses as it has, marker lamps as
  `Tail`. A third kind of lamp (blackout lamps, a searchlight) needs a
  new `LampKind` and its state from `Cab`.
- **Glass.** `panes` for a flat two-piece windshield (two panes, each
  `wiped`), `blades_deg` for arms pivoted at the bottom, door glass.
- **Steam and leaks.** `vents` at the grille of a cab-over truck are
  under the cab; `open` is the tilted cab for the GAZ-66, so `hood`
  names that panel.
- **Wet.** Their material names, and which are cover (the cab, the
  tilt).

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
rain on the glass), which holds every vehicle's effects in that state
whatever it is doing; each effect with a switch, its strength now, its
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
