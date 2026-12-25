# 0041 — Roads, tracks and footpaths

Handoff M2. Every road, track and footpath of the first slice is on the
ground: drawn, kept clear of grass and trees, and answering for grip and
sound. Signs, kerbs, lamp posts, painted markings, real bridges (B6) and
wrecks (V11) are not here.

## Ground sets as texture arrays

- The ground's PBR sets are the layers of three KTX2 arrays (albedo, normal,
  packed roughness / occlusion / height), 16 layers each, built by
  `tools/compress_textures` from `layers` jobs in `compress.ron`. The order
  is fixed in three places that must agree: `compress.ron`,
  `ground::textures::SETS` and the constants at the top of `ground.wesl`.
- The shader gives every place a weight for each of the 16 layers and
  samples only the four heaviest, so the cost does not grow with the number
  of sets. The three sets from before M2 are layers 0 to 2.
- **Tiers.** One array has one size, so every layer is 1024 / 2048 / 4096 /
  8192 texels at Low / Medium / High / Ultra. Turf, which was 16K at Ultra,
  is 8K there now. This departs from "Ultra uses the full size"; a 16K array
  of 16 layers would be about 17 GB.
- **Texture memory** (the three arrays together, from the files' sizes, not
  measured in the running game): Low 64 MiB, Medium 256 MiB, High 1.0 GiB,
  Ultra 4.1 GiB.
- A layer whose source has not been fetched is a flat stand-in, with a
  warning from the tool. All 16 sources were fetched on 2026-12-24 and the
  arrays built from them.
- **8K sources.** Six of the new sets are offered at 16K (`asphalt_04`,
  `gravel_road`, `gravelly_sand`, `dry_mud_field_001`, `dry_decay_leaves`,
  `cobblestone_pavement`); the manifest pins them to 8K. The arrays never
  read more than 8K, and the 16K files (about 26 GB for the set) did not fit
  on the disk. This departs from "16K if offered".
- **None of the new picks has been judged in the game yet**, so none has
  been swapped; the tile sizes in `SETS` are estimates to check against the
  scans.

## Two surface maps beside the ground map

- The ground map's four channels stay as they were (the grass and the plants
  read them). What the ground is made of comes from two more textures built
  at load (`ground::surfaces`):
  - the **road map**, the map's `road_surface.png` at 0.5 m a texel: R the
    kind of road (`map::RoadKind`), G the signed distance to the
    carriageway's edge, B the gravel shoulder;
  - the **floor map**, 1 m a texel: the shares of pine floor, mixed forest
    floor, field soil and gravelly sand (yards, sandbars), blended across the
    same bent boundaries as the ground map.
- The road's kind is a number, so the shader reads it unfiltered from the
  texel the point is in and filters only the distance and the shoulder.
- The raster has one class of asphalt. Main road or side street is decided at
  load (see "Joins, ends and crowns").
- Constants the CPU and the shader both need (wheel strips, path strip, half
  widths) live in `world::map::roads` and are repeated at the top of
  `ground.wesl`; change them together.

## What the roads do to the ground

- Asphalt breaks off 5 to 15 cm inside the raster's edge by noise, and has
  stretches patched with `tarred_gravel`, more of them along its edges.
  Shoulders run from gravel through gravelly sand to the verge; all of it is
  height-blended, so gravel sits in the cracks.
- A track is two wheel strips 0.7 m wide and 1.45 m apart with a grown crown;
  a footpath is one strip that comes and goes.
- The ground map follows: no grass on asphalt, shoulders and strips, at most
  0.4 on a track's crown, the land's own cover again 1 m outside the
  shoulder; strips are fully trampled. The ground cache's key now includes
  the roads, and its version is 3.
- Plants: `Land::clear_of_roads`. Trees and shrubs keep 2.5 m from a paved
  shoulder, 1.2 m from a track, 0.6 m from a path; saplings, weeds and reeds
  may stand at the shoulder's edge.
- Puddles: the puddle map has basins along the edges of the asphalt and in
  the ruts.

## Joins, ends and crowns (after Cody's first look)

- Main road or side street is no longer the nearest centre line, which cut
  junctions into steps. Each texel takes the street where it is more than
  1.5 m off the main carriageway (`STREET_JOIN`); the shader blends the four
  texels round the point and bends the line with noise, so one asphalt runs
  into the other along a ragged join.
- The road map's A channel is `broken`: 0 on a whole road, rising to 1 at an
  end that stops in the open. Asphalt that ends at a track breaks up over
  14 m with the track's dirt under it, a track that ends in grass over 9 m,
  a path over 5 m. Ends at the map's edge and at junctions are left whole.
  The ground map gives the land's grass back by the same share. The ribbons
  do not fade there yet.
- A kind is spread one texel into empty neighbours so the filtered edge has
  a kind to read on both sides.
- A track is drawn from its centre distance, not from the raster's ridge
  (which the half-metre texels blunt, and which made evenly spaced blobs of
  soil on the crown): grass to 0.42 m, wheel strip from 0.55 to 1.0 m, grass
  again by 1.2 m. Its edge is moved up to 0.2 m by 3 m lumps of noise, and
  outside the strips the soil shows through the grass in patches of about
  6 m, not everywhere. Grass is back half a metre outside a track, not 1 m.
- A paved road that simply stops (a dead end in the forest) breaks up the
  same way; the dirt under it thins to patches over the last of it, so no
  round end is left drawn in dirt. No ribbon is laid where a road is more
  than a fifth broken.
- The ground cache's version is 6.

## After Cody's second look

- **Dead ends.** The dirt under a dead end's asphalt was still laid inside
  the carriageway's round end, which showed as a disc. The road map's A
  channel now carries two things: 0 to 0.5 is the break-up (`broken`), 0.5
  to 1 a dead end going altogether (`gone`), dirt, shoulder and all. A paved
  road with no track going on is whole 22 m from its end, all dirt by 9 m
  and nothing by 5 m, which is more than the round end. A road that turns
  into a track keeps its dirt to the end, as before.
- Plant Road's dead end in the forest at (690, 1000) is not meant to be
  one: the generator lays its lines to +1000, and the square runs to +1048
  (see 0040). The same holds for the farm track south and the riverbank
  path. They need the generator to carry them to the edge.
- **Junctions.** A street met a main road in a line because a texel was
  one asphalt or the other. The road map's R byte now holds the kind in
  its low three bits and the street's share of the asphalt in the five
  above; the share grows over 8 m (`STREET_JOIN`) and the shader blends the
  two sets by it.
- The edge distance of asphalt is taken at load from all the paved lines
  together, not from the one road the generator stamped last, and no
  shoulder is left inside a carriageway. Before, the main road's edge and
  shoulder ran across every street's mouth, and the tar patches that follow
  an edge drew a dark band there.
- Those edge patches are now separate patches, not a stripe along the edge.
- **Forest floors.** `forrest_sand_01` and `forest_floor` are two to three
  times as bright as the turf and field soil beside them (mean linear
  albedo 0.16 and 0.24 against about 0.08), so the forests read as pale
  sand. The shader brings the three floor layers down with a tint
  (`layer_tint`), leaves them as scanned where a road has laid the ground
  bare (the sand track), and lays `forest_ground_06` litter over a quarter
  to most of the pine floor. No texture was added or rebuilt. Not seen in
  the game.
- The ground cache's version is 7.

## Ribbons

- `terrain::ribbons` lays a strip of mesh along each paved road and track,
  one mesh per kind per 64 m cell, a row of vertices every metre, 2 cm above
  `height_at`, blended with a depth bias. Its shader
  (`terrain/ribbon.wesl`) draws only marks: wheel bands, oil and cracks on
  asphalt; rut floors, the earth beside them and their shading on tracks.
- Ribbons fade out by 140 m and are not laid on footpaths, on the bridge or
  over the brook crossings (`gap = 1`).
- The marks are procedural. No photographed decal is used, so no texture was
  added for them.

## Grip and sound

- `GroundMap::surface_at` asks the road first: asphalt is `Tarmac`,
  shoulders and footpath strips `Gravel`, a dirt track `Gravel` or `Mud` by
  the ground's wetness, the forest track `Sand`. The player's footsteps and
  the vehicles' tyres both use it.
- **Under the bridge the terrain gives no road answer**: the deck's own
  collider says `Tarmac`. The handoff lists the bridge with the asphalt; the
  result on the deck is the same.
- No surface exists for timber, so the temporary plank decks are `Gravel`.
- **Sound sets: all missing.** The audio manifest has no footstep set and no
  tyre set for any surface, and no audio code reads a `Surface` yet; the
  player's footfalls carry their surface and nothing plays from it. Grip is
  defined for every surface in the vehicles' chassis definitions. Tarmac,
  gravel, grass, mud and sand each need a footstep set and a tyre loop;
  timber needs a surface of its own when B6 builds the plank bridges.

## Temporary crossings

- `world::crossings` is the one module B6 deletes: a plain slab with four
  piers for the Tysna bridge (X 300, Z -571 to -489, top at 7.0 m, 9 m wide;
  a metre onto each abutment, which is level with it) and plank decks 4 m
  and 1.5 m wide over the brook, found from the road data's gaps.

## The map

- The map sheet draws paved roads solid and to scale, tracks dashed and
  footpaths dotted, from the centre lines.
- `gen_slice01.py` changed in two ways while this was done:
  - the town, the village and the yards have rounded, wandering outlines
    instead of ruled rectangles, which showed from the air;
  - a road point's baked `y` is taken from the terrain as the engine
    triangulates it, not bilinearly, so the lines lie within 3 cm of
    `height_at` everywhere outside the gaps (four points on the brook's banks
    were up to 8 cm off).

## M3b: two lanes, three lines to the edge, joins without steps

Handoff M3b (2026-12-25). All of it is in `tools/map/gen_slice01.py`, the
only source of the map; the engine's code did not change, only its tests.

- **Tables.** `west_lane` and `garden_lane` (tracks) are added; the old
  mill's point is at (-12, -466); `plant_road_south`, `farm_track_south` and
  `riverbank_path` have a control point beyond the square and their baked
  lines are cut on its edge (+1048), so the engine no longer takes them for
  dead ends. `size_m` is 2048. 21 lines, 10.7 km.
- **With those edits alone** (generated and compared before anything else
  was touched): flow, water, land use and forest depth identical; heights
  differ by up to 0.14 m round the lanes, in the strip beyond +1000 and on
  the last span of the two lines whose curve the new point bends (to
  0.27 m); 29 samples elsewhere by 5 to 15 mm, where the riverbank path's
  points moved along their own line.
- **Two lines were found wrong and were moved.** The riverbank path lay on
  the waterline from X 630 and in the river from X 850 (152 of its 216
  points were gaps), so "the same distance from the bank" would have put
  the new point in the water too. It now keeps 10 m or more from the water
  and starts on Embankment Street's end; the lodge river path ends on it at
  (800, -452). The lodge track started 9 m off Plant Road, in its ditch; it
  starts on the road at (470, 372).
- **Heights at joins.** Each road's height along its line was smoothed on
  its own, so two roads disagreed where they met: 0.7 m in 6 m on the main
  road at the south gate, a 1.6 m drop off Embankment Street's west end,
  tracks dipping through Plant Road's ditches. Now:
  - the heights of all lines are decided first, the greatest road first,
    and a lesser one comes to a greater one's height wherever it lies on
    it, easing over 1.4 times its smoothing length;
  - an end inside the map meets the ground there instead of the mean of the
    ground ahead (not the two ends at the bridge, which keep their ramps);
  - camber flattens where two paved roads meet;
  - ditches stop 12 m short of a road's end inside the map and short of
    every road that joins it;
  - the sides of a cut or fill run out three times its height (up to 15 m),
    so none is steeper than 1 in 2;
  - a last pass eases creases (slope changing by more than 0.10 to 0.22 in
    one metre) outside roads, ditches, 12 m of the Tysna, 8 m of the brook
    and 60 m of the bridge. It removes a seam in the north bank's scarp at
    (696, -848), where the land stepped 0.46 m between two samples.
- **Result**, change of grade between successive 2 m steps of a centre
  line, worst case, away from the bridge and the brook's plank decks: paved
  9.9 % to 1.6 %, tracks 21.9 % to 4.0 %, footpaths 75 % to 25 %. Steepest
  paved grade 14.6 % to 5.6 %. Footpaths still go straight down the scarps
  at 30 to 40 %; that is the lie of the land, not a step.
- **What changed against the committed map.** Heights at 82,730 samples
  (2 %), most by centimetres; the most is 1.0 m, where the ford's north
  path now has a cut and a ramp on the scarp at (120, -720). The river's
  and the brook's beds are identical, the ground within 70 m of the bridge
  is within 3.4 cm, and `water.json`, the flow map and the forest depth are
  byte for byte the same. Land use differs at 193 texels (meadow to wet
  meadow under paths and at the abutments): it is now decided on the land
  without the roads, so moving a road no longer moves it.
- The ground cache needs no new version: its key hashes the heights, the
  rasters and the road points, so it rebuilds itself on the first launch.
- **Left as found:** the bridge's abutments and the ends of the brook's
  plank decks are vertical faces under their decks; the field path ends
  3.6 m from the ford path's end; the brook's line in `water.json` stops at
  Z +1000 although the square runs to +1048.
- **Not seen in the game.** Checked by the generator's own comparison, the
  tests in `world::map::roads` (edge ends whole, lanes read as track and
  join their streets unbroken, baked lines within 3 cm of the terrain) and
  the rest of the suite.

## Not measured

- The ground shader's frame cost before and after, at High and Ultra.
- Texture memory in the running game (the figures above are file sizes).
- Whether tiling shows on the roads.
- None of the above was filmed or pictured; the checks are the tests in
  `world::map::roads`, `ground::map`, `ground::surfaces`, `terrain::ribbons`,
  `world::crossings`, `placement::plan` and `ui::hud::map_sheet`, and two
  launches to confirm the shaders compile.
