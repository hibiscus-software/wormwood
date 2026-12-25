# 0040 — The first slice's terrain

Handoff M1. The game runs on the ground round Pervomaisk
(`assets/maps/slice01/`) instead of the 512 m of generated hills. Heights,
ground cover, forest, fields and wet ground come from the map's files.
Roads (M2), water (M3) and buildings (B6) are not here. (0039 is the upper
body's number, so this is 0040.)

## The map and the choice

- `world::map::MapDef` is `slice01.json` read with serde_json, with the land
  use and forest depth rasters decoded once and kept on the CPU. `height.png`
  is read as 16-bit grey; a file of another bit depth is refused, never
  quietly read as 8-bit.
- `Settings.map` picks the map (`Slice01` by default); `WORMWOOD_MAP=slice01`
  or `=test512` overrides it for one run. `test512` is the generated ground
  exactly as before, paths layer and all, with every plant standing; it is
  what the older tests run on. A slice that fails to load logs the error and
  falls back to it.
- There is no `TERRAIN_SIZE` or `CELLS` any more. The size, the origin and
  the spawn point come from the `Heightmap` and the `SpawnPoint` resource.

### What the data really is

- The rasters are 2049 samples at 1 m from (-1000, -1000). The square is
  therefore 2048 m, from -1000 to +1048 on both axes, not the 2000 m centred
  on the origin that `size_m` and the handoff say. `Heightmap` carries an
  origin; the collider, the walls and the maps are placed from it. If the
  slice should be 2000 m, the generator should write 2001 samples.
- Land use and forest depth texel (c, r) is the value at height sample
  (c, r), not the middle of a cell: the generator writes `lu[:-1, :-1]`.
  They are read that way (nearest sample; forest depth bilinear).
- The bridge abutments are vertical faces in a 1 m heightfield (x 291 to
  309, z -571 and -489). They are the only places where the coarser terrain
  levels are more than a metre off.

## Terrain

- 64 m chunks, each with meshes at 1, 2, 4 and 8 m, picked by distance with
  5 % hysteresis. The switch distances are a quality budget
  (`terrain_levels`, following the grass tier): High 200 / 450 / 900 m, as
  the handoff starts; Low 120 / 300 / 650, Ultra 300 / 650 / 1300.
- Every level's vertices lie on the height samples and its normals come from
  the full grid, so the light does not change at a switch. Each chunk has a
  2 m skirt on all four sides. Measured on slice01, the worst error along a
  chunk edge is 0.28 / 0.91 / 1.25 m for the 2 / 4 / 8 m levels, so the
  skirt covers it. On the river banks the 99th percentile error is under a
  pixel at 1080p at the distance each level starts (0.87 / 0.50 / 0.53 px).
- A chunk starts with its coarsest mesh; finer ones are built on the async
  compute pool when first needed and dropped again when it goes coarser. The
  loading screen waits until every chunk shows the level it asks for.
- One heightfield collider for the whole square. Building it from 2049²
  samples takes about 40 ms and it matches `height_at` to a millimetre, so
  it was not split.
- Outside the square a 1 km apron carries the edge heights outward with
  meadow ground (the ground shader's off-map cell). Four invisible walls
  stand 5 m inside the edge. Data maps only; `test512` has neither.

## Ground map

- 4096² (0.5 m a texel), made from the land use by the handoff's table plus
  the noise layers. Class boundaries are warped (to 2.2 m) and blended (over
  about 3 m); field edges are left straight. Water gets no grass up to
  0.75 m past its edge. The paths layer is gone on data maps; the scattered
  worn spots stay.
- Rows are filled over the machine's threads: 0.85 s cold for the ground map
  on this machine. The ground and puddle maps are cached in the user cache
  folder (`wormwood/ground-<map>.bin`), keyed by a hash of the heights, the
  rasters, the seed and a code version (`ground::cache::VERSION`; bump it
  whenever the generation changes). `WORMWOOD_GROUND_CACHE=0` turns the
  cache off.
- The crowns' shade is not in the cache. It is laid into the map when the
  plants have been planned (below), off the main thread, as before.
- The HUD's map sheet is drawn from the land use and heights, at most 1024
  texels a side.

## Plants

- `Land` reads the map: forest depth from `forest_depth.png`, the pine share
  from the land use (pine forest against mixed, read over 10 m and blended
  with the stand noise), shelterbelts from the JSON, copses only on meadow.
  `Land::allows` is the one gate: nothing in river, brook, yard, sandbar, or
  the town and village rectangles; fields take weeds, the odd self-seeded
  sapling and the belts' own trees; the banks take alder, willow and reed;
  reed stands in the water where it is under 0.4 m deep beside a bank.
  `Land::clear_of_roads` answers true until M2.
- On slice01 this plans 99,062 plants, 39,810 of them trees (about 61 % pine
  in the pine forest, 26 % in the mixed).

### Cells

- The plan is made per 64 m cell (`plan::plan_cell`), any cell alone, the
  same every time. Spacing is decided from candidates, not from what was
  planted before: a candidate gives way to any candidate earlier in the
  order (layer, then row) that stands in its space, whether or not that one
  was kept. So a cell needs only itself and a margin (30 m for trees,
  because of the lone trees' clearance; 6 m for the rest), and two cells
  always agree at their seam. The tests check both.
- The whole slice (1024 cells) plans in about 60 ms over the threads. So
  the plan of the whole map is made once, on the async compute pool, on
  entering the game, with the shaded ground map; the sound of the leaves
  and the map sheet read the whole list. Planning cell by cell as the
  camera moves would have saved nothing and the shade wants every crown at
  once.
- What streams is the plants in the world. The cells within `stand_range`
  of the camera (a quality budget: 130 / 160 / 200 / 280 m, always more
  than the reduced mesh's range and one cell) have their plants stood, at
  most 256 a frame, nearest cells first, and taken away again 10 % and 8 m
  further out. The loading screen waits for the cells round the spawn
  point. The range was chosen to keep about as many plants in the world as
  the whole of `test512` had (some 6,000), which is the load that is known
  to run; it has not been measured on the slice.
- Beyond that range no tree is drawn. That is handoff 08b's far wood.
- Grass patches are spawned only under chunks within the grass's range (and
  12 m) of the camera, and despawned 12 m further out. All at once they
  would be 262,144 entities.

### For 08b step 3

- `plan::plan_cell(land, table, seed, cell)` gives any cell's plants without
  the game running; `plan::plan_cells` gives all of them, in cell order.
  `Stand` keeps every plant with the range of each cell, so the far cards
  of a cell can be merged from `Stand::cell` with no new planning.
- `Land` is owned and cheap to clone (the rasters are shared), so it can go
  to another thread.
- The cells are the terrain's chunks (same 64 m grid, same origin).

## The air

Checked for anything tied to the old 512 m: none found that needed
changing. Cloud shadow maps (2 km half extent) and the rain's cover follow
the camera; the weather map (40.96 km) and the gust texture (120 m) tile;
storm cells are placed round the camera; the rain takes the ground's origin
from the heightmap. The fog's base height stays 0, which on the slice is
the river's surface: mist lies in the valley and thins towards the town
(9 m up). That is right physically but has only been reasoned, not seen.

## Not measured

The game was not run for this handoff (no capture runs): frame time, entity
and draw-call counts, memory and the load time by step in the running game
are not measured. Measured in tests: collider 40 ms, ground map 0.85 s
cold, plan 60 ms. The ground shader's apron cell has not been seen running.
