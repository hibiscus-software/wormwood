# 0049 — Groundwork for the big map (handoff M5)

What the engine needs for a 10 km ground and a 64 km flight ring, built
and tested on the 2 km slice. No decision about the big map itself is
made here; that is M6.

**Not seen, not measured.** Everything below was checked by unit tests
and headless simulations. Nobody has looked at the game at an offset, no
stills were taken and no frame time was measured (Cody's standing
instruction: test in code, he looks in game). What the tests cannot see
is listed as a prediction and is on the list at the end.

## The world offset switch

`WORMWOOD_WORLD_OFFSET=<x>,<z>` (metres) loads the map displaced by that
much: terrain, collider, land use, roads, water, plants, places and the
spawn. It is a debug switch and is not saved.

The offset is added in one place for each file that holds coordinates:
`MapDef::load_at` (the square, the rectangles, yards, places, belts,
spawn), `Roads::load` and `Water::load`. Everything else takes its
coordinates from those, so nothing else knows about it. `MapDef.offset`
holds it and `MapDef::place(xz)` moves a place given in the files' own
numbers, for the few places the code names by number.

What assumed the map sits where its files say, and was fixed:

- `world::crossings`: the plank decks were looked for near places given
  as numbers.
- `debug::capture`: the shots and `POS` positions are given in the map's
  numbers.
- `debug::route`: the measured route's points likewise.
- Thirty-odd assertions in the tests named places of the slice by
  number. They now go through `map::tests::place`.

Nothing in the game proper assumed the map is centred on the origin: the
terrain, the ground map, the cells, the far wood and the water all work
from `Heightmap::origin()`. The generated `test512` map is not displaced
(it has no files); the film courses on it are unchanged.

One thing does not travel with the map: procedural detail (the ground
map's patches and the warp of the boundaries between kinds of land, the
grass, the wind) is drawn from noise in world coordinates. A displaced
slice has the same land with different patches. That is what a big map
wants (the noise runs on across cells), and it is why one test fails at
(5000, 5000): `land_use_decides_the_ground` finds wetness 0.40 inside a
wet meadow where it allows 0.50, because there the noise carries a
boundary's blend further than the 8 m the test stays away from it. It
passes at (0, 0) and (32000, 32000). Left as it is.

## Precision: what was found

A 32-bit float steps by 0.49 mm between 4 and 8 km from the origin, by
1.95 mm between 16.4 and 32.8 km, and by 3.9 mm beyond. A movement of
less than half a step in one tick is lost.

The whole test suite (791 tests) passes at (0, 0) and at
(32000, 32000), and all but the one above at (5000, 5000).

| | (0, 0) | (5000, 5000) | (32000, 32000) |
|---|---|---|---|
| Heights against the files, worst of 20,000 places | 0 | 0.0002 m | 0.0007 m |
| Land class differs, of 20,000 places | 0 | 0 | 3 |
| Wet or dry differs | 0 | 0 | 0 |
| Capsule standing 3 s, moved | 0 | 0 | 0 |
| Jog, 5 s | 17.830 m | 17.869 m | 17.578 m |
| Lowest crouch, 5 s | 6.447 m | 6.445 m | 6.445 m |
| Crawl, 5 s | 3.500 m | 3.516 m | 3.516 m |
| UAZ standing, fastest it stirs | 0.0129 m/s | 0.0115 m/s | 0.0117 m/s |
| UAZ at 60 km/h, wheel load spread | 0.0535 | 0.0538 | 0.0536 |
| UAZ at 60 km/h, sideways drift in 10 s | 0.349 m | 0.292 m | 0.000 m |
| Tiles against the whole collider, 250 m sprint | 1.1 mm | under 2 mm | 9.8 mm |

(`player::tests::far`, `vehicle::tests::handling::far_from_the_origin…`,
`world::map::offset::far`.)

What that says:

- **At 5 km nothing is wrong in the simulation.** Speeds are within
  0.5 %, the jeep rides the same, and nothing moves that should stand.
  Speed comes in steps of about 0.03 m/s (one float step a tick at
  64 Hz), below anything the game shows.
- **At 32 km slow movement is quantised.** Speed comes in steps of
  0.12 m/s: every step of the jog was the same length to the last bit,
  and the jog lost 1.4 %. The jeep's slow sideways drift, 3 cm/s at the
  origin, is gone altogether: a movement of under 1 mm a tick does not
  happen. Nothing shakes or explodes, the suspension is as steady as at
  the origin, but creeping, leaning slowly or settling under a small
  force will stick and jump.

What the tests cannot see, from the arithmetic (to be looked at):

- Vertices are placed on the same float steps. At 5 km a mesh can sit
  0.25 mm off, which is below a pixel beyond a few centimetres from the
  eye. At 32 km it is 1 to 2 mm: visible on what is held near the eye
  (the rifle, the sights, the hands) as a shiver when the camera moves
  slowly, and in the shadow map's texels as a crawl.
- The ground, water and road shaders texture and make noise from world
  XZ. Detail tiling at 0.5 m has 10 bits left for the texture
  coordinate's fraction at 5 km (fine) and 8 bits at 32 km (visible
  banding of fine detail close up).
- The camera's own position has the same steps: at 32 km a slow walk
  moves the view in 2 mm jumps.

## Precision: what to do

**For the 10 km ground: nothing.** Centre the ground on the origin so no
coordinate passes 5 km (the corner is 7 km away, but each axis stays
below 5,000 and in the 0.49 mm band). The code shows no fault there. If
Cody sees one in game at (5000, 5000), the list below is where to look.

**For the 64 km ring: nothing while it is only flown over.** An
aircraft moves metres a tick, the ring's ground is drawn from rasters by
a camera-following mesh (below), and the cockpit is the only thing near
the eye. If M6 lets anyone stand, walk or drive beyond about 16 km, that
needs one of these. None is built.

1. **Origin shifting by whole cells.** When the player crosses into
   another block of cells, everything moves back by a whole number of
   64 m cells in one frame. It is the only one of the three that mends
   both the simulation and the drawing. Cost here: every position the
   physics holds (Avian's `Position`, the vehicles' own state, sleeping
   bodies, held bodies), every placed thing (chunks, tiles, plant
   cells, water sheets, road ribbons), and every shader that reads
   world XZ (ground, water, ribbons, grass wind, cloud shadows) needs
   the shift as a uniform to keep its pattern. `Heightmap`, `MapDef`
   and `Water` would answer in map coordinates and be asked through
   the shift. Touches every category; weeks, not days. Whole cells keep
   the cell and tile grids exact.
2. **Camera-relative drawing.** Positions stay where they are and the
   view matrix is formed in 64 bits, so vertices near the eye are
   exact. Bevy 0.20 does not do this; it means a crate such as
   `big_space` or our own transform propagation. It mends the drawing
   only: the simulation at 32 km stays quantised. The world-XZ shaders
   still need their offset.
3. **64-bit physics.** Avian's `f64` feature. It mends the simulation
   only, and every line of ours that passes a vector to or from Avian
   (the capsule, the vehicle dynamics, the casts) changes type.
   Drawing stays as it is.

Recommendation: keep the walkable ground within 5 km of the origin on
each axis and the ring for flight; if that changes, build the first.

## Collision in tiles

On a map from data the ground's collision is a pool of 48 heightfield
tiles (`world::terrain::tiles`), not one heightfield over the map. A
tile is one cell of the terrain's 64 m grid, 65 x 65 samples, the outer
ones shared with its neighbours. `test512` keeps its single collider.

- **Who the tiles stand round.** Every `CollisionObserver`: the player
  out to 24 m (always, also in a seat), a vehicle out to 32 m while it
  is awake, and every other dynamic body that is awake out to 8 m. A
  camera that wants ground to collide with takes
  `CollisionObserver::CAMERA`; no camera asks today (the capture camera
  flies free). Where nobody is yet, the spawn point is stood round, so
  the loading screen ends on standing ground.
- **The radii** are the fastest speed times the time a tile takes to
  stand, plus the reach of the body's own casts, plus margin. The time
  allowed is a quarter of a second. Player: 7 m/s gives 2 m, casts 5 m,
  the rest margin. Vehicle: 40 m/s gives 10 m, half a truck 4 m, the
  camera round it 8 m, the rest margin. A square of the radius in whole
  tiles: one to four tiles each.
- **Build time.** A tile's collider is built in 39 to 54 microseconds
  in a test build, on the async compute pool, and stands one to three
  frames after it is asked for.
- **Refilling.** Only tiles that have left every radius are freed and
  filled for the cells that came into one; the rest are not touched
  (tested). The pool never grows (tested). If more is asked for than
  there is, the player comes first, then awake vehicles, then loose
  bodies.
- **Bodies without ground.** A dynamic body whose ground does not stand
  within 4 m of it is taken out of the simulation where it is
  (`HeldForGround`, Avian's `RigidBodyDisabled`) and is put back with
  the velocity it had when its ground stands. Sleep alone is not
  enough: Avian wakes a sleeping body when a contact under it is
  removed. A parked jeep left for 5 s with its tile gone and come back
  to moved 0.06 mm.
- **Memory.** A tile holds 4,225 heights; the pool is under 1 MB
  whatever the map's size (worked out, not measured). The single
  heightfield of the slice held 4.2 million heights, and a 10 km map's
  would hold 100 million.

**Long rays use the height data.** The physics engine's ray and shape
casts know the ground only near the observers and miss the rest without
saying so. `Heightmap::cast_ray(from, direction, reach)` casts against
the height data itself, with the collider's own split of each cell into
two triangles, and gives distance, point and normal. Anything that may
reach further than a tile stands (a bullet in W4, a line of sight, a
sound's path) uses it for the ground and the physics engine for what
stands on it. It has no caller yet.

Tests: a ray down at 1,000 random points meets the tile and the height
data within 0.03 mm; the jeep at 15 m/s over a seam is within 8 mm of
its run on the single collider and its wheels' contact differs on one
tick; the capsule's 250 m sprint over three seams is within 1.1 mm,
never leaves the ground and shows no step in its height. The vehicle
and wading tests pass unchanged.
