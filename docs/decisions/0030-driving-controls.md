# 0030 — Driving controls: UAZ-469 (handoff V5)

Whoever sits in the driver's seat drives the jeep: steering, throttle,
brake and clutch on keys, the ignition key, the gear lever worked with the
mouse while Left Alt is held, handbrake, front axle and range, horn, dipped
and main beam, indicators, wipers, and the dashboard's switches with F.
The F10 debug drive stays for a jeep with nobody at the wheel. Nothing is
pushed: Cody reviews the driving feel first. Films and stills are in
`docs/screenshots/30/`.

## Step 0: what was fixed first

1. **Handbrake creep** and 2. **the placed jeep sliding on the meadow**:
   fixed and committed before the rest (`61407e3`).
3. **The driver's legs.** A seat has a `pose` in the vehicle's data
   (`SeatPose`: a hip offset and, for each leg, `lift`, `out`, `bend`,
   `foot` in degrees), applied over the one sitting clip by
   `character::animation::sit` (no two-bone solver; the hands stay in the
   lap). The driver's: right thigh 12° towards the left one, both shins
   bent 21° further with the toes up 24°. The right knee clears
   `lever_gear` in every gear (`legs_gear_*.png`), from below see
   `legs_under*.png`. The first version of the fit did nothing on a still
   clip (it told its own work from the clip's by the thigh's rotation,
   which a still clip writes unchanged); it now goes by the change tick.
4. **Acceleration.** With one 80 kg driver on flat tarmac, shifting at
   3,800 rpm with the helper:

   | | handoff | before | now |
   |---|---|---|---|
   | 0–60 km/h | 12–15 s | 9.1 s | **12.3 s** |
   | 0–100 km/h | 33–40 s | | not reached in 90 s (99.8 km/h) |
   | top speed | 100–105 km/h | | about 101 km/h |

   Values: `engine.torque_scale` exists and is **1.0** (0.85 dropped the
   top speed to 94 km/h and stalled the idle); `transfer.efficiency`
   0.88 → **0.85**; `engine.inertia` 0.25 → **0.45** (0.5 failed the wet
   grass climb in 4WD); `gearbox.shift_time` **0.7 s**, throttle shut
   while the lever is between gears. Gear ratios untouched; the drag is
   as 0027 recorded it (a lower one broke the coast-down, the cruise
   consumption and the drop test).

   **For Cody:** 0–100 in 33–40 s and a top speed of 100–105 km/h cannot
   both hold with the recorded drag: a car whose top speed is 101 km/h
   approaches 100 asymptotically. Either the top speed goes to about
   110 km/h (more power at the top of the curve), or the 0–100 target is
   read as 0–95. The test asserts 0–60 in 12–15 s and at least 97 km/h
   reached.
5. **Step cost in a release build** for 1, 10 and 50 driven jeeps: not
   measured in this pass (see "Not done").

## How it works

- **One input.** `VehicleControls` is the handoff's `DriverInput`; the
  name is 0028's and the record wins. `controls::drive::drive` is the one
  system that writes it from keys: for the vehicle whose driver's seat
  the player is in, or, with the F10 debug drive on, for the nearest
  vehicle that has no driver (`AtTheWheel`). A vehicle with a driver is
  never debug-driven. The engine keeps running when the driver gets out.
- **Keys** live in `Settings.controls.vehicle_keys` and are live only at
  the wheel (`input::Driving`); they are rebound on Settings → Controls →
  Driving. Walking keys and driving keys may share a key; they never
  meet.
- **One function per action.** Keys and F both go through
  `controls::operate` (`Operate::…`); a unit test checks that each
  F target sends the `Operate` its key does.
- **The cab** (`controls::cab`) runs every vehicle's switches, lamps,
  indicators, wipers and horn whether or not anyone is in it, and poses
  the parts. `controls::lamps` owns the lights.

## Keys as built (defaults; Cody has not confirmed them)

| Action | Key | Notes |
|---|---|---|
| Throttle | W | full in 0.25 s, off in 0.15 s |
| Brake | S | full in 0.20 s; never selects reverse |
| Steer | A / D | |
| Clutch | Left Shift | pressing it takes over from the helper |
| Handbrake | Space | toggle |
| Shifter | Left Alt (hold) | the mouse moves the lever |
| Ignition | I | tap on/off; held with the ignition on: starter |
| Horn | H | |
| Headlights | L | off, dipped, main |
| Wipers | **O** | the handoff's P is the debug clock's pause |
| Indicators | Q / E | hazard is `ctrl_hazard` with F; it has no key |
| Front axle | G | |
| Range | T | refused in 2WD and above 5 km/h |
| View | V | as V4 |
| Get out | hold F | as V4 |

## Steering

Lock to lock about 1.0 s at rest and 2.5 s at 60 km/h. A held key asks
for the lock that corners at `limit_g` 0.6 on dry tarmac, never less than
`least_angle` at the road wheels. Let go, the wheel comes back at
`centre_rate` 1.2 locks a second at 10 m/s, in proportion to speed (up to
twice that) and to the front tyres' load, and not at all standing.

**Different from the handoff:** `least_angle` is **1°, not 4°**. The two
rules conflict: 4° is more than 0.6 g asks for from 51 km/h up (0.83 g at
60, 1.5 g at 80), and a key held for 1.2 s at 85 km/h built 0.78 g and
spun the jeep off the pad. At 1° the 0.6 g rule is in charge up to the
jeep's top speed. Both numbers are data.

## The shifter

- Held Left Alt shows the gate, the knob, the selected gear, an rpm bar
  with the limit, and the 4WD and range marks with their keys. Cody moved
  it from the handoff's centre-low to **bottom right, left of where the
  weapon HUD will be**.
- **The gate is the pattern on the dashboard's plate** ("схема
  переключения"): reverse left and forward, 1–2 in the middle plane, 3–4
  on the right. 0028 had guessed reverse right and back; the lever's
  leans in `dash.gear` were changed to the plate and the gate is derived
  from them, so lever and overlay cannot disagree.
- Sensitivity: end of one slot to the end of the opposite one is 12 cm of
  mouse at 315 counts/cm (800 dpi), times the mouse sensitivity setting.
  A gear is asked for 0.9 of the way down its slot, let go at 0.75; the
  knob drops into a slot from 0.45 of the way to the next plane.
- The helper works the clutch while the overlay is held, and always if
  `automatic_clutch_always` (default on; Settings → Controls → Driving and
  the F10 panel). Left Shift held makes the change fully manual. Letting
  go between slots falls to neutral.
- First and reverse are refused above walking pace: the knob stops at the
  slot's mouth with "Too fast: no synchromesh".

## Ignition

Off, on, starting; `ctrl_ignition` turns (0°, −45°, −80°). `requires_key`
is in the data and off; on, it only refuses with "No key" (there are no
keys to carry yet).

## Lights

- Two spot lights 0.10 m ahead of `light_head_l/r`, tungsten (1.0, 0.72,
  0.42). Dipped: 150,000 Bevy lumens each (about 12,000 cd) through a
  mask with a flat cut-off 1.6° below level, which meets the road 35 m
  ahead. Main: 400,000 (about 32,000 cd), an 16° half cone 0.6° down,
  lit to 110 m.
- Shadows by tier: Low and Medium none, **High one headlamp**, Ultra
  both.
- **Exposure.** The exposure is scripted from the sky, so a night's is
  set for starlight and the first headlamps washed the whole frame white
  (Cody's report). `sky::LampLight` now carries what lit lamps about the
  camera give, and the exposure and the night grading meter it with the
  sky: 8 lx dipped, 20 lx main, halved 15 m from the jeep, followed in
  0.35 s. Behind the lamps the road is exposed and the night beyond goes
  black. These three numbers are the ones to tune by eye.
- Tail lamps 60 lm, brake 500 lm, red, 8 m; `light_dash` 12 lm in the
  cab; `light_high_beam` on main. The head and tail lenses glow; the
  headlamp lenses far above white (400 and 3,000 on the red channel,
  dipped and main), so that the bloom makes lamps of them from in front
  at the exposure the beams leave.
- Indicators at 1.5 Hz, self-cancelling off the wheel; hazard.
- Electrical load is drawn from the battery: main beam flattens a full
  one in about 3 h, dipped in about 6 (unit test). Below 25 % charge the
  lamps dim, below 3 % they are out and the starter does not turn.
- Wipers 45 sweeps a minute, in step, park when switched off, publish
  their phase for V10, and refuse with the windshield folded.
- Lights exist at every detail level.

## Dashboard controls with F

`ctrl_ignition`, `ctrl_lights`, `ctrl_wiper`, `ctrl_hazard`,
`ctrl_fuel_sel`, `ctrl_choke`, `ctrl_throttle` are V4 targets (a small
sphere at the node) for the driver, and for the front passenger where in
reach. Stored poses (degrees, or millimetres for pulled knobs):

| Part | Poses |
|---|---|
| `ctrl_ignition` | 0, −45, −80 |
| `ctrl_lights` | 0, 8, 16 mm |
| `ctrl_wiper`, `ctrl_hazard` | 0, 8 mm |
| `ctrl_fuel_sel` | 40, −40 |
| `ctrl_choke`, `ctrl_throttle` | 0 to 22 mm |
| `horn_button` | 0, −3 mm |

`ctrl_fan`, `ctrl_reset`, `ctrl_search`, `ctrl_cargo` are not targets.

## Messages (for V9)

`HornStarted`, `HornStopped`, `SwitchClicked { control }`,
`IndicatorTick { lit }`, `WiperPass { parked }`, `HandbrakeSet`,
`HandbrakeReleased`, `IgnitionTurned { to }`,
`TransferShifted { front_drive, low_range }`. All carry the vehicle.

## Asked for by Cody during the stage

- The interaction selector's panel is translucent like the rest of the
  HUD (0029 updated).
- The crosshair is contextual (shown only when there is something to
  use) and has styles: off, dot, cross, dot and cross (Settings →
  Interface). Its default is the dot; `WORMWOOD_UI_V3.md` section 5
  still says the crosshair starts off, which was written for an
  always-on one. Cody to confirm the default.
- Settings → Controls has two pages inside it, General and Driving.
- A third-person driving strip (speed, gear, tell-tales) with a setting
  to turn it off.

## Model findings

- No exterior indicator lamp nodes: the indicators show on the dash
  tell-tale only.
- Head and tail lenses are primitives of `body` sharing "UAZ / Glass";
  they are found by nearness to the light nodes.
- The `ctrl_*` knobs are pull knobs and are slid, not turned.
- The wipers pivot at the top of the screen and their arms (0.49 m) are
  longer than the panes are high (0.44 m), so the sweep is limited to
  where the blade stays on its pane.
- **The wiper blades are modelled across the end of their arms** (a T),
  not along them, so a blade lies diagonally over the driver's view when
  parked and wipes a narrow band. The sweep, timing and parking work;
  the shape needs fixing in the model (`wiper_l`, `wiper_r`).

## Found and not fixed

- **The jeep pulls gently to the left** with the wheel straight and a
  driver alone: about 0.01 g, 30 m of drift in 500 m (it left the test
  pad in the first long film). The steering input is exactly zero. An
  80 kg driver on the left is too little to explain it by load alone;
  the cause is not found. The films start to the right of the pad's
  middle to allow for it.
- The keys are all or nothing, so the films' slaloms are not at a
  steady speed: "40" runs from 33 to 46 km/h, at up to 0.5 g with one
  sample of 0.8 g on the last reversal (the tail steps and comes back);
  "60" runs from 55 to 70 km/h at up to 0.34 g. A key held at 83 km/h
  gives 0.33 g and the jeep settles when it is let go (`drive_hold_80`).
- **No grind in the manual film.** While the overlay is held the helper
  stands in whenever the pedal is up (as the handoff has it), so a gear
  asked for without the pedal goes in by the helper, and a grind needs
  the pedal part of the way down, which the film's all-or-nothing keys
  cannot hold. The grind itself is V3's and has its own check and test
  (`grind`). `drive_manual` shows the clean pull-away and both stalls.
- `drive_refusals` shows reverse refused at 20 km/h and the range lever
  refused at 20 km/h in two and in four wheel drive ("Too fast for the
  range lever" both times, the speed being checked first); "Engage the
  front axle first" is shown only by the unit test.
- `drive_night_passing` stops about 10 m short of the tripod: the pad
  ends 60 m behind it.
- A switched-on helper used to count as a grind while it was still
  letting the clutch go; that is fixed (the gear waits).

## Not done

- Release-build step cost for 1, 10, 50 driven jeeps, and the frame-time
  comparisons (one and five jeeps at night, High and Ultra, 1080p).
- The view zoom Cody asked about: waiting on his choice of key.
- The flat-battery film sets the charge rather than waiting three hours.

## Driving by the keys, after W1 (Cody, 2026-12-24)

Cody: the automatic gearbox did weird things, and the jeep could not be
steered while braking nor given throttle and brake together. Driven
headless by the keys (`vehicle::tests::auto`, through `controls::drive`
itself), three causes:

- **The brake key locked the front wheels.** A held key took the pedal
  to the floor in 0.2 s; from 45 km/h the front wheels locked and the
  jeep turned at 0.00 rad/s whatever the wheel did. A key is down or up
  and a foot is not: the foot on the brake key (`hands::BrakeFoot`) now
  comes up when a front wheel locks above 2 m/s, goes straight back to
  85 % of where it locked once the wheel turns, and feels its way down
  from there (`pedals.brake_ease`, `brake_find`, `brake_least`,
  `brake_lock_speed`). Braking with a steering key held from 50 km/h the
  jeep turns at 0.4 rad/s; from 60 km/h it stops in 25.8 m by the key
  against 23.2 m with the pedal put flat at once (1.7 m of that is the
  0.2 s the key's pedal takes to go down). The pedal itself, written by
  anything else, is as it was.
- **Throttle and brake together, standing, did nothing.** The automatic
  clutch bit against the brakes and held the engine at 1,150 rpm with
  the clutch slipping. Standing in gear with the brake on, the helper
  now keeps the clutch out, as a driver's foot does: the throttle revs
  the engine, and the brake let go, the clutch bites and the jeep goes
  (`helper::Seen::braking`). On the move both pedals work against each
  other as before.
- **The automatic gearbox followed the engine's speed.** It changed up
  at 3,000 rpm whatever the throttle (fourth by 51 km/h with the foot
  down), never changed down for a floored throttle, and did nothing in
  neutral. It is now `controls::auto`: it goes by what the engine would
  turn at in each gear at the road speed (the engine's own speed flares
  whenever the clutch slips), and by the throttle as it has been over
  the last 0.4 s (a tapped key is a light foot). Up at 2,500 rpm with a
  light foot and 3,700 with it down (`auto_up_easy_rpm`, `auto_up_rpm`);
  down below 1,150 (`auto_down_rpm`), or with the foot down when the
  gear below would turn slower than 2,700 (`auto_kick_rpm`); second to
  first only at a crawl; 0.8 s after a change has gone in at the
  soonest. The throttle takes first out of neutral (rolling, the gear
  that fits the speed). Reverse is still the lever's. Measured: foot
  down from rest, second at 25, third at 39 and fourth at 65 km/h,
  80 km/h in 19.8 s; braked from 70 km/h it comes down 3, 2, 1 without
  stalling; feathered at 50 km/h for 20 s it stays in fourth; floored at
  40 km/h in fourth it takes third.

## The automatic gearbox: reverse and no stalling

Cody: with the automatic gearbox on the engine should not stall, and S
still held at a standstill should take reverse.

- **Reverse by the brake key.** `auto::turn_round`: the brake key held
  alone for 0.3 s below 0.3 m/s takes reverse (a stop is a stop first),
  and from then on the feet change keys (`auto::Keys::feet`): S is the
  throttle and W the brake. W held alone at a standstill in reverse
  takes first again. Both keys together turn nothing round. The lever
  can still be put in reverse by hand. This replaces "reverse is still
  the lever's" above.
- **No stalling.** With the setting on the clutch helper never lets go
  (`AutoClutch` stays on; a foot on the clutch pedal only holds the
  clutch further out). And while the helper works the clutch, an engine
  with fuel that is dragged below its stalling speed (locked wheels in
  gear stop the gearbox within a step, sooner than the helper's foot)
  has its clutch thrown out and is left turning at that speed instead
  of stopping (`Drivetrain::finish`). This holds for the helper
  wherever it works, so also with the shifter held or the automatic
  clutch on. An engine out of fuel or switched off still stops.
- Checked in `vehicle/tests/auto.rs`: S held from 30 km/h stops, takes
  reverse and backs up, W then stops it and drives off in first; the
  handbrake pulled at 40 km/h in gear does not stall it.

## For V6, V7, V9

- V6: parts that are controls keep their `Switch` entry; a removed part
  should make its `Operate` refuse.
- V7: every consumer and its amps are in `powertrain::supplies::Loads`;
  failures can cut one there. Bulbs are per lamp entity.
- V9: the messages above; the horn has start and stop, the indicator
  relay a tick per change, the wipers a pass per end of sweep.

## Later

- V6b (0044): a held steering key also asks for no more than
  `limit_grip` of the ground's side grip, a released wheel follows a
  slide of the rear, and Steering help is a setting beside the others.
