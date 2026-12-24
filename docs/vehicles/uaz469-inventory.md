# UAZ-469 asset inventory

Handoff V1, step 1. Measured 2026-12-23 from the files themselves with
`tools/vehicles/inspect_gltf.py` (standard-library Python; it reads the
glTF JSON and buffers and writes nothing but a report). Nothing was copied
into `assets/models/` for this step.

## Where the files are

Cody's three archives were unpacked, untouched, under the gitignored
`assets/source/vehicles/uaz469/`:

| Archive | Unpacked to | Unpacked size |
| --- | --- | --- |
| `VEH_UAZ469_Final.zip` | `final/` | 402 MB, 160 files |
| `VEH_UAZ469_Variants_1of2.zip` and `_2of2.zip` | `variants/` (one folder) | 584 MB, 170 files |

The folder also held `UAZ469_Audio.zip` and `Wormwood_Batteries.zip`. They
are not part of this handoff and were not opened.

## Frame, read from the files

| Item | Found | Handoff |
| --- | --- | --- |
| Units | Metres (`extras.metres` on the root, `Levels.json`) | Same |
| Up | +Y | Same |
| Forward | -Z: `axle_front` and both hubs at z = -1.190, `axle_rear` at z = +1.190, the nose at z = -1.870, the spare at z = +2.155 | Same |
| Driver's side | -X: `steering_wheel` at x = -0.425 | Same |
| Origin | On the ground (lowest drawn point y = 0.000, the tyres), midway between the axles, on the centreline | Same |
| Rotation of the root | None; no node above the root | - |

## Every glTF

All files are glTF 2.0 with external `.bin` and PNG images, no extensions,
no skins, no cameras, one sampler (linear, trilinear, clamp to edge).
Triangles are as drawn, every instance counted; "unique" counts each mesh
once (the five wheels share one). Bounds are of the drawn geometry in the
vehicle's frame.

### Drivable hull (`final/Hull/`), import these

Four finishes, each with four levels. The sixteen files differ only in
materials and image paths: per level, the node names, transforms and mesh
references are the same in every finish, and all four finishes of a level
share one buffer in `Hull/`.

| Level | File suffix | Nodes | Meshes | Mesh instances | Primitives | Triangles | Unique | Buffer |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 0 | (none) | 188 | 137 | 141 | 704 | 198,950 | 172,694 | `VEH_UAZ469.bin`, 22,181,076 bytes |
| 1 | `_LOD1` | 26 | 21 | 25 | 40 | 61,431 | 51,359 | `VEH_UAZ469_LOD1.bin`, 3,778,700 |
| 2 | `_LOD2` | 28 | 19 | 25 | 29 | 15,948 | 12,276 | `VEH_UAZ469_LOD2.bin`, 987,048 |
| 3 | `_LOD3` | 7 | 2 | 6 | 9 | 3,200 | 2,432 | `VEH_UAZ469_LOD3.bin`, 219,504 |

Bounds at every level and finish: x -1.024 to 1.024, y 0.000 to 2.015,
z -1.870 to 2.155.

| Finish | Files | Images | PNG bytes used |
| --- | --- | --- | ---: |
| Clean | `Clean/VEH_UAZ469*.gltf` | 21 in `Clean/Textures/` | 108,895,314 |
| Weathered | `Weathered/VEH_UAZ469*.gltf` | 21 in `Weathered/Textures/` | 160,688,206 |
| Civilian | `Paint/VEH_UAZ469_Civilian*.gltf` | 6 in `Paint/Textures_Civilian/` (Body, Markings), 15 by `../Weathered/Textures/` | 161,588,162 |
| DarkGreen | `Paint/VEH_UAZ469_DarkGreen*.gltf` | 6 in `Paint/Textures_DarkGreen/`, 15 by `../Weathered/Textures/` | 161,485,603 |

Every image a file names exists. Across the four finishes there are 54
distinct PNG files.

### Measurements (the same at all four levels)

| Item | Found | Handoff |
| --- | --- | --- |
| Length with spare | 4.025 m | 4.025 |
| Width across mirrors | 2.048 m | 2.048 |
| Body width (`body` mesh) | 1.785 m | 1.785 |
| Height | 2.015 m | 2.015 |
| Wheelbase | 2.380 m | 2.380 |
| Track | 1.442 m (wheel centres at x = ±0.721) | 1.442 |
| Axle clearance | 0.300 m (lowest point of `axle_front` and `axle_rear`). The brake drums inside the wheels reach 0.244 m | 0.300 |
| Wheel | Radius 0.395 m, width 0.230 m, one mesh, five instances | Same |
| Wheel centres | y = 0.395; the spare at (0.126, 1.132, 2.040), turned 90° | - |

### Nodes

- Wheels: `wheel_fl`, `wheel_fr` under `hub_fl`, `hub_fr` under
  `axle_front`; `wheel_rl`, `wheel_rr` under `axle_rear`; `wheel_spare`
  under `spare_carrier`. At LOD3 all five hang from the root and there are
  no hubs or axles. The left wheels are turned 180° about Y and carry
  `spin_sign: -1`.
- Level 1 and 2 keep 24 pivots: the four doors and door tops, `hood`,
  `tailgate`, `spare_carrier`, `windshield`, `steering_wheel`, the two
  axles and hubs, five wheels, `top_canvas`, `top_bows`, `body`. Level 2
  adds `glazing_fr` and `glazing_rr` with scale (-1, 1, 1) under the right
  door tops. Level 3 has `body` and the five wheels only.
- Every moving node the handoff lists is present at LOD0 (doors and door
  tops, hood, tailgate, spare carrier, windshield, steering wheel, fuel
  caps and necks, needles, wipers, pedals, levers, lights).
- Dashboard controls, eleven: `ctrl_cargo`, `ctrl_choke`, `ctrl_fan`,
  `ctrl_fuel_sel`, `ctrl_hazard`, `ctrl_ignition`, `ctrl_lights`,
  `ctrl_reset`, `ctrl_search`, `ctrl_throttle`, `ctrl_wiper`.
- Lights, six empties: `light_head_l/r`, `light_tail_l/r`, `light_dash`,
  `light_high_beam`.
- Hinges carry their axis and travel in `extras` (doors Y, 0 to ∓70°; hood
  X, 0 to 70°; tailgate X, 0 to 90°, needs the carrier at 90°; carrier Y,
  0 to 90°; windshield X, 0 to -114°; hubs Y, ±30°).
- Sockets, twenty at LOD0 only: `socket_battery`, `socket_radiator`,
  `socket_plug_1` to `_4`, `socket_fuel_l/r`, `socket_jack`,
  `socket_jack_a/b`, `socket_roll`, `socket_cargo`, `socket_driver`,
  `socket_passenger`, `socket_rear_1` to `_5`. The `fuelcap_l_open` and
  `fuelcap_r_open` markers are there too.

### Materials (LOD0, fourteen)

| Material | Maps | Alpha | Emissive |
| --- | --- | --- | --- |
| UAZ / Body | Body | Opaque | - |
| UAZ / Interior | Interior | Opaque | - |
| UAZ / Pointer | Interior | Opaque | Interior base colour, factor (0.21, 0.18, 0.14) |
| UAZ / Powertrain | Powertrain | Opaque | - |
| UAZ / Canvas | Canvas | Opaque | - |
| UAZ / Canvas · transparent | Canvas | Blend | - |
| UAZ / Wheel | Wheel | Opaque | - |
| UAZ / Markings | Markings | Opaque; **Mask 0.5 in the two Paint finishes** | - |
| UAZ / Legends | Markings | Opaque | Markings base colour, factor 0.09 |
| UAZ / Glass | Glass | Opaque | - |
| UAZ / Glass · transparent | Glass | Blend | - |
| UAZ / Blue, RedLens, Green | Glass | Opaque | Glass base colour, factor 0 (lamps, off) |

Every material binds base colour, normal and one ORM image used both as
occlusion (R) and metallic-roughness (G, B); metallic and roughness factors
are 1. None is double-sided. Levels 1 to 3 keep nine of them (no Pointer,
Legends, Blue, RedLens, Green).

### Images (per finish, 21)

| Set | Size | Files |
| --- | --- | --- |
| Body, Interior, Powertrain | 4096 × 4096 | BaseColor, Normal, ORM each |
| Canvas, Wheel | 2048 × 2048 | the same |
| Glass, Markings | 1024 × 1024 | the same |

All are 8-bit PNG. RGB, except these with an alpha channel:
`Canvas_BaseColor`, `Glass_BaseColor`, and `Markings_BaseColor` in the two
Paint folders. Decoded, a finish is 9 × 64 MB + 6 × 16 MB + 6 × 4 MB =
about 700 MB as RGBA8 without mips.

### Animations (LOD0 only, four)

`fuelcap_l_open`, `fuelcap_l_close`, `fuelcap_r_open`, `fuelcap_r_close`,
1.23 s each. Each drives the cap's translation and rotation and the
**morph weights** of its neck (`fuelneck_l`, `fuelneck_r`: eight morph
targets each, the chain).

### Collision (LOD0 only, eighteen)

Empty nodes named `col_*` with `extras.role = "collision"`. They have no
mesh: the shape is in `extras` (`shape`, `points` in the node's own space,
`halfExtents`; `center` repeats the node's translation).

| Node | Parent | Shape | Points | Lowest point, m |
| --- | --- | --- | ---: | ---: |
| `col_body_frame` | `body` | hull | 16 | 0.510 |
| `col_body_nose` | `body` | hull | 24 | 0.822 |
| `col_body_bumper_front` | `body` | hull | 16 | 0.574 |
| `col_body_bumper_rear` | `body` | hull | 12 | 0.528 |
| `col_body_tub` | `body` | hull | 16 | 0.536 |
| `col_body_quarter_l`, `_r` | `body` | hull | 8 | 0.749 |
| `col_body_screen` | `windshield` | hull | 12 | 1.321 |
| `col_body_top` | `top_canvas` | hull | 20 | 1.842 |
| `col_body_spare` | `wheel_spare` | hull | 28 | 0.748 |
| `col_door_fl`, `_fr` | their door | hull | 10 | 0.640 |
| `col_door_rl`, `_rr` | their door | hull | 12 | 0.640 |
| `col_hood` | `hood` | hull | 20 | 1.065 |
| `col_tailgate` | `tailgate` | box | 8 | 0.760 |
| `col_floor_cab` | `body` | box, `walkable` | 8 | 0.682 (top 0.712) |
| `col_floor_cargo` | `body` | box, `walkable` | 8 | 0.713 (top 0.744) |

Together they span x ±0.890, y 0.510 to 2.015, z -1.870 to 2.151: inside
the drawn bounds. No wheel colliders.

### Wreck (`variants/Wreck/`), import these

| File | Nodes | Meshes | Triangles | Bounds min | Bounds max | Buffer |
| --- | ---: | ---: | ---: | --- | --- | --- |
| `VEH_UAZ469_WRECK.gltf` | 32 | 9 | 60,191 | -1.464, 0, -1.870 | 1.001, 1.685, 2.148 | `VEH_UAZ469_WRECK.bin`, 8,831,734 |
| `…_LOD1.gltf` | 32 | 9 | 14,950 | -1.463, 0, -1.868 | 0.999, 1.685, 2.135 | `…_LOD1.bin`, 2,120,486 |
| `…_LOD2.gltf` | 32 | 9 | 2,948 | -1.460, 0, -1.860 | 1.009, 1.686, 2.131 | `…_LOD2.bin`, 401,784 |
| `VEH_UAZ469_WRECK_RUSTED*.gltf` | the same three, sharing the same buffers | | | | | |

- Root `VEH_UAZ469_WRECK`; `body` (fixed shell), `hood` (rests at 34°),
  `tailgate`, `spare_carrier`; five wheel nodes (`wheel_fl/fr/rl` bare
  rims, `wheel_rr` with a flat tyre, `wheel_spare`), each its own mesh;
  no doors, hubs or axles. The hull sits 0.255 m lower than the live one.
- Thirteen sockets and nine collision nodes at **every** level.
- Three materials (`Wreck / Body`, `Mechanical`, `Wheel`), all opaque and
  **double-sided**. Nine images per finish: Body 4096, Mechanical 2048,
  Wheel 1024; 58.7 MB (burnt) and 58.5 MB (rusted) of PNG.
- No animations.

### Wheel item (`final/Item_Wheel/`), import this

`VEH_PART_WHEEL_UAZ469.gltf`: 2 nodes (the wheel and `mount` at
(0, 0.395, 0), turned 90° about Y), 1 mesh, 8,124 triangles, bounds
-0.395, 0, -0.115 to 0.395, 0.790, 0.115, buffer 501,096 bytes, one
opaque material, three 2048 images (byte-for-byte the Weathered Wheel
set), no animation.

### Superseded, not imported

`variants/Hull_FuelCaps/Clean` and `Weathered` (`VEH_UAZ469.gltf`, 182
nodes, 198,950 triangles, with their `.blend` files) and
`variants/Paint/VEH_UAZ469_Civilian.gltf` and `_DarkGreen.gltf` (182
nodes). The Final archive's LOD0 has the same geometry buffer and 188
nodes: the six more are collision nodes (18 against 12).

## Differences from the handoff

Nothing the handoff names is missing. Counts, sizes, names and the frame
agree. These points differ or are not in its table:

1. **The geometry is not wholly Cody's own.** Every glTF's
   `asset.copyright` and both archives' `CREDITS.md` say parts were
   adapted from two Sketchfab models under **CC BY 4.0**, and ask that the
   credit travel with the vehicle: "UAZ 469 1973 (Classic)" by zhe_kan
   (pressed wheel centre, towing hooks, hitch, hinge fittings, nose
   emblem) and "U469" by buh (@buh-late) (differential casings, a headlamp
   housing). The handoff asks for credits marked "generated by Cody" and
   an exception line like the item models'. CC BY allows this use with
   attribution, but it is not CC0 and not what the handoff says.
   `MATERIALS.md` lists the surface scans behind the textures: Poly Haven
   and ambientCG, all CC0.
2. **Collision shapes are data, not meshes.** The `col_*` nodes have no
   mesh to hide; points and half-extents are in `extras`. Fifteen are
   convex hulls and three are boxes (`col_tailgate` and the two floors);
   the handoff counts eighteen hulls with the tailgate among them.
3. **Three of the ten `col_body_*` shapes do not hang from the body.**
   `col_body_screen` is a child of `windshield`, `col_body_top` of
   `top_canvas`, `col_body_spare` of `wheel_spare` (so it swings with the
   carrier). The handoff has all ten as children of the body.
4. **The wreck's nine collision shapes are boxes**, some rotated, with
   half-extents and no points, direct children of the root, present at
   all three levels. The handoff calls them hulls.
5. **Twenty sockets**, not only those the handoff lists: also
   `socket_driver`, `socket_passenger`, `socket_rear_1` to `_5`,
   `socket_jack_a/b`. The tool roll is `socket_roll`.
6. **The fuel cap clips animate morph weights** on the necks as well as
   the caps' transforms.
7. **Emissive materials** (pointers, legends, three lamp colours) reuse
   their base colour image as the emissive map.
8. **Level 2 has two mirrored nodes** (`glazing_fr`, `glazing_rr`, scale
   -1 on X).
9. **The wreck's materials are double-sided**; the live hull's are not.
10. The archives' own notes say no check was run in Bevy.

Not a difference, for the record: "about 400 MB per finish uncompressed"
in the handoff; the PNGs are 109 to 162 MB per finish on disk and about
700 MB decoded.

## Hull R1 (handoff V6)

`VEH_UAZ469_Final_R1.zip` replaced the drivable hull on 2026-12-23. The
tables above describe the first archive; as imported, R1 has:

| Level | Nodes | Meshes | Triangles |
| --- | ---: | ---: | ---: |
| 0 | 196 | 141 | 198,950 |
| 1 | 28 | 23 | 61,431 |
| 2 | 30 | 21 | 15,988 |
| 3 | 7 | 2 | 3,200 |

What changed in it and how it was checked is in
`docs/decisions/0031-carry-parts.md`.
