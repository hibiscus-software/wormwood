# 0031 — Carry and parts: UAZ-469 (handoff V6)

The jeep is made of parts the player handles. Heavy things are carried in
both hands; the battery, the radiator, the plugs and the wheels are fitted
and removed by hand at their place with F and the right tool; water, oil
and petrol are poured in from cans, and petrol siphoned back out. With the
hood up a list says what is fitted. A jeep with a part missing behaves as
one would, and a bare one can be made to run with what lies beside it.
Nothing is pushed: Cody reviews first. Films and stills are in
`docs/screenshots/31/`; the films are written and run by
`tools/vehicles/parts_films.py`.

## Step 0: what was left from V5

1. **The pull to the left.** Cause: the air's drag was applied at the
   centre of mass, which sits off the centreline with someone aboard on
   one side (the driver's 80 kg on the left), while the wheels drive
   along the centreline: 9 N m at 60 km/h with a driver alone, turning
   the jeep towards whoever sat in it. The drag now pushes on the
   centreline, at the height and station of the centre of mass
   (`dynamics/step.rs`). Over 500 m at 60 km/h with the
   wheel untouched the jeep ends 1.14 m to the left with a driver alone
   (1.24 m from rest) and 1.08 m to the right with a passenger alone
   (1.19 m from rest): the camber of the pad, not the drive.
2. **Acceleration and top speed** are as 0030 left them: 0–60 km/h in
   12.33 s, 0–90 km/h in 34.05 s, top speed about 100 km/h (the check's
   band is 99.5).
3. **Step cost, release build:** one driven jeep 15.3 µs a step, ten
   122.3 µs, fifty 602.2 µs; a parked one 0.1 µs.
4. **The crosshair** is contextual, as 0030 records and
   `docs/ui/WORMWOOD_UI_V3.md` now says.
5. The films still owed from V5 are listed under "Checks" below.

## The hull, R1

`VEH_UAZ469_Final_R1.zip` replaced the hull: 196 nodes, triangles by
detail level 198,950 / 61,431 / 15,988 / 3,200. The rear arches clear the
tyre by 27 mm at full bump, so the roll limit 0027 added is gone. The
wiper blades, the rear inner panel and the lenses are the model's own;
nothing in code touches them. The amber of the indicators
(`signal_glow`) came down to (2.4, 0.6, 0.02) after the day films.

## The items

`Wormwood_Batteries.zip` held fifteen models; all are in
(`tools/items/import_items.py`, credits in
`assets/models/items/CREDITS.md`). As built, in
`assets/data/items/vehicle.ron`:

| Item | ID | kg | Cells | Carried | Use in V6 |
|---|---|---|---|---|---|
| Battery 6ST-60 | `VEH_PART_BATTERY_LIGHT` | 19 | 2 × 2 | either | the jeep's battery |
| Battery 6ST-190 | `VEH_PART_BATTERY_HEAVY` | 58 | 6 × 2 | hands | none yet (a truck's) |
| Radiator, light | `VEH_PART_RADIATOR_LIGHT` | 9 | 4 × 4 | hands | the jeep's radiator |
| Radiator, heavy | `VEH_PART_RADIATOR_HEAVY` | 22 | 6 × 5 | hands | none yet |
| Spark plugs, four | `VEH_PART_PLUG_SPARK` | 0.3 | 1 × 1 | pocket | the jeep's plugs |
| Glow plugs | `VEH_PART_PLUG_GLOW` | 0.4 | 1 × 1 | pocket | none (diesel is out of scope) |
| Jerrycan, 20 L | `VEH_FLUID_JERRYCAN` | 4.5 empty | 3 × 4 | either | petrol or water, one at a time |
| Oil can, 5 L | `VEH_FLUID_OIL_CAN` | 0.5 empty | 2 × 3 | either | oil |
| Wrench set | `VEH_TOOL_WRENCH_SET` | 3 | 3 × 1 | pocket | battery, radiator, plugs |
| Wheel wrench | `VEH_TOOL_LUG_WRENCH` | 1.5 | 3 × 1 | pocket | wheels |
| Jack | `VEH_TOOL_JACK` | 6 | 2 × 3 | either | a road wheel's corner |
| Siphon hose | `VEH_TOOL_SIPHON_HOSE` | 0.4 | 2 × 2 | pocket | petrol out of a tank |
| Tyre patches | `VEH_REPAIR_TIRE_PATCH` | 0.5 | 1 × 1 | pocket | none until V7 |
| Engine kit | `VEH_REPAIR_ENGINE_KIT` | 6 | 3 × 2 | either | none until V7 |
| UAZ-469 wheel | `VEH_PART_WHEEL_UAZ469` | 32 | 4 × 4 | hands | road wheels and the spare |

- **Item state.** An instance keeps its `condition` (0 to 100, as stage
  18 has it) through fitting and removing: the slot holds the instance,
  not a copy. A can's `contents` is one fluid and its litres; its weight
  is the can's plus the fluid's (petrol 0.74, water 1.0, oil 0.88 kg a
  litre). A jerrycan takes petrol or water, never both; the oil can only
  oil. The oil can holds 5 L, the engine 5.8 L: a full sump is a can and
  a bit.
- **Carried:** `Pocket` goes in cells only, `Hands` in both hands only,
  `Either` in cells when there is room and otherwise, or by choice, in
  the hands.

## Carrying

- Looking at an item shows the selector with **Pick up** and **Carry**
  (only Carry for a hands-only thing); the wheel chooses and F does it.
  In the Gear screen a stowed thing's right-click menu has **Carry**, and
  what is carried shows in a HANDS mount under BELT with its name and
  weight; dragging it into a grid stows it.
- One thing at a time. With the hands full, picking up is refused
  ("Hands full"); F with nothing under the crosshair puts the thing down
  in front of the feet. A wheel put down ends lying flat.
- Carrying: no sprint, no jump, no lying down, no getting into a seat;
  the walk is as fast as ever up to 10 kg and 0.6 of itself at 60 kg
  (`assets/data/vitals.ron`, `carry`).
- **Weight:** what is carried counts toward the load like everything
  else: free to 20 kg, soft limit 40 kg (no sprint, no jump, walking
  spends stamina), hard stop 60 kg (Cody's numbers).
- **The pose** is procedural: both arms are brought onto the thing in
  0.3 s and hold it in front of the chest; the legs keep the walk clip.
  There is no retargeted `Walk_Carry_Loop`; V12's clips can replace the
  hold. Pouring tips the can 65° and lifts it 0.25 m.

## Part slots

In `assets/data/vehicles/uaz469.ron` under `fittings`. The first item of
a slot's `fits` is what the definition's `mass_kg` already has in it.

| Slot | Socket node | Fits | Tool | Fit / remove | Needs | Drawn as |
|---|---|---|---|---|---|---|
| Battery | `socket_battery` | 6ST-60 | wrench set | 6 s / 5 s | hood open | the item's own model at the socket |
| Radiator | `socket_radiator` | light radiator | wrench set | 12 s / 10 s | hood open | the item's own model at the socket |
| Spark plugs | `socket_plug_1` | plug set | wrench set | 8 s / 8 s | hood open | nothing (the item is a boxed set) |
| Four road wheels | `wheel_fl` … `wheel_rr` | UAZ-469 wheel | wheel wrench | 14 s / 12 s | corner on the jack | the hull's own wheel node, shown or hidden at every detail level |
| Spare | `wheel_spare` | UAZ-469 wheel | wheel wrench | 8 s / 6 s | | the hull's `wheel_spare` node |

- Tools are looked for in the pockets and pack, then the hands, then
  lying within 2 m (`tool_reach`). The F10 panel can waive them.
- Work is timed: F starts it, a bar runs, and it is given up by moving
  0.5 m (`work_slack`), by being hurt, or by F again. Given up, nothing
  has changed. Pouring and siphoning go on only while F is held.
- A radiator taken off undrained spills its coolant.
- **Reaching parts under the hood.** The body's hulls are coarse there
  and do not move with the lid, so a target whose panel stands open is
  reached past them and chosen before anything else under the crosshair.
  Of two targets otherwise, the one the look goes through beats one it
  only passes within the aim slack of: the fuel cap sits right above the
  rear arch, and without that rule it took the look meant for the wheel.

## The jack and the fillers

- **The jack.** The hull's `socket_jack_a` and `socket_jack_b` are where
  a jack is stowed, not where it lifts, so the lifting points come from
  data: under the frame beside each road wheel, 0.22 m inboard of the
  wheel's centre and 0.42 m up. With the jack in the hands (or within
  reach) a wheel offers **Place jack**; it winds up 0.06 m in 3 s and
  holds the corner there. The jeep must not be able to roll: handbrake on
  or in gear ("Set the handbrake"). **Lower jack** hands the jack back to
  whoever lowers it, and is refused while the hub is bare ("No wheel on
  the hub").
- **Fuel.** Each side's cap (`fuelcap_l`, `fuelcap_r`) opens with F, and
  with a can in the hands offers **Pour petrol** and, with the hose,
  **Siphon petrol**: 1 L/s in, 0.5 L/s out, 39 L a tank.
- **Water** goes in at the radiator itself (0.7 L/s, 13 L), only with a
  radiator fitted. **Oil** goes in at `oil_filler_cap` on the rocker
  cover (0.2 L/s, 5.8 L). Both need the hood open.
- A pour shows "Jerrycan 13.4 L, Radiator 6.6 / 13 L" by the crosshair
  and stops by itself when the can is empty or the reservoir full.

## Missing parts

`Parts` is the truth (slots, fluids, charge); the powertrain, the dash
and the wheels read `PartsState`.

- No battery, or a flat one: no starter, no lamps, a dead dash.
- No plugs: the starter turns the engine and it never fires.
- No coolant or no radiator: the engine runs and its temperature climbs
  past 105 °C (the gauge goes with it).
- Little oil: the oil lamp below a quarter.
- No fuel in the tank the tap is on: the engine runs on the carburettor
  bowl for some seconds and dies.
- A road wheel missing: that corner rides on its drum (grip 0.4, as V2
  has it). With an open differential on each axle a missing driven wheel
  takes the drive of its axle; with the front left and rear right both
  off the jeep does not move at all.
- The body's mass and centre follow what is fitted and poured in
  (`access::seats::carry`), with the occupants.

## The list under the hood

With the hood up (from 0.9 of its travel) and the player on foot within
2.2 m of the radiator's filler, a read-only list stands at the left of
the screen in the HUD's style: battery with its charge, radiator with its
coolant, plugs, oil, each tank, and the five wheels. What is missing
reads "Missing" in the theme's warning colour. It is not interacted
with.

## Presets and the F10 panel

- `complete`; `bare`: no battery, plugs or radiator, the front left and
  rear right road wheels gone (the spare stays), tanks, coolant and oil
  empty; `custom` is whatever the panel has made of it.
  `WORMWOOD_VEHICLES=uaz469:weathered:6,-6,0:-:bare` (or `complete`, or
  `only=slot+slot`).
- The panel: the preset, each slot fitted or emptied, the litres of each
  fluid, whether tools are needed, and **kit**: wrench set, wheel wrench,
  jack, siphon hose, a jerrycan of petrol, one of water, a can of oil, a
  battery, a radiator, plugs and two wheels, laid in two rows 2.8 m to
  the vehicle's right.

## Messages for V9

`CarryStarted`, `CarryEnded`, `PartWorkStarted`, `PartWorkEnded` (with
whether it was done or given up), `PartFitted`, `PartRemoved`,
`JackRaised`, `JackLowered`, `WheelOnHub`, `PourStarted`, `PourStopped`,
`SiphonStarted`, `SiphonStopped`. The F10 panel lists them as they come.

## After the handoff: driving changes Cody asked for

- **The readout** (speed, gear, lamps) shows from the driver's eyes as
  well as from the view round the vehicle.
- **The shifter is a free drag.** The hand (`Cab.grip`) goes wherever the
  mouse takes it and the knob is the nearest point of the gate to it, so
  a drag roughly towards a gear gets it, across the gate's walls; second
  to third is one diagonal drag. A full throw is 4 cm of mouse
  (`throw_cm`, was far more), times the new `shifter_sensitivity`.
- **Automatic gearbox**, a setting, off by default: with the lever let
  alone and no foot on the clutch the forward gears change up at
  3,000 rpm and down at 1,300 rpm, no sooner than 1.2 s after the last
  change (`auto_up_rpm`, `auto_down_rpm`, `auto_dwell_s`). The lever
  still chooses reverse, neutral and the gear to pull away in.
  **Changed 2026-12-24** (Cody: "doing weird things"); see "Driving by
  the keys, after W1" in `0030-driving-controls.md`.
- **Settings, Controls** has a third page, Assists (automatic clutch,
  automatic gearbox, shifter sensitivity): the Driving page was full.

## Checks

Each is a film (`.mp4`) with stills of the same name in
`docs/screenshots/31/`, made with the debug build; the frame times are
from the release build. `cargo test`: 476 pass (ten of them the parts').

| Check | Film | Result |
|---|---|---|
| Carry: battery, radiator, wheel, jerrycan, jack taken up with Carry, walked, put down | `v6_carry` | all five; sprint and jump do nothing while carrying; a seat is refused "Hands full" |
| A second carry | `v6_refusals` | "Hands full" |
| Light battery from the hands into the pack, and back out by right-click | `v6_stow` | Hands menu: Inspect, Stow, Put down; stowed it fills 4 of the pack's 12 cells; its menu there: Inspect, Carry, Drop; Carry puts it back in the hands |
| Weight: wheel and a filling pack | `v6_weight` | 33 kg: free to walk; 52 kg: "overloaded", no sprint or jump, walking drains 2 stamina a second; 71 kg: "cannot move", speed × 0 |
| The revival, by hand only | `v6_revival` | bare jeep and kit: hood, battery (6 s), radiator (12 s), plugs (8 s), 13 L of water, 5 L of oil, hood shut, jack and wheel front left and rear right, fuel cap, 20 L of petrol, in, started, away to 41 km/h |
| The list against the truth, three stages | `v6_revival_list_1/2/3.png` | bare: five "Missing", fluids 0; after the engine bay: battery 100 %, radiator 13.0 / 13 L, plugs, oil 5.0 / 5.8 L, two wheels missing; at the end: all fitted, left tank 20.0 / 39 L |
| Refusals | `v6_refusals` | no tool: "Needs a wrench set"; hands full; hood closed: the part is not offered; handbrake off: "Set the handbrake"; water into the tank: "Wrong fluid"; "Tank is full"; "Jerrycan is empty" |
| Cancel at half | `v6_cancel` | walked off 0.52 m at 3 s of 6: the work stops, the battery is still in the hands, the list still says Missing |
| No battery | `v6_missing` | the starter does nothing |
| No plugs | `v6_missing` | the starter turns it for 3.4 s and it never fires; with them back it starts |
| No coolant | `v6_coolant_none`, `v6_coolant_full` | from 100 C over 25 s of hard driving: without, up to 104.2 C and still rising; with 13 L, down to 91.5 C |
| Three wheels | `v6_three_wheels` | the corner drops onto its drum; the jeep rolled a few metres down the slope with the handbrake on as the wheel came off; flat out in first it drags itself along at under 2 km/h |
| Siphon and pour | `v6_siphon` | 10 L out of the left tank in 20 s (30 to 20 L), poured into the right (5 to 15 L) |
| Part mass | `v6_mass` | body mass in the physics after each: bare 1,481.9 kg by sum; battery 1,500.7; radiator 1,509.7; plugs 1,510.0; wheels 1,542.0 and 1,574.0; coolant 1,587.0; oil 1,592.3; tanks 1,621.1 and 1,650.0, the definition's mass |
| Free-drag shifter | `v6_shifter`, `v6_shifter_levers` | first, second, across to third, fourth and back to second, each by one straight drag |
| Automatic gearbox | `v6_automatic` | first by hand, then 2, 3, 4 by itself to 63 km/h and 3, 2, 1 on the way down |
| Readout from the eyes | any seat film | speed, gear and lamps at the foot of the screen |
| R1 lamps, wipers, dampers | `r1_lamps_*`, `r1_wipers_*`, `r1_dampers_*` | made |

Leftovers of V5:

| Check | Film | Result |
|---|---|---|
| A ground gear | `v5_grind` | clutch on its key, let up as the lever arrives: "gears ground" four times (third, second, third, second). With the pedal fully up the helper takes the clutch and nothing grinds, which is why 0030's film showed none |
| "Engage the front axle first" | `v5_front_axle_first` | refused standing in two wheel drive; with the axle in, low range goes in |
| Passing at night | `docs/screenshots/30/drive_night_passing` | runs to the tripod and past it at 73 km/h on main beam, then brakes |
| Headlamps on the meadow | `v5_meadow_lights`, `v5_meadow_lights_outside` | dipped and main beam among the trees, handbrake on |
| Night frame time, lamps lit | `v5_night_*.png` | below |

Night, 23:00, clear, 1920 × 1080, vsync off, release build, 1,200
frames, the camera behind the jeeps looking along their beams:

| | no jeep | one, dipped | five, dipped |
|---|---|---|---|
| High, mean (p99) | 9.29 ms (10.78) | 9.90 ms (11.23) | 11.06 ms (12.34) |
| Ultra, mean (p99) | 11.78 ms (13.57) | 12.99 ms (14.78) | 15.94 ms (17.88) |

A lit jeep costs about 0.6 ms on High and 1.2 ms on Ultra for the first
and 0.3 to 0.8 ms for each one more; five on Ultra are still inside
60 FPS (63).

## Awkward points in the models

- The jack sockets of the hull are stowage, not lifting points (above).
- The plug item is a boxed set; nothing shows in the head when fitted.
- The fuel caps sit directly above the rear arches: from close to a
  rear wheel the cap is nearer the eye than the wheel.
- A wheel put down lies flat; it does not stand or roll.

## Not done

- The carry pose is procedural; no carry clips (V12).
- No third-person film of carrying; the films are from the eyes.
- A wheel in the hands is below the view when looking ahead; it shows
  when looking down.
- With the hood shut, looking at the hood from the side through where a
  part is finds nothing; the hood opens from its own target at the front
  edge (as 0029 has it).
- `docs/ui/WORMWOOD_UI_V3.md` does not yet describe the HANDS mount, the
  parts list or the Assists page: it is Cody's document.
- The coolant film starts the engine hot by a film command; warming a
  cold engine to overheating takes many minutes of driving.

## For V7, V8, V11

- **V7** (wear and failures): every fitted part is an item instance with
  its `condition`; a failure can lower it or empty the slot, and
  `PartsState` already carries the result to the engine, the dash and
  the wheels. The tyre patches and the engine kit are items without a
  use. Fluids are plain litres: a leak is a rate.
- **V8** (cargo): what is carried in the hands is one instance at
  `Location::Hands`; putting it into a vehicle's grid is the same move
  the Gear screen makes into a pack. The jack has stowage sockets on the
  hull (`socket_jack_a/_b`) that nothing uses yet.
- **V11** (wrecks): `Parts::new(def, &Preset)` makes a jeep from a
  preset; a rolled one is a `Custom` with each slot and fluid drawn, and
  `Fitout` must be in the spawn bundle (the body reads it as it is
  added).
