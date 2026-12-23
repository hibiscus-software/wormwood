# 0026 — Vehicle import: UAZ-469 (handoff V1)

The UAZ-469 is an asset and a parked physics body. It loads in four
finishes at four detail levels, spawns from the F10 panel, rests on the
terrain on placeholder wheel contacts, can be shoved, and stops the player.
Nothing drives. The wreck loads and spawns as a static body.

## What the files are, against the handoff

The full inventory is `docs/vehicles/uaz469-inventory.md`. Triangle counts,
bounds, pivots, node names and the texture list agree with the handoff.
What differs:

1. **Licence.** The handoff calls the models Cody's own. Their
   `asset.copyright` and the archive's notes say parts of the geometry are
   adapted from two Sketchfab models under CC BY 4.0 ("UAZ 469 1973
   (Classic)" by zhe_kan, "U469" by buh). Cody chose to commit them with the
   credit: `assets/models/vehicles/CREDITS.md`, each file's
   `asset.copyright`, and the exception in `CLAUDE.md`.
2. **Collision shapes are data, not meshes.** Each `col_*` node carries its
   shape in `extras` (`role: "collision"`, a point list or half extents).
   There are 15 convex hulls and 3 boxes on the hull, 9 rotated boxes on the
   wreck, the same at every detail level.
3. **Three hull shapes do not hang under `body`**: `col_body_screen` is
   under `windshield`, `col_body_top` under `top_canvas`, `col_body_spare`
   under `wheel_spare`. Cody chose to follow the files, so they move with
   those parts (the spare's shape swings out with the carrier).
4. **20 sockets**, more than the handoff lists, and 6 lights. All are in
   the definition.
5. **The four fuel cap clips animate morph weights** (8 targets on
   `fuelneck_l` and `fuelneck_r`) as well as nodes.
6. **Emissive materials reuse their base colour map** as the emissive map.
7. **LOD2 mirrors two glazing nodes** with a scale of -1 on X.
8. **The wreck's materials are double-sided.**
9. **The archive's author did not check the files in Bevy.** They load
   as they are; nothing needed changing.

## Frame

- Metres, +Y up, **forward is -Z**, the driver sits at -X. glTF's forward
  is Bevy's, and Bevy's loader converts nothing by default, so a vehicle's
  `Transform::forward()` is its nose.
- The origin is on the ground, on the centreline, midway between the axles
  (wheelbase 2.380 m, track 1.442 m). The body rests with its origin at
  terrain height.
- Size 2.048 × 2.015 × 4.025 m over mirrors and spare; the body is 1.785 m
  wide. The lowest collision shape is 0.510 m off the ground; the axles
  clear 0.300 m and the brake drums 0.244 m, and have no shape.

## Where things are

| What | Where |
| --- | --- |
| Models (glTF without images, LFS) | `assets/models/vehicles/uaz469/{Weathered,Clean,Paint}/`, `uaz469_wreck/`, loose wheel in `assets/models/items/VEH_PART_WHEEL_UAZ469/` |
| Maps (tiered KTX2, LFS) | `assets/textures/vehicles/uaz469/…`, `uaz469_wreck/…`, `assets/textures/items/VEH_PART_WHEEL_UAZ469/` |
| Untouched archives (local) | `assets/source/vehicles/uaz469/` |
| Definitions | `assets/data/vehicles/uaz469.ron`, `uaz469_wreck.ron` |
| Code | `src/vehicle/` (`definition`, `spawn`, `lod`, `pose`, `clips`, `body`, `debug`) |
| Tools | `tools/vehicles/`: `inspect_gltf.py`, `import_vehicles.py`, `films.py`, `captures.py` |

`import_vehicles.py <archive folder>` rebuilds the models from the
archives; `tools/compress_textures` (jobs in `assets/textures/compress.ron`)
rebuilds the maps. The model folder is the archive's `Hull/` folder as it
is, so the paths inside the files still hold.

## Textures

BC7 sRGB base colour and emissive, BC5 normals, BC7 linear ORM, full mip
chains, no supercompression (so the size on disk is the size in video
memory). Ultra is the source size (4096 for the large sets); each tier
below halves it.

| Set | Maps | Low | Medium | High | Ultra |
| --- | --- | --- | --- | --- | --- |
| One full finish (Weathered or Clean) | 21 | 3.6 MiB | 14.5 MiB | 58.0 MiB | 232.0 MiB |
| A paint finish, over Weathered | 6 | 1.1 MiB | 4.3 MiB | 17.0 MiB | 68.0 MiB |
| Wreck, one finish | 9 | 1.3 MiB | 5.3 MiB | 21.0 MiB | 84.0 MiB |
| Loose wheel | 3 | 0.3 MiB | 1.0 MiB | 4.0 MiB | 16.0 MiB |

All four detail levels of a finish share its maps, so a finish is paid for
once however many jeeps and levels are on screen. The paint finishes
(Civilian, Dark green) bring six maps of their own and take the rest from
Weathered. 1,041 MiB are committed through LFS in all.

Two things the compressor had to learn: canvas and glass base colours are
blended, so their mip chains are plain averages (`alpha: (blend: true)`),
where cut-out maps keep their coverage; and `bind_textures` now also binds
an `emissive` map.

Glass is `StandardMaterial` alpha blending as the files ask for it. The
project has no transparent path of its own yet; it reads well from outside
and from the driver's seat (stills below), with no sorting faults seen.

## The definition

One `.ron` a vehicle in `assets/data/vehicles/`; nothing in the code names
the UAZ. A file gives the finishes (model path per level, texture folders),
changeover distances, shadow rule per level, mass, centre of mass, the box
its inertia is taken from, wheels, moving parts (node, axis, range),
sockets, lights, collision shapes, clips and the placeholder contact. At
start the loader reads every level's glTF and stops with the name of
anything the data mentions that the files lack. Each detail level drops
nodes, so only level 0 must have them all.

The UAZ: 1,650 kg, centre of mass (0, 0.62, -0.09), inertia of a 1.785 ×
2.015 × 4.025 m box. The wreck's 1,100 kg and its changeovers at 30 and
90 m are my estimates; the handoff gave none.

## Detail levels

Not Bevy's `VisibilityRange`: that fades by dithering every mesh of every
level each frame and keeps all four scenes alive. `vehicle::lod` spawns a
level's scene when it is first wanted and shows exactly one:

- Changeovers at 20, 60 and 150 m from the camera, with a 3 % band either
  side so a camera sitting on a line does not flicker.
- A switch waits until the new level's scene is spawned and its maps are
  bound, so nothing pops in untextured.
- The 198,950-triangle level 0 scene is loaded inside 30 m and dropped past
  40 m; the other levels stay once made.
- Shadows: levels 0 and 1 always cast; level 2 only when far tree shadows
  are on (Ultra); level 3 never.
- The panel (or `WORMWOOD_VEHICLES`) can hold a level.

Triangles: 198,950 / 61,431 / 15,948 / 3,200; wreck 60,191 / 14,950 /
2,948.

Moving parts are posed from `VehiclePose` (degrees per part, steer, wheel
spin), which every level reads, so a held-open door stays open across a
changeover. Level 3 has no hubs; its wheels steer themselves.

## The body

One Avian rigid body per vehicle, dynamic for the UAZ and static for the
wreck, with mass, centre of mass and inertia set from the data (Avian's
own estimates are switched off). The collision shapes are children of the
root, not of the drawn scene, so they exist at every detail level and
before any scene has loaded; `VehiclePose` places them, so a shape under a
door, the hood, the windshield or the spare carrier follows it.

### Collision layers

New layer `Vehicle`. Who collides with whom:

| | Terrain | Player | Dynamic | Item | Vehicle |
| --- | --- | --- | --- | --- | --- |
| Terrain | | yes | yes | yes | yes |
| Player | yes | | yes | | yes |
| Dynamic | yes | yes | yes | yes | yes |
| Item | yes | | yes | yes | yes |
| Vehicle | yes | yes | yes | yes | yes |

The player's move-and-slide and the interact ray also see vehicles.

### Placeholder contact (V2 replaces it)

A ray down the body's vertical from each wheel centre; a spring and damper
(5 Hz, critically damped, sharing the weight by the centre of mass) push
along the ground normal, and a second spring holds the contact point where
it first touched, up to 0.45 of the load, so a parked jeep does not creep.
It does not wake a sleeping body.

## Checks

Headless, in `src/vehicle/tests.rs` (they run with `cargo test`):

| Check | Result |
| --- | --- |
| Flat ground | Asleep after 0.5 s, origin at 0.000 m, wheels carry the weight |
| 15° slope | Asleep after 0.5 s, moved 2.6 mm |
| 30° slope | **Slides**: 13.9 m in 5 s, 5.5 m/s and still gaining; it does not tumble or sink. The hold is 0.45 of the load and tan 30° is 0.58 |
| Dropped from 1 m | Lowest point 28 mm into the springs, no bounce above the drop, asleep after 1.03 s |
| Mass, centre of mass, inertia | As the data |
| Hulls | 15, all convex to 1 mm, all inside the body's bounds |
| Floors | A box dropped into the cab and one into the cargo bed land on the floors and stay |
| Definition | Loads; every named node resolves at level 0 |

In the game, filmed (`tools/vehicles/films.py`; films in
`docs/screenshots/26/`, 1280 × 720, release build, High):

| Film | What it shows |
| --- | --- |
| `vehicle_panel_first_person.mp4` | F10 spawns a jeep 5 m ahead; shapes, centre of mass and wheel rays drawn; every part turned through its range with its shape following; steer and spin; the clips; a shove at each corner (the jeep turns, settles and sleeps again); then each level held in turn |
| `vehicle_clips_first_person.mp4` | The right fuel cap unscrews, hangs on its chain and goes back, close up |
| `vehicle_walk_free_fly.mp4` | The player walks into the jeep's side and is stopped, walks all the way round it, then sprints into it: he stops against it and is not thrown; the jeep is nudged slightly |
| `vehicle_hood_free_fly.mp4` | Jumps over the bumper onto the hood, stands there, walks off |
| `vehicle_levels_first_person.mp4` | In from 162 m to 3.6 m and out to 167 m with the panel naming level and distance: level 3 at both ends, level 0 up close, and level 0's scene unloaded again on the way out |

The pivots are where the nodes put them and look right in the frames I
checked: doors hinge at their front edge, the hood at the scuttle, the
tailgate at its lower edge, the spare carrier at its right post, and each
part's collision shape goes with it. Cody should judge the windshield fold
and the steering wheel in the panel film.

**The player cannot walk onto the cab floor or into the cargo bed**, top
on. The capsule is 0.70 m wide and a front door's opening is 0.67 m; the
headroom is 1.13 m in the cab and 1.10 m in the bed, and the crouched
capsule is 1.15 m. The floors themselves work (test above). This is for the
seat and entry work to settle (V4), or needs a top-off variant.

Stills, 1920 × 1080, Ultra (`tools/vehicles/captures.py stills`): for each
of the four finishes and both wreck finishes, every level held side by
side, level 0 on the left, as `<vehicle>_<finish>_<noon|night>_<dry|rain>.png`;
and `glass_outside_*`, `glass_inside_*`. 23:00 has no light but the stars
and is black as the game exposes it, so the night stills are seven stops
over: the paint reads and nothing glows.

I checked single frames of each film, not the films in motion: whether a
changeover pops, and how the shove and the sprint look as movement, are
for Cody to watch.

## Frame time and memory

Release build, RTX 5070 (12 GB), i9-12900K, 2026-12-23. The usual
open-field view (`WORMWOOD_CAPTURE_SHOT=field`, 13:00, clear, vsync off,
900 frames of warm-up, 600 measured), **1920 × 1080** offscreen, not the
handoff's 1440p: Cody plays at 1080p. Jeeps parked in rows of five in the
view, the first row 10 m out and rows 6 m apart, so 1 and 10 are all at
level 0 and 50 are spread over levels 0 to 2 (the far rows are partly
behind the crest of the hill; `field_<tier>_<count>.png`). One run each;
run to run spread is about 1 ms.

| Tier | UAZ-469s | Frame, mean | Over empty | GPU, mean | Over empty | Most video memory in use |
| --- | --- | --- | --- | --- | --- | --- |
| High | 0 | 21.12 ms | | 9.76 ms | | 4,595 MiB |
| High | 1 | 21.95 ms | +0.8 ms | 10.00 ms | +0.2 ms | 4,850 MiB |
| High | 10 | 22.85 ms | +1.7 ms | 10.09 ms | +0.3 ms | 5,015 MiB |
| High | 50 | 24.18 ms | +3.1 ms | 10.36 ms | +0.6 ms | 4,853 MiB |
| Ultra | 0 | 29.88 ms | | 13.05 ms | | 8,698 MiB |
| Ultra | 1 | 28.79 ms | -1.1 ms | 13.20 ms | +0.1 ms | 8,948 MiB |
| Ultra | 10 | 31.71 ms | +1.8 ms | 13.49 ms | +0.4 ms | 9,247 MiB |
| Ultra | 50 | 32.02 ms | +2.1 ms | 14.02 ms | +1.0 ms | 8,986 MiB |

The game is CPU-bound in this view, so the GPU column is the cleaner
reading: 50 jeeps cost 0.6 to 1.0 ms of GPU time. The frame column moves
by more than that and not steadily (Ultra with one jeep reads faster than
empty), which is the run to run spread plus the CPU's share of drawing 188
nodes a jeep at level 0. p99 was 70 to 90 ms in every run, the empty ones
included: the hitches are not the vehicles'.

Video memory is the whole card's from `nvidia-smi` (1.6 GB of it other
programs'), sampled each second. A jeep adds about 250 MiB on either tier,
more than its maps (58 MiB High, 232 MiB Ultra), and 50 read lower than
10: the figure is too coarse to trust beyond "a few hundred MiB, once".
Maps and meshes are shared between jeeps, so the count should not matter.

## What looks wrong in the model

Nothing in the meshes or maps looked wrong at any level, finish or light.
What is worth knowing:

- **Level 3 (and the wreck's level 2) cast no shadow**, by the data. Held
  close they look afloat (the right-hand jeep of every row still); at
  150 m, where they are shown, it does not read.
- **The jeep does not get wet.** In the rain stills the ground darkens and
  puddles and the paint stays dry: vehicle materials are plain
  `StandardMaterial` and know nothing of the project's wetness.
- **No shapes for seats, pillars, door frames, axles or drums.** With a
  door open the side of the cab is open from sill to roof.
- `col_body_frame` has one corner 0.25 mm proud of the hull its other
  points make. Harmless; the convexity test allows 1 mm.

Not the model: `WORMWOOD_CHARACTER_NONE=1` stops the game with "entity
despawned", with or without a vehicle in the scene. It was like that
before this work; the stills are taken from where the player's body is
out of frame instead.

## For V2

- Replace `src/vehicle/body/contact.rs` whole. `WheelContacts` is what the
  panel draws; keep it or change `debug/draw.rs` with it.
- The wheel data is in the definition (`wheels`: radius 0.395, width 0.230,
  steer range ±30°, nodes, spin sign: -1 on the left). `VehiclePose.steer`
  and `.spin` already turn the hubs and wheels at every level; drive them.
- Axles and drums have no collision shape and hang 0.24 to 0.30 m off the
  ground, below the lowest hull (0.51 m). Suspension travel decides whether
  they need one.
- The inertia is a solid box's. If the jeep rolls too easily or too
  stiffly, `inertia_scale` in the data is there for it.
- The body sleeps; anything that should move a parked jeep has to wake it.
- 30° is past what the hold spring keeps. Real tyres on grass would hold
  about the same; decide with the tyre model.
- Glass, lights and clips: lights are named nodes with emissive materials
  and no light sources yet; the clips are morphs and play only at level 0.
