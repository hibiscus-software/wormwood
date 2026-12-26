# 0055 — The trucks: GAZ-66 and Ural-4320 (handoff VT1)

Both trucks spawn from the Vehicle tab, drive, and work as the jeep does:
doors, seats, lights, gauges, parts at sockets, fuel and fluids, wear and
failure. Everything new is a feature of the definition format. No code
names a vehicle. The jeep's file changed by two renames only, and every
number its tests print is the same as before (see "The jeep").

## Defaults taken for Cody's six questions

Each is one line of data in the truck's file.

| Question | Built as | The line |
| --- | --- | --- |
| Diesel as its own fuel | Yes. Petrol in the Ural's tank, or diesel in the GAZ-66's, is refused as "Wrong fluid" | `powertrain.fuel_kind: Diesel` |
| Two batteries for the Ural | Yes. It needs both; the weaker one is the one the starter has | two slots with `role: Battery` |
| Glow plugs | The Ural has no plug slot at all. A cold diesel cranks longer instead | no `Plugs` slot; `cold_start: (below_c: 5.0, times: 2.5)` |
| Truck wheels carried by hand, slowly | Yes. 80 kg and 150 kg, hands only; pace falls to 0.3 of walking at 150 kg | `vitals.ron` `carry.most_kg`, `carry.crawl` |
| Riding in the bed | Seated only. The bed can be walked on when the truck is parked | bench seats' `doors` with `floor:` |
| Tilted cab | The key does not turn and the starter does not work: "Cab is tilted" | `controls.ignition.blocked` |

## Not met, or not as the handoff has it

1. **The log.** VT1's target was a 0.3 m log with every wheel loaded.
   The model lets each axle move 0.08 m either way (`Rig.json`, checked
   there against 35 mm of tyre clearance at the bogie), so the two rear
   axles can stand at most 0.16 m apart, and 0.3 m needs 0.30 m. VT1b
   replaced the target, without more travel: 0.15 m with all six
   wheels loaded, and 0.3 m without stopping or grounding.
   - **0.3 m: met.** Across at a crawl in low first, never slower than
     0.33 m/s, nothing but tyres touching the log (the log has
     `CollidingEntities`; a 0.9 m log is reported as grounded and not
     crossed, so the check does fire). One axle of the bogie is in the
     air while the other is on top, 2.2 s in all.
   - **0.15 m: not met, by about a centimetre.** With the middle axle
     on top of the log the frame's tail is lifted 1.4 times as far as
     that axle (the front axle is the hinge, 3.5 m ahead; the rear axle
     is 1.4 m further back), so the rear wheels have to hang 0.175 m
     below the middle ones. They have the 0.16 m of travel and 7 to 9
     mm of the middle axle's bump stop. They are off the ground for
     0.37 s; the front four wheels are loaded all the way and the beams
     tilt 6.9 of their 8.0 degrees.
   - **The thickest log crossed with all six wheels loaded is 0.12 m**
     (beams at 5.8 degrees); at 0.13 m the rear axle begins to hang.
     `the_bogie_follows_a_log` holds 0.12 m to every wheel loaded and
     0.3 m to not stopping and not grounding, and prints all three.
   - What would meet 0.15 m, for Cody to choose: 2 cm more droop
     (`suspension.travel_down` 0.10, which is every axle's as the data
     stands: the beams would tilt about 7 of their 8 degrees, and no
     tyre comes nearer the platform, since it is upward travel that the
     35 mm limits; not tried); or a target of 0.12 m.
2. **The trucks' source models have no stated licence.** The archives say
   the trucks were built on "GAZ-66 Soviet Truck.zip" and "Soviet Truck
   Ural 4320.zip", which Cody supplied, and name no author, link or
   licence; the glTF files have no `asset.copyright`. The jeep's two
   borrowed models were CC BY 4.0 and are credited. The trucks' models
   and maps are in a commit of their own ("add truck models and maps"),
   committed through LFS as the jeep's are and not pushed;
   `assets/models/vehicles/CREDITS.md` says they are not to be
   distributed until Cody names the sources. The data files and their
   tests need that commit: without it they go too. The wrecks also use one
   texture from Public Domain Pictures (CC0), which is neither of the two
   sites `CLAUDE.md` allows; no exception was written into `CLAUDE.md`.
3. **Standing loose in a moving bed** is not supported and was not
   tested in code. The bed's floor is a collider of a moving body and the
   player is a capsule that nothing carries along, so the truck is
   expected to drive out from under them and the tailgate or the cab's
   back to push them. On the list to check in game.
4. **Not built from the models:** the bogie's rods (`rod_*`), the
   propshafts, the Ural's bench supports and legs, the GAZ-66 cab stay's
   elbow (the two links go between their end angles), window winders,
   vents and visors. They stay as drawn.
5. **Unknown dashboards.** The GAZ-66 archive gives no needle sweeps, so
   its needles stay at rest. The Ural's wiper sweep is not given: VT1
   left its wipers parked, and VT1b gave them a sweep of 100 degrees
   read off the model's spindles, blades and panes (0056, "The Ural's
   sweep"). See "Controls and gauges".

## The models, as found

`tools/vehicles/inspect_gltf.py` on the level 0 scenes. Metres, +Y up,
-Z forward, the driver at -X, the origin on the ground.

| | GAZ-66 | Ural-4320 | GAZ-66 wreck | Ural-4320 wreck |
| --- | --- | --- | --- | --- |
| Nodes | 177 | 198 | 59 | 58 |
| Triangles by level | 236,772 / 83,951 / 20,770 / 4,696 | 259,662 / 89,826 / 23,936 / 5,322 | 76,388 / 18,124 / 4,209 | 79,837 / 18,957 / 5,488 |
| Size, m (w, h, l) | 2.423, 2.519, 5.853 | 2.721, 3.005, 7.512 | 2.929, 2.648, 6.235 | 2.872, 2.668, 8.144 |
| Collision shapes | 30 | 32 | 26 | 27 |
| Sockets | 30 | 29 | 20 | 14 |
| Lights | 6 | 19 | 0 | 0 |
| Clips | 4 | 2 | 0 | 2 |
| Wheelbase | 3.300 | 3.525 + 1.400 | | |
| Front track | 1.800 | 2.000 | | |
| Wheel radius | 0.5435 | 0.6291 | | |

**GAZ-66.** Wheels `wheel_fl/fr/rl/rr/spare`; `axle_front`, `axle_rear`,
`hub_fl/fr`. Collision: `col_bench_l/r`, `col_body_carrier`, `_frame`,
`_front`, `_locker`, `_motor`, `_tank_l/r`, `_transfer`, `col_cab_back`,
`_core`, `_front`, `_roof`, `_sill_l/r`, `col_door_fl/fr`,
`col_floor_cab`, `col_floor_cargo`, `col_platform_canopy`,
`_curtain_l/r`, `_front`, `_l`, `_r`, `_wheelbox_l/r`, `col_tailgate`,
`col_top_front`. Sockets: `socket_battery`, `_cargo`, `_driver`,
`_fuel_l/r`, `_jack`, `_jack_fl/fr/rl/rr`, `_passenger`, `_plug_1..8`,
`_radiator`, `_rear_1..8`, `_roll`, `_wheel_brace`. Lights:
`light_cab`, `_dash`, `_head_l/r`, `_tail_l/r`. Clips:
`fuelcap_l_open/close`, `fuelcap_r_open/close` (0.6 s). Moving parts:
`cab`, `cab_stay`, `cab_stay_upper`, `cab_lock_lever`, `door_fl/fr`,
`tailgate`, `bench_l/r`, `spare_carrier`, `battery_lid`, `fuelcap_l/r`,
`steering_wheel`, `lever_gear`, `lever_handbrake`, `lever_transfer_a/b`,
`lever_pto`, `pedal_*`, `wiper_l/r`, `needle_air/amp/fuel/oil/speed/temp/tyre`,
`top_canvas`, `top_bows`, 26 `ctrl_*` and `horn_button`, `dip_switch`.

**Ural-4320.** Wheels `wheel_fl/fr/ml/mr/rl/rr/spare`; `axle_front`,
`axle_mid`, `axle_rear`, `hub_fl/fr`; `bogie_l/r`. Collision:
`col_bench_l/r`, `col_body_battery`, `_bumper`, `_engine`, `_rails`,
`_tank`, `_toolbox`, `col_cab`, `col_door_l/r`, `col_floor_cargo`,
`col_front_cargo`, `col_hood`, `col_roof_rack`, `col_side_cargo_l/r`,
`col_spare_carrier`, `col_step_l/r`, `col_tailgate`,
`col_toolbox_back/front/inner/lid/outer`, `col_top_front`, `_roof`,
`_side_l/r`, `col_wing_l/r`. Sockets: `socket_battery`, `_battery_2`,
`_cargo`, `_driver`, `_fuel_l`, `_jack`, `_jack_fl/fr/ml/mr/rl/rr`,
`_passenger`, `_passenger_2`, `_radiator`, `_rear_1..12`, `_roll`,
`_wheel_brace`. Lights: `light_brake_l/r`, `_cab`, `_dash`, `_fog_l/r`,
`_head_l/r`, `_indicator_l/r`, `_reverse_l/r`, `_roof`, `_side_l/r`,
`_spot_l/r`, `_tail_l/r`. Clips: `fuel_cap_l_open/close` (0.6 s).
Moving parts: `hood`, `hood_prop`, `door_fl/fr`, `tailgate`, `bench_l/r`,
`spare_carrier`, `battery_lid`, `toolbox_lid`, `roof_rack`, `fuel_cap_l`,
`steering_wheel`, `lever_gear`, `lever_handbrake`, `lever_transfer_a`,
`pedal_*`, `wiper_l/r`, `needle_amp/aux/fuel/oil/speed/tacho/temp/tyre`,
`top_canvas`, `top_bows`, 24 `ctrl_*`.

Where the handoff and the model differ, the model's names are used:

- The Ural's door shapes are `col_door_l/r` (the parts are `door_fl/fr`);
  its fuel cap is `fuel_cap_l` (the GAZ-66's are `fuelcap_l/r`).
- The Ural has one transfer lever, `lever_transfer_a`. The archive's
  `Checks/Controls.csv` calls it the centre differential lock
  (provisional). The range has no lever in the model; `ctrl_dash_lever_l`
  stands in for it.
- The Ural has no air gauges; its `needle_tyre` is held at a healthy
  reading.
- The Ural has front indicators only as a lamp material on the cab; the
  rear ones are lights without a lens of their own.
- The GAZ-66's last detail level is one mesh with the cover baked in, so
  a GAZ-66 spawned without its cover keeps level 2 as its last. The Ural
  keeps separate nodes at every level.
- The wrecks' shapes hang under their moving parts and move with them.

## What the engine gained

Each is data in the definition; the jeep's file does not use it unless
said.

1. **Any number of axles.** `chassis.axles` is a list; wheels, loads,
   brakes, differentials, readouts and tuning sliders follow its length.
2. **Balance bogie.** `chassis.bogie: (axles: (1, 2), beams: (..), arm: 0.7)`.
   On each side the spring is at the beam's pivot: it feels the mean of
   its two wheels' travel and each wheel gets half of what it makes
   (`suspension::beam_loads`). A wheel at the end of its droop carries
   nothing; each meets its own bump stop. The beams tilt in the pose by
   `asin(half the wheels' difference / arm)`, the README's formula.
3. **Gearboxes of any length.** `gearbox.forward: [..]` and
   `dash.gear.forward: [..]`. This is the jeep's rename: its four ratios
   and four lever poses moved into lists, same numbers, same order.
4. **Centre differential.** An axle's `driven: Centre(share)` takes that
   share through an open centre differential; the key and lever that
   engage the jeep's front axle lock it. The GAZ-66 uses the jeep's
   scheme (`Selectable`).
5. **Diesel.** `fuel_kind`, read by the tanks, the cans (`fluids` on the
   jerrycan now lists diesel) and the engine: no spark, no choke, no
   backfire; `cold_start` multiplies the cranking time below its
   temperature. `tanks: 1` for one tank.
6. **Several batteries.** Every slot with `role: Battery` must be fitted
   for anything electric. The starter has the weakest one's condition.
   They charge and drain as one.
7. **Tilting cab.** A panel may carry seats, controls, doors and shapes
   (they are children of its part). `empty: (seats, refusal)` keeps it
   still while someone sits there; `needs` keeps it still with a door
   open and keeps the doors shut while it is up; a seat's `needs` and the
   key's `blocked` refuse the seats and the key. Each refusal is words on
   the HUD.
8. **A bed people ride in.** A seat's `doors` may be a way from the bed
   (`floor: height`): it is offered to someone whose eyes are over the
   floor and within 4 m. A way with `opens: false` (the ground behind the
   tailgate) is offered only while the tailgate lies open, and getting
   out never opens it. Getting off a bench puts the rider on the deck,
   upright where there is the height and crouched under the cover. A
   bench folds as a panel, only when empty.
9. **Cover and rack.** `options: [(id, nodes, collision, baked_from)]`.
   A vehicle spawned with `Omitted(bits)` hides those nodes, switches
   those shapes off and never shows a level the option is baked into.
10. **Lamp groups and gauges.** `lamps.more` lists any lamp material with
    what lights it (`Lights`, `Bright`, `Brake`, `Reverse`, `Nothing`);
    `dash.tacho`; `dash.fixed` holds a needle at an angle.
11. **Heavy parts.** `VEH_PART_BATTERY_HEAVY`, `VEH_PART_RADIATOR_HEAVY`,
    two plug slots on the GAZ-66 (one a bank), the two wheel items, and
    `jack.points`: the socket each wheel is lifted at.
12. **Reach and views.** Nothing was needed for reach: the cab doors'
    shapes are 0.71 m (GAZ-66) and 0.74 m (Ural) from the eyes of someone
    standing at the door, against a reach of 2.0 m. Seat views and the
    third-person distance are the trucks' own `seating` blocks.

Also: the course checks' shift points are now a share of the engine's
limit (the jeep's are the numbers they were), and the Checks page runs on
the nearest vehicle, or makes the one chosen on the spawn list, and
offers a gear-limit check for every gear the vehicle has.

## The jeep

`uaz469.ron` changed in two places, both renames: `gearbox.forward:
[4.12, 2.64, 1.58, 1.0]` for `first..fourth`, and the gear lever's four
poses as `dash.gear.forward: [..]`.

Compared number for number: the vehicle tests were run at the commit
before any engine change (37b6a1a) and now, both with `--nocapture`, and
every line the earlier run prints (317 lines: the course checks, the
handling rows, the wear and engine tables, to the last digit printed) is
printed the same now. Two of the earlier run's tests could not run there
for want of a map file and are not in the 317.

## The data, and where it is from

| | GAZ-66 | Source | Ural-4320-10 | Source |
| --- | --- | --- | --- | --- |
| Kerb mass | 3,440 kg | handoff; maker's figure | 8,000 kg | handoff |
| Engine | ZMZ-66 V8 petrol, 284 N·m at 2,000 to 2,500, limited at 3,300 | handoff (115 hp at 3,200, 284 N·m); curve shape assumed | YaMZ-236M2 V6 diesel, 667 N·m at 1,300, governed at 2,275 | handoff (180 hp at 2,100, 667 N·m); curve shape assumed |
| Gears | 6.55, 3.09, 1.71, 1.00; R 7.77 | handoff | 5.26, 2.90, 1.52, 1.00, 0.66; R 5.48 | handoff ("verify": not verified) |
| Transfer | 1.00 / 1.982 | handoff | 1.30 / 2.15 | handoff |
| Final drive | 6.83 | handoff | 7.32 | handoff |
| Drive | rear, front selectable | handoff | all three, a third to the front through a lockable centre | handoff; the third is assumed |
| Fuel | 2 x 105 L petrol | handoff | 300 L diesel, one tank | handoff |
| Electrics | 12 V, one heavy battery, 75 Ah | handoff; Ah assumed | 24 V, two heavy batteries, 190 Ah | handoff; Ah from the battery's name |
| Wheels | radius 0.5435, 80 kg | model; handoff | radius 0.6291, 150 kg | model; handoff |
| Steering lock | 25 degrees | model `Rig.json` | 28 degrees | model `Rig.json` |
| Suspension travel | 0.08 up and down | model `Rig.json` | 0.08 up and down | model `Rig.json` |
| Centre of mass | 1.00 m up, 0.36 m ahead of the middle | assumed | 1.15 m up | assumed |
| Coolant, oil | 23 L, 8 L | assumed | 30 L, 24 L | assumed |
| Brakes | 0.65 g peak, 0.62 to the front | assumed | 0.60 g peak, 0.45 to the front | assumed |
| Drag | Cd 1.2, 5.0 m2 | set to give 90 km/h | Cd 1.0, 6.5 m2 | assumed; the governor sets the top speed |

**Unverified**, beyond what the table marks: both trucks' weight
distribution, spring rates (1.6 / 2.0 Hz and 1.5 / 1.9 Hz), torque curve
shapes, friction and inertia; the Ural's gear pattern on the lever, its
transfer lever's function and every dashboard `ctrl_*`; lever, pedal and
knob directions on both; the GAZ-66's needle sweeps and the Ural's wiper
sweep (measured on the model in VT1b, not taken from a document). The `wear` blocks are the jeep's with the trucks' engine speeds,
tank reserves and seeds.

## Controls and gauges

| Does | GAZ-66 | Ural-4320 |
| --- | --- | --- |
| Key | `ctrl_ignition` | `ctrl_key` |
| Lights | `ctrl_lights` | `ctrl_left_pull` |
| Wipers | `ctrl_wiper` | `ctrl_right_toggle` |
| Hazards | `ctrl_hazard` | `ctrl_red_button` |
| Hand throttle | `ctrl_throttle` | `ctrl_pull_outer` |
| Choke | `ctrl_choke` | none (diesel) |
| Tank selector | `ctrl_fuel_sel` | none (one tank) |
| Horn | `horn_button` | `ctrl_right_button` |
| Indicators | `ctrl_turn` | `ctrl_turn` |
| Front axle / centre lock | `lever_transfer_a` | `lever_transfer_a` |
| Range | `lever_transfer_b` | `ctrl_dash_lever_l` (stand-in) |

The GAZ-66's are from its `Rig.json` (`controls_by_manual_number`). The
Ural's dashboard assignments are guesses: its `Controls.csv` marks every
one unconfirmed. Every other `ctrl_*` on both trucks does nothing and is
not offered.

Lamp materials: `LampHead` / `LampLow` the headlamps, `LampHigh` with the
bright beam, `LampTail`, `LampBrake` with the brake, `LampReverse` in
reverse, `LampIndicator`, `LampSide`, `LampRoof`, `LampDash`,
`LampPanel` with the lights; `LampSearch`, `LampSpot`, `LampFog`,
`LampCab` have no switch and stay dark. Since VT1b the first three are
lit by what `controls.lamps.fog` and `.spot` name, which is `Nothing`
until Cody says what switches them (0056).

Needles: the Ural's speed, tacho, temperature, oil, ammeter and fuel
move over the model's sweeps; `needle_tyre` is fixed at a healthy
reading; `needle_aux` is at rest. The GAZ-66's are all at rest.

## Measured

`cargo test vehicle:: -- --nocapture`; the trucks' rows are printed by
`vehicle::tests::handling::trucks`, `vehicle::tests::trucks`, and the
trucks' tests in `vehicle::parts::tests` and `vehicle::access::target`.
Fresh parts, tarmac unless said, dev profile (which is optimised).

| Target | GAZ-66 | Ural-4320 |
| --- | --- | --- |
| Ride height, off the model's | 0.07 mm | 0.01 mm |
| Creep in 10 s on 10 degrees, handbrake, nose up / down | 0.34 / 0.02 mm | 0.10 / 0.01 mm |
| Top speed (wanted) | 89.7 km/h (90) | 83.9 km/h (82 to 85) |
| 0 to 60 km/h | 21.4 s | 27.7 s |
| 0 to 30 km/h | 7.3 s | 8.8 s |
| 25 degrees in low first, 10 s: tarmac / gravel | 17.0 / 13.0 m | 14.7 / 12.0 m |
| Turning circle, outer front wheel (wanted) | 9.38 m (9.5) | 11.12 m (11) |
| Stop from 60 km/h | 24.9 m, 0.57 g, rear locks first | 27.7 m, 0.51 g (run from 56 km/h, scaled) |
| Lane change at 50 km/h | completed, 0.6 m past the line, roll 4.3 degrees | completed, 0.7 m, roll 4.1 degrees |
| Key flick at 60, 1 s | no spin, settled in 0.5 s, roll 4.0 | no spin, 0.6 s, roll 4.3 |
| Key turn at 60, 2 s | side-slip 1.6 degrees, roll 4.2 | 1.5 degrees, roll 4.2 |
| Brake key in a turn at 60 | no spin, side-slip 15.8 degrees | no spin, 16.7 degrees |
| 30 m circle | 0.60 g at 47 km/h, pushes wide, no wheel lifts, roll 5.2 | 0.56 g at 46 km/h; a wheel lifts at 44 km/h; roll 4.9 |
| Log | (two axles) | 0.10 m: all six loaded, beams 4.8 of 8.0 degrees. 0.15 m: rear axle hangs. 0.30 m: across, a bogie axle in the air |
| Every part off and on | 9 slots | 10 slots |
| Fuel | petrol in, diesel refused, two tanks | diesel in, petrol refused, one tank |
| Starts warm | 0.8 s | 0.9 s |
| Starts at 0 C | 1.7 s with the choke, 6.2 s without | 5.1 s; the choke does nothing |
| A bank's plugs dead | does not start | no plugs |
| A battery at 0.4, mild / -10 C | starts in 1.6 s / does not fire | 2.0 s / 5.2 s |
| A battery at 0.1 | clicks | clicks (one of the two is enough) |
| Engine at 0.5: 0 to 60 | 36.9 s | 45.4 s |
| Wall at 10 / 30 / 60 km/h: radiator | 0.99 / 0.68 / 0.23 | 0.98 / 0.68 / 0.22 |
| Seats and ways in | 10 seats, 20 ways | 15 seats, 30 ways |
| Least room where a rider stands | 0.020 m (the deck under their feet) | 0.031 m |
| Ways crouched under the cover | 8 of 20; none with it off | 12 of 30; none with it off |
| Cover off | 26 of 30 shapes, 3 of 4 levels | 28 of 32 shapes, 4 of 4 levels; rack off 31 |
| Braked to a stop by the keys, 9 cases | never stalls | never stalls |

Step cost, `cargo test --profile profiling
vehicle::tests::course::cost_of_each -- --ignored --nocapture` (release
without link-time optimisation; the disk had no room to spare for the
full release build), 600 steps, moving at about 30 km/h and weaving:

| Vehicles | UAZ-469 | GAZ-66 | Ural-4320 |
| --- | --- | --- | --- |
| 1 moving, vehicle step | 23.3 us | 23.8 us | 34.5 us |
| 10 moving | 184.9 us | 193.4 us | 285.5 us |
| 50 moving | 899.2 us | 932.5 us | 1,354.3 us |
| Parked and asleep, any number | 0.3 us | 0.3 us | 0.3 us |

One Ural costs 1.48 times one jeep: six wheels to four.

The existing vehicle tests pass unchanged with the trucks' files loaded.
One existing test outside the vehicles had a line changed:
`player::carry::tests::the_heavier_the_slower` held that 200 kg is carried
at the pace of 60 kg (0.6). With the trucks' wheels the pace goes on down
to 0.3 at 150 kg (80 kg: 0.53), which is the handoff's "carried slowly by
weight"; up to 60 kg, where everything carried before lies, the
arithmetic is what it was.

## Debug

The Vehicle tab's spawn list has both trucks in four finishes and both
wrecks in two; a checkbox for each option the chosen vehicle has (cover,
rack) and "Bare of parts". Readouts and tuning sliders have a row for
every axle and gear. The Checks page runs on the nearest vehicle.

## What the next handoffs need

- **V8 (cargo):** `socket_cargo` on both; the bed's floor heights are
  0.986 m and 1.471 m; `col_floor_cargo` is the deck. The Ural's toolbox
  lid opens and holds nothing yet.
- **V9 (sound):** neither truck has an `audio` block. Diesel has no
  backfire. Cody reported during VT1 that the jeep's sound inside the cab
  and its starter are too quiet to hear; that is V9's mix
  (`audio_levels.ron`), not touched here.
- **V10 (smoke, dust):** exhaust positions are not in the models as
  sockets; six wheels raise dust on the Ural. Done in VT1b: both have
  an `effects` block (0056, "The trucks").
- **V11 (placing):** `Omitted` and `Fitout` are components on the spawned
  vehicle; the wrecks are static and have their panels.
- **V7b (hands):** the GAZ-66's steering wheel turns about Y, the Ural's
  about Z; the Ural's gear pattern is unverified.
- **Stall when stopping (Cody, during VT1):** not reproduced. The jeep
  and both trucks were braked to a stop by the keys from 20, 30 and 40
  km/h on tarmac, gravel and wet grass, with the automatic gearbox and
  with the driver's own lever, held, and driven off: the engine ran
  throughout (the lowest it fell was 373 rpm on the jeep, where it stalls
  at 350). What can still stop it at a standstill: the tank near its
  reserve (fuel surges away from the pickup under braking), a worn
  engine or plugs, or the key. The fuel level and the Wear page at the
  time would say which.

## When the Ural variants arrive

They have: `VEH_URAL4320_Variants_01_Paint.zip` and `..._02_Wreck.zip`
are imported. For a later revision of any archive, from the checkout that
holds `assets/source/` (the main one: sources and textures are local to
it):

```
python -I tools/vehicles/import_vehicles.py D:\Downloads\Wormwood_URAL4320 D:\Downloads\Wormwood_GAZ66
cargo run -p compress_textures --release -- --job "vehicle_*"
cargo run -p compress_textures --release -- --job "item_wheel_*"
cargo test vehicle::
```

A finish whose archive is not in the folders is left as it is. The import
stops if a variant's geometry differs from the hull it shares buffers
with. New node names go in the truck's `.ron`; `definitions_load` names
the first one missing.

## To check in game

1. F4, Vehicle tab: spawn the GAZ-66 and the Ural in each finish, with
   the cover (and the Ural's rack) on and off, complete and bare, and
   both wrecks.
2. Walk up to a cab door from the ground: F opens it, F again gets in.
3. Drive both: gears (five on the Ural), low range, front axle / centre
   lock, handbrake on a slope, lights and high beam, brake and reverse
   lamps, indicators, horn, wipers.
4. GAZ-66: tilt the cab from the front with the doors shut and nobody in
   it; try with a door open and with someone inside; try the key and the
   doors with it up; radiator, plugs (two sets) and oil are under it.
5. Lower a tailgate, get onto a bench from the ground; climb into the bed
   and sit from there; get off a bench under the cover (crouched) and
   with it off (upright); fold a bench empty and with someone on it; try
   to leave through a shut tailgate.
6. Stand in the bed and have the truck driven off (debug drive): see what
   happens.
7. Ural: take one battery out and turn the key; fill with petrol and
   with diesel; start it at below 5 C.
8. Change a wheel on each: the jack goes under the corner's socket, the
   wheel is in the hands and the walk is slow.
9. Drive the Ural over a log or a kerb: the beams tilt, the rods do not
   follow.
10. The needles: the Ural's move; the GAZ-66's stay at rest.
11. The jeep: that it drives as before; and the stall when stopping,
    with the fuel level and the Wear page noted if it happens.
