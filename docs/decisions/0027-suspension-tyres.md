# 0027 — Suspension and tyres: UAZ-469 (handoff V2)

The jeep stands on four sprung wheels on two rigid axles, and is pushed,
steered and braked from the F10 panel's debug drive. There is no engine,
gearbox or driver yet (V3 to V5). Every check in the handoff runs headless
with `cargo test` and is filmed in `docs/screenshots/27/`.

## How it works

One rigid body, no wheel bodies, no joints (`src/vehicle/dynamics/`). The
step runs in Avian's `PhysicsSchedule`, before the solver, at the fixed
60 Hz; nothing of it is in `Update` except the pose of the visible parts.

1. **Cast.** Each wheel is a cylinder (tyre radius and width, axis along
   the axle, turned with the steering) cast down the body's own vertical
   from 0.15 m above the top of its travel. The hit gives the travel and
   the ground's normal. The contact point is taken under the middle of the
   tread from the normal, not from the cast: the cast names any point of
   the line a cylinder touches flat ground along, a few millimetres apart
   from step to step, and that was enough to make a parked jeep creep.
2. **Rigid axle.** The two travels of an axle make a height and a roll.
   The leaf springs sit `spring_track` apart on the beam, so bounce is
   resisted in full and roll by (spring track / track)²; `anti_roll` adds a
   bar; `roll_centre` sends that share of the tyres' side force through the
   beam to the wheels without rolling the body.
3. **Spring.** Preload is the wheel's share of the weight (from the centre
   of mass), rate from the bounce frequency, damper as a ratio (bump and
   rebound), leaf friction as a share of the preload, a bump stop whose
   rate grows through its length. The stop is stepped implicitly with the
   body's closing speed: explicit, it threw the jeep 0.5 m back up from a
   1.5 m drop.
4. **Tyre.** Slip ratio and slip angle from the contact's velocity in the
   wheel's axes; a curve of three numbers per surface and direction; the
   two slips combined in units of their own peaks (the friction circle);
   grip falls with load (`load_sensitivity`). Wheel spin is state, stepped
   8 times a physics step, so wheels lock and spin. Rolling resistance is a
   torque against the wheel.
5. **Hold.** Below about 1 m/s the tyre blends to a hold: it takes the
   contact's speed off and pulls back to where it gripped, limited by the
   grip and, lengthwise, by the brake torque on a locked wheel. A wheel
   that turns holds only sideways.
6. **Body.** Load along the normal and the tyre's force in the ground's
   plane go on the body at the contact; drag at the centre of mass. The
   forces never wake a body; a change of controls does.

A wheel that is not `fitted` (`RunningGear::wheels[i].fitted`, the panel's
Wheel row) casts its brake drum instead: 0.151 m radius, no rolling, grip
0.4 of the ground's.

With the front axle engaged the two axles' mean speeds are tied (the
transfer case has no centre differential); across an axle the differential
is open.

## Final table values (`assets/data/vehicles/uaz469.ron`)

Changed from the handoff's starting values, or added:

| Value | Handoff | Now | Why |
| --- | --- | --- | --- |
| Brake front bias | 0.60 | **0.80** | At 0.60 the rears locked first on every surface (dry tarmac: rears at 0.32 s, fronts never). Fronts lock first from about 0.78 |
| Debug drive push | none given | 0.70 g, 55 kW | 30° on gravel needs 0.53 g at the wheels; V3 replaces it |
| Bump stop | "stiff, progressive" | 10 × spring rate at full squeeze, returns 0.15 of its force | Rubber that gave everything back bounced the 1.5 m drop twice |
| Leaf friction | not in the handoff | 0.05 of the load on a spring | Without it the 0.5 m drop overshot twice (6 mm the second time) |
| Front anti-roll | "weak" | 4,000 N/m of wheel difference | |
| Spring track, roll centre | not in the handoff | 1.0 m, 0.40 m, both axles | My estimates for the UAZ's springs and axle height |
| Handbrake | "rear axle only" | 0.5 g at the rear wheels | |
| Wheel inertia | for V3 | 2.5 kg m² a wheel | Tyre, rim, drum and half shaft; an estimate |
| Load sensitivity | "load sensitivity" | 0.12 of grip lost for each resting load added | |
| Sand and snow rolling resistance | not in the handoff | 0.15, 0.05 | Estimates |
| Drum on the ground | "drops onto its drum" | radius 0.151 m, grip 0.4 | Radius measured from `brake_drum_rl` |

As the handoff: mass 1,650 kg, 53/47 (from V1's centre of mass), wheel
0.395 × 0.230 m, travel 0.10 up and 0.10 down, 1.5 Hz front and 1.7 Hz
rear, damping 0.30 bump and 0.45 rebound, bump stop over the last 0.02 m,
no rear anti-roll, 28° inner lock with Ackermann, lock to lock 0.9 s at a
standstill and half as fast at 10 m/s, 3 turns of the steering wheel,
drums at 0.8 g, Cd 0.60 on 2.9 m².

| Surface | Peak | Sliding | Stiffness (slip ratio / slip angle in rad) | Rolling | Grip left when soaked | Rolling added when soaked | Sink |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Tarmac | 0.90 | 0.70 | 9.0 / 7.0 | 0.015 | 0.75 | 0 | 0 |
| Gravel, dirt | 0.65 | 0.55 | 4.0 / 3.5 | 0.03 | 0.85 | 0.005 | 0 |
| Grass | 0.50 | 0.40 | 3.5 / 3.0 | 0.06 | 0.85 | 0.01 | 0 |
| Mud | 0.35 | 0.30 | 2.5 / 2.0 | 0.12 | 0.85 | 0.06 | 0.05 m |
| Sand | 0.45 | 0.40 | 2.5 / 2.0 | 0.15 | 0.85 | 0 | 0.05 m |
| Snow | 0.30 | 0.25 | 2.0 / 1.75 | 0.05 | 0.85 | 0 | 0 |

Grip is down to its sliding value at 4 times the slip of the peak. A wheel
at its full sink adds 0.05 to the rolling resistance. Every value above is
a row of the panel and is written back to the file from there.

## The surface lookup

There was none: footsteps carried the ground map's cell and nothing named
a surface. `src/world/terrain/surface.rs` is new and is the only
classifier:

- `Surface` (tarmac, gravel, grass, mud, sand, snow) and
  `surface::of_cell(GroundCell)`: wetness ≥ 0.7 is mud, cover < 0.3 or
  trampled ≥ 0.6 is gravel (bare dirt), else grass. The terrain has no
  tarmac, sand or snow yet.
- `SurfaceTag(Surface)` on a collider that is not terrain (the course's
  pieces). A collider with neither is treated as tarmac.
- `surface::wetness(surface, &SurfaceWater)`: the film of water on a
  sealed surface; on loose ground also how far it is soaked above October's
  standing damp.
- Footsteps now carry it: `LocomotionState.surface` and `Footstep.surface`
  come from the same `of_cell`. Nothing plays a different sound for it yet.

## Checks

All on the debug course (`src/vehicle/debug/course.rs`: a pad with lanes,
a bump, a kerb, three slopes, a circle and a slalom, floating at
(0, 150, 200) so that no terrain is under it). The panel's Test course and
Run check rows run them in the game; `src/vehicle/tests/course.rs` runs the
same code headless. A scripted driver steers, and eases the throttle when
a wheel spins.

| Check | Wanted | Measured |
| --- | --- | --- |
| Rest | Level, 0.300 m under the axles, no jitter, asleep in 3 s | Asleep after 0.50 s; clearance 0.300 m; tilt 0.000°; moved 0.01 mm |
| Drop 0.5 m | One overshoot, settled in 1.5 s | One overshoot of 28 mm; settled in 0.58 s; lowest 121 mm into the springs |
| Drop 1.5 m | The same | One overshoot of 60 mm; settled in 0.83 s; lowest 157 mm |
| Roll-down from 50 km/h | Distance | **506 m** in 83 s. By hand the two drags stop 1,650 kg in 475 m; the wheels' spin adds 4 % |
| Brake from 60, dry tarmac | Distance, fronts first | **22.4 m**, mean 0.63 g; fronts lock at 0.17 s, rears never |
| Brake, soaked tarmac | | 28.2 m, 0.50 g; fronts 0.10 s, rears never |
| Brake, gravel (dry / soaked) | | 27.0 m / 30.2 m; fronts 0.10 s / 0.08 s, rears never |
| Brake, grass | | 32.7 m / 40.5 m; fronts 0.08 s / 0.07 s, rears never / 0.67 s |
| Brake, mud | | 45.7 m / 53.6 m; fronts 0.07 s / 0.05 s, rears 0.35 s / 0.23 s |
| Brake, sand | | 34.6 m / 40.5 m; fronts 0.07 s, rears 0.45 s / 0.35 s |
| 20 m circle | Slides or tips | **Slides wide at 0.77 g**, 44 km/h, body rolled 5°. It never lifts a wheel |
| Slalom 40 km/h | Rolls, recovers, no flip | Through; 0.25 g, 1.0° of roll, level again after |
| Slalom 60 km/h | Rolls, recovers | Through; 0.63 g, 2.9° of roll, level again after |
| One-wheel bump, 0.15 m at 20 km/h | Axle tilts, body follows | Front axle tilts 5.7°, rear 4.2°; body rolls 2.7° and rises 36 mm |
| 30° climb, dirt | | Climbs with the front axle engaged, slowest 9.7 km/h |
| 30° descent, dirt | | Down at no more than 14.6 km/h on the brakes, straight (0.01° of yaw) |
| 20° side slope, dirt | | Crosses 64 m at 15 km/h; drifts at most 1.0 m down the slope; uphill wheels keep at least 1,570 N |
| Park on 25°, handbrake | No creep in 30 s | Nose up: **0.01 mm in 30 s**. Nose down it does not hold, see below |
| 0.15 m kerb at walking pace | No snag | Over, never slower than 3.0 km/h; the body rises the 150 mm |
| Frame rate | Within 2 % | Braking 22.2005 / 22.2005 / 22.2006 m and circle 0.769 / 0.769 / 0.768 g at 30 / 60 / 144 frames a second |
| A corner without its wheel | Drops onto its drum | Corner 0.197 m lower; the drum carries 3,230 N |

The slalom's cones are 30 m apart and the line passes 1.3 m from them. At
24 m the line asked for more than the tyres have at 60 km/h and the jeep
spun.

Unit tests: the tyre curve, the friction circle, load sensitivity, a
locked and a spinning wheel, springs at rest carrying the weight, the
damper, the bump stop, the axle's roll stiffness, Ackermann angles, the
steering rate, the data file's round trip through the panel's save.

### Where the handoff and the model disagree

1. **It does not tip at 0.75 g.** With V1's centre of mass (0.62 m up) and
   the 1.442 m track the jeep tips at 1.16 g on its side; the tyres let go
   at 0.77 g first. It slides, on every surface. To tip at about 0.75 g the
   centre of mass would have to be about 0.9 m up (a loaded roof, five
   people), or the tyres would have to grip past 1.1.
2. **60 % front bias locks the rears first**, so the bias is 0.80 (above).
3. **The handbrake does not hold 25° nose down.** It is on the rear axle;
   nose down the rear wheels carry 32 % of the weight and can hold 0.28 g
   of the 0.42 g the slope asks. Nose up it holds. In gear, V3's engine
   will hold both ways.
4. **Tyres against the body.** `tools/vehicles/arch_clearance.py` puts the
   tyres through their travel and lock against the body's mesh. Front:
   clear at every pose, full bump with full lock included (least 2 mm,
   with the bump stop squeezed 0.02 m past its travel). Rear: at full bump
   the tyre's shoulder is 5 mm into the arch's top (25 mm on a squeezed
   stop), and with one rear wheel full up and the other full down the
   raised tyre leans 19 mm into the inner panel. Nothing is changed for it;
   0.09 m of upward travel would clear the first.
5. **Springs and dampers do not move.** `spring_*` and `shock_*` are fixed
   to the body in the model, so the axle moves against them. It shows at
   full travel from close by.

## Films

`docs/screenshots/27/`, made by `tools/vehicles/check_films.py` (one run of
the game each, 1280 x 720, 30 frames a second; the checks' results in the
game's log are the headless ones to the millimetre):

- `check_*.mp4`: every check above, one film each; braking on dry and
  soaked tarmac, gravel, grass and mud; parking nose up and nose down.
- `check_bump_level1` to `level3`: the bump again with each coarser detail
  level held. Axles, hubs and wheels move the same at every level; at the
  last, which has no axle nodes, each wheel is lifted on its own.
- `drive_meadow`, `drive_meadow_wet`: not a check. The jeep driven across
  the field east of the start by the film's `drive` command, on the
  terrain's own ground (grass and bare soil from the ground map). On rear
  drive alone the debug push spins the rear wheels on grass and the jeep
  gathers speed slowly.

The film commands are new in `src/debug/film.rs`: `check`, `drive`,
`watch`, `tripod`, `end_checked`.

## What it costs

Release build, the headless course, microseconds a physics step
(`cargo test --release vehicle::tests::course::cost -- --ignored
--nocapture`). The first column is the suspension and tyre step alone.

| Jeeps | Vehicle step | Whole physics step over an empty course |
| --- | --- | --- |
| 1 moving | 9 µs | 82 µs |
| 10 moving | 70 µs | 390 µs |
| 50 moving | 330 µs | 1,480 µs |
| 1, 10, 50 asleep | 0.1 µs | 12, 31, 103 µs |

A moving jeep costs about 7 µs of vehicle step (four shape casts and the
tyres); the rest is Avian's own work for the body and its 18 hulls. A
sleeping jeep is not stepped at all.

## Debug drive and panel

F10, row Debug drive: while it is on and the camera is not free-fly, W/S
push the rear wheels, A/D steer, Space brakes, H toggles the handbrake, G
engages the front axle; the player does not move. New rows: Reset upright,
Test course, Run check, Wheel (fit or take off), Tune and its values, Write
to file. Below them: speed, g ahead and sideways, roll, pitch, the
controls, and for each wheel contact, travel, load, slip ratio, slip
angle, rpm, surface and wetness. Draw shapes also draws each wheel's load
and grip as arrows.

## For V3

- Write `VehicleControls` (throttle is a stand-in: replace `drive` in the
  data and `torques()` in `dynamics/step.rs` with torque at the wheels from
  the gearbox). `WheelState::spin` (rad/s) is the wheel speed to couple to;
  wheel inertia is 2.5 kg m² a wheel in `tyres.wheel_inertia`.
- The front-axle lock is a speed tie after the tyre step (end of `step`).
  A real transfer case and differentials belong there.
- Engine braking through the driven wheels fixes the nose-down handbrake.
- The hold below 1 m/s works on locked wheels lengthwise. A clutch that
  holds the wheels still should set `resist` the way the brakes do.
- Untagged colliders are tarmac. Wheels do not push dynamic props: the
  cast finds them, the forces go on the jeep only.
- The scripted driver's throttle easing is in `debug/checks.rs`, not in
  the vehicle.

## Later

- V6b (0044): each axle has its own share of the side grip
  (`side_stiffness`, `side_peak`), and a wheel spinning or locked past
  `tyres.spin_counts` peaks of forward slip keeps the side grip it has
  there.
