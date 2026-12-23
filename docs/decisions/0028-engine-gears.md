# 0028 — Engine and gears: UAZ-469 (handoff V3)

The jeep has a petrol engine, a clutch, four gears and reverse, a two-range
transfer case and a front axle that can be engaged, all turning the wheels
of 0027. It starts, pulls away, shifts, stalls, brakes on its engine and
stands parked in gear, from the F10 panel's debug drive. The dashboard's
needles, lamps, levers and pedals follow it. Nobody sits in it yet (V5),
nothing wears out (V7), and it makes no sound (V9) or smoke (V10). Every
check runs headless with `cargo test vehicle` and is filmed in
`docs/screenshots/28/`.

## How it works

`src/vehicle/powertrain/`, stepped inside the vehicle's physics step
(`dynamics::step`) at the fixed 60 Hz, 8 small steps to a physics step.

1. **Engine** (`engine.rs`). Torque is throttle × the full-throttle curve
   less (1 − throttle) × friction (15 N m + 0.012 N m/rpm): closed, it
   brakes. An idle circuit adds up to 0.35 of throttle below 700 rpm; the
   hand throttle is a floor under the pedal. The limiter cuts the fuel
   over 200 rpm centred on 4,500. Below the curve's first entry (600 rpm)
   full-throttle torque falls as the square of the speed: an engine being
   cranked in gear cannot pull the jeep away on its first firings.
2. **Driveline** (`line.rs`). The crank and the four wheels are bodies
   that turn; couplings join them, each closing a speed difference with
   the impulse it takes or the most it can pass: the brakes and rolling
   resistance on each wheel, a stopped engine's compression (120 N m) on
   the crank, the handbrake and the gears' losses on the rear crown wheel,
   the four-wheel-drive tie between the two crown wheels, and the clutch
   (260 N m) between crank and rear crown wheel through the ratios. A
   coupling that closes its difference is locked and one that cannot
   slips; nothing else tells a locked clutch from a slipping one. With the
   clutch locked the engine's inertia is felt at the wheels through the
   ratios squared, because the same impulse passes through both. The
   differentials are open: a crown wheel is the mean of its two wheels.
   The tyre's force is taken linearly-implicitly in the wheel's spin, and
   the couplings start each small step from their last impulses.
3. **Standing still.** A wheel that 0027's low-speed hold has stopped
   passes the driveline the force it is holding the ground with, not the
   slip curve, so a jeep parked in gear or on the transmission brake
   stands without creeping. The hold's strength lengthwise is each
   wheel's own brake plus its share of what the driveline holds.
4. **Gears.** The lever is where the driver holds it; the box says what
   is in (`EngineState::gear`). A gear goes in with the clutch let go, or
   without it when the two sides are within 150 rpm. Otherwise it stays
   out, the box is in neutral and `GearGrind` is sent every 0.3 s. First
   and reverse have no synchromesh: they refuse above 1.7 m/s even with
   the clutch down. The range lever moves only below 5 km/h, and into low
   only with the front axle engaged; the front axle cannot be let go
   while low is in. A refused range grinds like a refused gear.
5. **Starting.** The starter gives 150 N m falling to nothing at 400 rpm,
   scaled by the battery. The engine fires once it has turned above
   250 rpm for 0.6 s warm to 1.5 s cold. A running engine dragged below
   350 rpm stalls. In gear with the clutch home the starter moves the
   jeep.
6. **Supplies** (`supplies.rs`). Fuel is burnt from the carburettor's
   bowl (15 ml), which the pump fills from the tank the selector is on. A
   bowl under 30 % misses turns, an empty one stops the engine. Coolant
   warms with idle and power and sheds to the air, held at 85 °C by the
   thermostat. The generator charges above 1,000 rpm; starter, ignition
   and lights drain the battery.
7. **Automatic clutch** (`helper.rs`, `AutoClutch(true)`). On a shift it
   lets go, lets the gear in and takes up over 0.4 s with the throttle
   following. Pulling away it bites only as far as the engine's speed
   allows (nothing at 800 rpm, home at 1,400). Braked to a stop in gear
   it lets go below 500 rpm. Off, the clutch is the pedal and the engine
   can be stalled.

## Final values (`assets/data/vehicles/uaz469.ron`)

The handoff's drivetrain values are in as given. Changed or added:

| Value | Handoff | Now | Why |
| --- | --- | --- | --- |
| Centre of mass height | 0.62 → 0.72 m | **0.72** | Slalom at 40 and 60 km/h does not flip (below); 0.68 was not needed |
| Drag coefficient | 0.6 (V2) | **1.0** | Top speed in fourth high was about 115 km/h; 1.0 × 2.9 m² lands it at 101.6 |
| Rear `bump_cut` | — | **0.01 m** | Rear bump travel cut, as asked |
| Rear `roll_limit` | — | **0.04 m** | One wheel above the other; 5 mm left beside the tyre (`tools/vehicles/arch_clearance.py --roll`: 11 mm at rest, 5 mm at 0.04 m) |
| Axle `handbrake`, `drive` block | V2 | removed | The handbrake is on the transfer case's output; the debug push is gone |
| Idle circuit | — | authority 0.35, gain 2 per 1,000 rpm | Holds 700 rpm to within 1 rpm |
| Stall speed | — | 350 rpm, after 0.5 s of grace from firing | |
| Compression (engine stopped) | — | 120 N m | What a parked gear holds with at the crank |
| Starter | — | 150 N m, none at 400 rpm; catches above 250 rpm | |
| Gear match / crash speed | 150 rpm / — | 150 rpm / 1.7 m/s | |
| Helper | — | bite 800, home 1,400, release 500 rpm, 0.4 s | |
| Fuel | 16 L/100 km | idle 1.2 L/h + 0.6 L per kWh at the flywheel | 15.9 L/100 km at a steady 60 km/h in fourth |
| Cooling, electrics | — | see the file | 85 °C thermostat, 60 Ah, 40 A generator |

Brake bias stays 0.80. Wheel inertia stays 2.5 kg m².

Gear table (km/h, tyre radius as loaded):

| Gear | per 1,000 rpm high | low | at 4,500 rpm high | low |
| --- | --- | --- | --- | --- |
| R | 5.30 | 2.73 | 23.9 | 12.3 |
| 1 | 6.72 | 3.46 | 30.2 | 15.6 |
| 2 | 10.48 | 5.40 | 47.2 | 24.3 |
| 3 | 17.52 | 9.03 | 78.8 | 40.6 |
| 4 | 27.68 | 14.27 | 124.6 | 64.2 |

## Checks

Headless, 60 Hz, dry unless said. Names are the check's and the film's.

| Check | Result |
| --- | --- |
| `idle` | Fires 1.53 s after the key from cold (8 °C). Idles at 700 rpm, steady to under 1 rpm. A blip reaches 3,654 rpm and is back at idle in 2.0 s. No stall |
| `pull_away_helper` | No stall. 10 km/h in 2.55 s, clutch home after 1.12 s, least 700 rpm, 0.35 g |
| `pull_away_hand` | No stall. 10 km/h in 2.28 s, clutch home after 1.55 s (pedal let up against the revs) |
| `stall_clutch` | Clutch dropped at idle in third: stalls in 0.05 s, lurches 16 mm |
| `stall_brake` | Braked in second without the clutch: stalls at 3.5 km/h |
| `accel` | 0–30 km/h 3.4 s, **0–60 km/h 9.1 s**. First left at 28.3 km/h, second at 44.1 |
| `gear_limit_1`, `_2`, `_3` | 30.2, 46.9, 77.1 km/h at the limiter; calculated 30.2, 47.2, 78.8 |
| `top_speed` | **101.6 km/h** at 3,913 rpm in fourth high, full throttle, after 74 s and 1.74 km |
| `cruise` | 59.6 km/h in fourth, 2,172 rpm, 0.49 throttle: 9.5 L/h, **15.9 L/100 km** |
| `engine_brake_high` | 15° down in second high, feet off: **does not hold**. Runs away to 57.6 km/h and 5,180 rpm |
| `engine_brake_low` | Second low: steady at 16.0 km/h, 2,872 rpm |
| `climb` | 30° dirt from a standstill at its foot, first low, 4WD: climbs, slowest 4.8 km/h |
| `climb_high` | Second high, 2WD: stops 7.2 m up and rolls back. No stall (the helper lets go) |
| `grass_hill_2wd`, `_4wd` | 15° grass, full throttle from rest. Dry: 2WD spins and slides back 15.6 m, 4WD is 20 m up in 6.8 s. Soaked: 2WD slides back 16.6 m (rear slip 2.7), 4WD up in 7.65 s |
| `scrub_2wd`, `_4wd` | Full lock on tarmac at 6 km/h. 2WD: 5.4 N m from the engine, circle radius 5.25 m. 4WD: 11.3 N m, the axles wound against each other (front −1,081 N m, rear +1,301 N m), radius 5.52 m |
| `park` | 25° nose up, handbrake: holds (0.04 mm in 30 s) |
| `park_down` | 25° nose down, handbrake, 2WD: slides. The unloaded rear tyres cannot hold it |
| `park_down_4wd` | The same with the front axle engaged: holds |
| `park_down_reverse` | Nose down in reverse, engine off, 2WD: **slides**, for the same reason |
| `park_down_reverse_4wd` | The same in 4WD: holds, engine not turned |
| `park_15_first` | 15° in first, engine off, no handbrake: holds |
| `grass_launch_2wd`, `_4wd` | Full throttle from rest on level grass, time to 30 km/h. Dry: 2WD 4.88 s (rear slip ratio 2.3, fronts 0), 4WD 3.68 s (all four 1.6). Soaked: 2WD 6.12 s, 4WD 3.85 s |
| `start_in_gear` | Starter in first, clutch home: lurches 3.6 m, fires, stalls |
| `start_in_gear_handbrake` | The same on the handbrake: the starter cannot turn it; nothing moves |
| `empty_tank` | Runs 11.9 s on what was left, stumbles for 3.1 s, stops. Cranked: coughs 10 times on the bowl, does not fire dry. Selector to the other tank: runs 0.75 s after the starter |
| `grind` | Third to second without the clutch at a speed that does not match: 8 grinds, left in neutral; goes in with the clutch. First at 21.8 km/h with the clutch down: refused, 5 grinds |
| Frame rate | 0–60 km/h at 30, 60, 144 frames a second: 9.083, 9.083, 9.067 s |
| Needles | Speed needle on the 0, 60 and 120 marks at 0, 60, 120 km/h; the four small dials on their end marks and middles (film `dash_needles`) |

V2's checks again, with the centre of mass at 0.72 m and the engine driving:

| Check | V2 | Now |
| --- | --- | --- |
| `slalom_40` | no flip | no flip, no spin, roll 1.5° |
| `slalom_60` | no flip | no flip, no spin, roll 2.0°, 0.68 g |
| `circle` (2WD) | slides wide at 0.77 g, 44 km/h | goes no faster than 38.6 km/h, 0.65 g: the inner rear wheel unloads and spins through the open differential |
| `circle_4wd` | — | slides wide at 0.76 g, 44.5 km/h, roll 2.3°, no wheel lifts |
| `bump` | front axle 5.7°, rear 4.2°, body 2.7°, rises 36 mm | front 8.6°, rear 5.0°, body 8.4°, rises 104 mm, 1.58 g (the rear roll limit; below) |
| `roll_down` | — | 437 m from 50 km/h in neutral (drag 1.0) |
| `brake_tarmac` | — | 21.6 m from 60 km/h, fronts lock first; soaked 27.3 m |
| `rest`, `drop`, `kerb`, `descent`, `side_slope` | pass | pass; asleep 0.5 s after rest with the engine off |

The slalom at 40 km/h does not flip at 0.72 m, so 0.68 was not tried.

### Where the handoff and the model disagree

- **0–60 km/h is 9 s, not about 20.** The handoff's own numbers give it:
  167 N m × 4.12 × 5.38 × 0.88 over the tyre radius is about 0.5 g in
  first. Shifts are the helper's 0.4 s. The values were kept as given.
- **Second high does not hold 15°.** Closed-throttle friction at the
  limit is 69 N m; through second it is about a third of what the slope
  asks. Second low holds 16 km/h. More `friction_per_rpm` would hold it
  and slow the top speed.
- **Nose down, a gear or the handbrake needs four-wheel drive.** Both act
  on the rear axle, which a 25° nose-down slope unloads. With the front
  axle engaged both hold.
- **The rear roll limit costs the bump.** The one-wheel bump (0.15 m at
  20 km/h) wants the rear axle at 4.0°, one wheel 0.10 m above the other.
  The limit that keeps 5 mm beside the tyre is 0.04 m (1.6°), so 0.06 m
  of articulation is lost, and the stop is hit hard:

  | Rear `roll_limit` | Rear axle | Body roll | Body rises | Peak |
  | --- | --- | --- | --- | --- |
  | none, with or without the 0.01 m bump cut (COM 0.72) | 4.0° | 2.7° | 38 mm | 0.84 g |
  | 0.08 m | 4.0° | 3.2° | 40 mm | 0.84 g |
  | **0.04 m** (5 mm clear, as asked) | 5.0° | 8.4° | 104 mm | 1.58 g |

  At 0.04 m the axle is thrown through its stop to 5.0° on the rebound, so
  the tyre is not kept off the panel on this bump either. The bump cut
  alone costs nothing measurable. 0.04 is in the data as asked; the
  honest fix is in the model (a narrower tyre offset or a relieved inner
  panel), after which the limit can go.
- **Grass grip 0.50 does not need raising for 4WD.** In 4WD the jeep
  climbs 15° of soaked grass and reaches 30 km/h on the level in under
  4 s. In 2WD it cannot climb 15° of grass even dry, and spins its rear
  wheels to a slip ratio of 2.3 on the level. That is what an unladen
  rear-drive jeep does; raise it only if 2WD on a wet meadow should climb.
- **The choke** is stored in `VehicleControls` and has no effect. V7: a
  cold engine could need it to catch (`catch_cold_s`) and run rich on it.
- **Top speed needed more drag**, not more rolling resistance: 1.0 for a
  canvas-topped box is high but in range, and the roll-down shows it.

## What it costs

The headless course, engines running, microseconds a physics step
(`cargo test --profile profiling vehicle::tests::course::cost -- --ignored
--nocapture`; the profiling profile has no LTO, so these are not to be set
beside 0027's release figures, and release was not timed again).

| Jeeps | Vehicle step | Whole physics step over an empty course |
| --- | --- | --- |
| 1 moving | 37 µs | 89 µs |
| 10 moving | 318 µs | 650 µs |
| 50 moving | 1,593 µs | 3,130 µs |
| 1, 10, 50 parked | 0.2 µs | 9, 34, 192 µs |

A moving jeep's step is about 32 µs, most of it the driveline: 8 small
steps of 16 rounds over 7 couplings. A parked jeep with its engine off
sleeps and is not stepped; one with its engine running stays awake.

## What is published

For V5, V7, V9 and V10. Nothing else of the powertrain is to be read.

```rust
#[derive(Component)]
pub struct EngineState {
    pub running: bool,
    pub cranking: bool,
    pub rpm: f32,
    pub throttle: f32,        // in effect: driver, idle circuit, limiter
    pub load: f32,            // share of full-throttle torque, 0 to 1
    pub gear: Gear,           // what is in, not where the lever is
    pub low_range: bool,
    pub four_wheel_drive: bool,
    pub clutch: f32,          // 0 let go, 1 home
    pub speed: f32,           // m/s forward
    pub fuel: [f32; 2],       // litres: left, right
    pub tank: usize,
    pub temperature: f32,     // coolant, °C
    pub battery: f32,         // charge, 0 to 1
    pub amps: f32,            // into the battery
    pub oil_pressure: f32,    // kgf/cm²
    pub ignition: bool,
    pub high_beam: bool,
}
```

Messages, each with `vehicle: Entity`: `EngineStarted`, `EngineStopped`
(key off), `EngineStalled` (dragged down or run dry), `GearChanged { gear,
low_range, four_wheel_drive }`, `GearGrind { gear }` (every 0.3 s while
held against it), `Backfire` (a sharp lift above 3,000 rpm, one time in
twenty).

Inputs: `VehicleControls` (throttle, steer, brake, clutch, handbrake,
gear, low_range, front_drive, ignition, starter, hand_throttle, choke,
tank, lights, high_beam), `AutoClutch(bool)` and `EngineSupplies { fuel,
battery, ignition, charge }` (V6 and V7 write it; the panel's Supplies row
does now).

## Dashboard (`src/vehicle/dash.rs`, `chassis.dash`)

Needles turn about the node's Z; degrees from the model's rest pose.

| Needle | Low | Angle | High | Angle |
| --- | --- | --- | --- | --- |
| `needle_speed` | 0 km/h | 0° | 120 km/h | −240° |
| `needle_amp` | −30 A | 51° | +30 A | −51° |
| `needle_oil` | 0 kgf/cm² | 0° | 6 | −102° |
| `needle_temp` | 40 °C | 0° | 120 °C | −102° |
| `needle_fuel` | empty | 66.3° | full | −35.7° |

Needles take 0.25 s over most of a change and are dead with the key off.
Lamps: `indicator_oil_lamp` (material `UAZ / RedLens`) below 0.5 kgf/cm²
with the key on; `light_high_beam` (the `UAZ / Blue` lens under
`dial_speed`). The lit lens is a copy of the material with an emissive
colour.

| Part | Poses (degrees) |
| --- | --- |
| `lever_gear` (fore about X, across about Z) | N 0, 0; 1st −7, 5; 2nd 7, 5; 3rd −7, 0; 4th 7, 0; R 7, −5 |
| `lever_transfer_a` (front axle) | free 0, engaged 9 |
| `lever_transfer_b` (range) | high −5, low 9 |
| `lever_handbrake` | off 0, on −18 |
| `pedal_clutch`, `pedal_brake`, `pedal_throttle` | up 0, down 16 |

Levers take 0.15 s. The panel's Needles row holds every needle low, half
way or high (`DashTest`) to compare with the marks, or leaves the parts
free to pose by hand.

## Debug drive and panel

F10, row Debug drive: W throttle, S or Space brake, A/D steer, Left Shift
clutch, E/Q gear up and down, I key (held: starter; running: off), H
handbrake, G front axle, L range, T tank, U automatic clutch, B lights.
Below the rows: an rpm bar over the torque curve, gear, range, 4WD, clutch
and its slip, torque at the flywheel, through the clutch, out of the
gearbox and at each axle and wheel, fuel, coolant, oil, battery, and the
last messages. Rows Needles and Supplies as above.

Film scripts: `drive <right> <forward> [brake] [gear]`, `set <handbrake|
front|low|lights|high_beam|key|starter|tank> <0|1>`, `dash <live|low|half|
high|free>`, `cab <x y z> <to x y z>` (a camera fixed to the vehicle).

## Films

`python tools/vehicles/check_films.py --blender <blender>` writes the
scripts and makes `docs/screenshots/28/`: one film for each check above
(`check_<name>.mp4`, the grass ones dry and `_wet`), `dash_needles`,
`dash_controls` (levers and pedals), `drive_meadow` and
`drive_meadow_wet`.

## For V4 and V5

- Write `VehicleControls` and nothing else. The lever is a wish: read
  `EngineState::gear` for what is in, and `GearGrind` for a refusal.
- V5's shifter overlay: insert `AutoClutch(true)` while it is held and
  `AutoClutch(false)` after. The helper ignores the pedal while on.
- The key: `ignition` on, `starter` held until `EngineStarted` or
  `EngineState::running`.
- Seats, wheel, pedals and levers are posed parts; `dash.rs` drives the
  levers and pedals from the controls already, so V5 only writes the
  controls.
- The scripted driver (automatic gear choice, throttle easing, the
  by-hand clutch) is in `debug/checks.rs`, not in the vehicle.
- Springs and dampers fixed to the body are left for V12.
