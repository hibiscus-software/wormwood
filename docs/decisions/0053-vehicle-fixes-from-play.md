# 0053 — Vehicle fixes from play (handoff VT1c)

Seven faults Cody found driving the three vehicles. Engine code and
vehicle data only; no model file changed.

**Not seen.** Nothing here was looked at or listened to in the game:
tests and figures only. The handoff was written from main at 1ee05c4
without the game running, and in four places the code turned out to be
otherwise than it supposed. Those are marked **Differs** below.

The checks are in `src/vehicle/access/play.rs` (what a look finds),
`src/vehicle/tests/play.rs` (what needs a vehicle on its wheels) and
`src/audio/vehicle/voices.rs` (the loops). Each prints what it measured:
`cargo test play -- --nocapture`.

## 1. A lid that stands open can be shut

- The Ural's battery box and the GAZ-66's battery locker had no target
  of their own: once open, the look fell on the batteries under the lid
  and nothing offered to close it. Each now has an interaction
  (`battery_lid`) on a sphere that moves with the lid. `Sphere` targets
  take an `offset` in the node's own frame for this, since a lid's node
  is at its hinge.
- For every vehicle: an interaction that offers work on what lies under
  an open lid (a slot, a filler) now also offers that lid's own line,
  named ("Close: battery box"), after its own lines. What lies under a
  lid never hides the way to close it.
- `every_open_lid_can_be_shut` walks every vehicle file, wrecks
  included. For each panel that anything toggles it opens the panel,
  poses its parts, and looks with a real ray against the posed collision
  shapes from every 0.2 m of ground round the body and from every seat.
  All 40 panels can be shut. The two that can be shut only from a seat
  are the Ural's folding benches, which are reached from the bed.

## 2. Seats are chosen by looking at them

- The Ural and the GAZ-66 had no seat targets in the cab, only doors, so
  the Ural's middle seat could not be chosen. Both now have a 0.30 m
  sphere at each cab seat's socket, as the jeep has.
- Every seat's line names it, on all three: "Get in: driver's seat",
  "Move here: middle seat". The name is the seat's `name` in data.
- Two seats that a look passes through are told apart by which is nearer
  the look's line, not which is nearer the eye (within 3 cm they count
  as both on it, and the nearer wins as before).
- Standing at a seat's open door, the seat is in sight past the
  vehicle's own collision shapes. A truck's cab floor is above a standing
  player's eyes and its hull hid the seats. Anything that is itself a
  target and nearer (a shut door) still wins, and so does anything that
  is not the vehicle.
- `every_cab_seat_is_chosen_by_looking_at_it`: from where each door is
  stood at, and from each neighbouring seat, a look at the seat's socket
  offers that seat by name. All pass on the three vehicles, except three
  looks on the jeep that end on something shut in front of the seat (the
  other rear door, the spare wheel's carrier), which is right.

## 3. The key is found from the driver's seat

Measured from the driver's eyes (`the_key_is_found_from_the_drivers_seat`):

| | from the eye | to the side | down | view limit down |
|---|---|---|---|---|
| UAZ-469 | 0.93 m | 45° right | 34° | 60° |
| GAZ-66 | 0.65 m | 10° left | 55° | 60°, now 70° |
| Ural-4320 | 0.75 m | 23° left | 46° | 60° |

**Differs.** The Ural's key was never outside the seated view. It is
behind the steering wheel's rim as seen from the seat, and its target
was a 2.5 cm sphere that the look had to meet exactly, among other
switches. On both trucks the key's sphere is now 4 cm and may be missed
by the aim slack, and from a seat the target nearest the look's line
wins. A look that misses the key by 5 cm still finds it from three sides
of four on both trucks. The GAZ-66's key was 5° inside the limit; its
view now turns 70° down.

The keyboard key is **I** (`Settings.controls.vehicle_keys.ignition`):
a tap switches the ignition, held it turns the starter. It works with
the crosshair anywhere. Sitting down at the wheel of an engine that is
off, the prompt says "Hold I to start" (with whatever the key is bound
to).

## 3b. It starts on the held key

`every_vehicle_starts_on_the_held_key` seats a driver in a new, complete
vehicle with default settings and holds the key, in neutral and in first.
Seconds from pressing the key to the engine running:

| | as made, default weather (0 °C) | warm (80 °C) | cold (-5 °C) |
|---|---|---|---|
| UAZ-469 | 5.53, now 3.27 | 1.18 | 6.57, now 3.73 |
| GAZ-66 | 5.48, now 3.22 | 1.10 | 6.52, now 3.68 |
| Ural-4320 | 2.32 | 1.23 | 4.9 by reckoning, now 3.85 |

In first it takes the same time as in neutral: with the default
settings the automatic clutch opens while the starter turns.

**Differs.** No fault was found that stops the Ural starting. What was
found is that it took long enough to look like one. A vehicle that wears
follows the weather's temperature, and below 5 °C the Ural had to be
turned 2.5 times as long: 4.9 s of holding with nothing said. The two
petrol engines were worse (5.5 s without the choke), which nobody
reported.

- Ural `cold_start.times` 2.5, now 1.7.
- UAZ-469 and GAZ-66 `choke.lean_start` 3.0, now 1.1. This changes a
  figure of 0045 (cold start at 0 °C without the choke was 6.2 s). The
  choke still halves the time.
- **A crash, found by the test.** Holding the starter with no battery
  fitted divided 0 by 0 in `engine::turn` (the starter's free speed is
  nothing without a battery) and the NaN stopped the game in the
  driveline. Fixed.
- While the key is held and the engine has not caught, one line says
  why, the first that applies: "No battery" (or "Front battery missing"
  where one of two is out, by the slot's name), "Battery flat", "Out of
  fuel", "In gear: press the clutch", "Cold engine: keep holding" (when
  it must turn 2 s or longer). Nothing while it is simply about to
  catch. The words are `ignition.hints` in a vehicle's data and default
  to the same on all three.
- "Wrong fuel" and "Cab is tilted" are not among them. The wrong fluid is
  refused at the filler, so it never reaches a tank; a tilted cab already
  refuses the key with its own line (`ignition.blocked`).
- F4, Vehicle tab, Powertrain: a "Start" line with the key's position,
  the starter's share of its torque, the engine's speed against the
  speed it fires at, seconds turned against seconds needed, the fuel in
  the bowl, and each battery.

## 4. The steering wheel turns about its rim

A part may have a `pivot`: a point and an axis in its node's frame, used
in place of the node's origin and its named axis. Measured from each
model's mesh (`the_steering_wheel_turns_about_its_rim`, a circle fitted
to the outer 30 % of the wheel's points):

| | rim's middle | axis | before | now |
|---|---|---|---|---|
| UAZ-469 | (0, 0, -0.004) | Z | 0.1 mm | no pivot needed |
| GAZ-66 | (0.0006, 0, 0.0013) | (0, 0.9995, 0.0316) | 2.8 mm | 0.09 mm |
| Ural-4320 | (0, 0.018, 0.0425) | (0.0004, -0.0848, 0.9964) | about 36 mm (reckoned from the offset) | 0.20 mm |

**Differs.** The handoff gave the Ural's offset as 38 mm in y; it is
18 mm in y and 42.5 mm along the column, and its axis leans 4.9° from the
node's. The GAZ-66's wheel is not 12 mm off: its axis leans 1.8°.

**To undo.** When repaired models arrive with the node on the rim's
axis, delete the two `pivot` entries. The test then says whether the
models are right.

Double-sided rendering was not switched on.

## 5. Getting out with the gearbox helped

In `controls::drive`, when a driver leaves: if the automatic gearbox or
the automatic clutch is on in the settings, the lever goes to neutral
before the pedals are let go. With neither it stays in gear and stalls,
as before. A script taking the controls is not a driver leaving.

**For Cody to decide.** With the default settings (automatic clutch on,
automatic gearbox off) it now also goes to neutral, as the handoff chose.
The other reading is that a driver who shifts for himself should find it
in the gear he left it in.

Getting out with the handbrake off, the prompt says "Handbrake off".

`a_helped_driver_leaves_it_in_neutral`, on all three: stopped in first
with the automatic gearbox, left, 5 s later running in neutral; the same
with the automatic clutch alone; with neither, stalled in first.

## 6. The loops are heard

**Differs.** The loop voices did not lack `AudioEvents`: bevy_seedling
0.9.0 adds it to every `SamplePlayer`. The cause is in the library's
`get_effect_mut`, which fails with `MatchedMultiple` for any sample that
has more than one effect of any kind. It counts the sample's effects and
not those the query matches, because Bevy 0.20's `iter_many_unique`
yields every entity it is given. A vehicle's loop has a volume, a
low-pass and a spatial node, starts silent and is faded up through that
call, so no loop was ever faded up: engine, tyres, starter, horn. The
one-shots carry their volume on the player and were heard.

- `audio::engine::effect_mut` finds the effect by what the query
  matches. The vehicle voices and `set_volume` use it.
- **This reaches past the vehicles.** `set_volume` is what the rain, the
  wind, the foliage and the ambience set their loops with. Their beds
  have one effect and always worked. Their spatial loops have two
  (volume and spatial) and start silent: the rain's, the wind's and the
  foliage's placed loops have been silent for the same reason and will
  now be heard, at gains nobody has heard. If that is too much at once,
  put `get_effect_mut` back in `set_volume` alone.
- A voice that cannot be worked is never doubled: `Samples.spawned`
  remembers the voice of each (vehicle, layer), and a second is not
  spawned while the first lives. It says so once in the log.
- `every_loop_asked_for_has_one_voice_that_plays` runs the real `play`
  system on bevy_seedling's mock backend (a dev-dependency feature,
  `profiling`), with the real loop files where they are built and a tone
  where not. After 3 s: one voice for each loop asked, never a second,
  each with `AudioEvents`, its volume up, its sampler turning.
- Nothing else uses `speed_to` or `speed_at` on a sample.

**For W7 (weapon audio).** Any voice with more than one effect: use
`audio::engine::effect_mut`, never `get_effect` or `get_effect_mut`.

The gains are still V9's first values. Nobody has heard them.

## 7. Wheels in the ground

**Differs: not reproduced.** `every_vehicle_stands_on_the_ground` runs
the handoff's cases on all three vehicles, on a solid slab and on a
heightfield like the terrain's:

- (a) parked ten minutes with the lights on;
- (b) through one frame of 250 ms and one of a second;
- (c) put down with the right wheels 0.1, 0.3 and 0.5 m in the ground;
- (d) rolled 15 degrees and let go;
- (e) each right tyre flat, each right wheel off.

Run against main's wheel code, **every case already ends level** (within
0.35 degrees, no wheel low). None of them fails today, so none of them is
what Cody saw at x 1470, y 0665, and the cause of that is not found. What
the tests do not have is the real map: a road's edge, and terrain tiles
that load and unload under a parked vehicle. That is where to look next,
with the new red line on the F4 tab to say when it happens.

What was changed is what reading the code showed could let a wheel
through, and the tests hold it to main's results:

- The wheel's cast started `travel_up + 0.15` above the wheel's rest
  (0.25 m on the jeep, 0.38 on the trucks). It now starts at least a
  wheel's radius above, so a wheel must be under past its top to begin
  inside the ground.
- A cast that begins inside something used to be dropped as a wall. Now a
  ray down the wheel's middle looks for the ground: found below, the
  wheel stands on it; not found, the terrain is looked for above the
  wheel (a heightfield is a surface, and nothing is met from under it).
- A wheel in the ground past its top is pushed by the body's own up as
  one at the top of its spring's travel, short of the bump stop. Past the
  stop it threw a jeep put down 0.5 m deep onto its side; with a fifth of
  the travel the jeep stayed tilted; with this it stands level, as on
  main.
- `GROUND_LEAN` is as it was: a real wall is still not ground.
- Nothing is teleported.
- F4, Vehicle tab, Body and wheels: a red "wheel under ground" line for
  a fitted wheel that has had nothing under it for 2 s while the terrain
  is above it (`WheelState.under_ground`).

(e) does not end level and is not asked to: a flat tyre leans it 1.5 to
2.4 degrees, a wheel off 2.4 to 7.5. No wheel goes under.

Bump stops, alone, at the end of their 20 mm, in corner weights
(`the_bump_stops_carry_three_times_the_corner`):

| | rate | front | rear |
|---|---|---|---|
| UAZ-469 | 10 (unchanged) | 1.8 | 2.3 |
| GAZ-66 | 10, now 15 | 2.1, now 3.1 | 3.2, now 4.8 |
| Ural-4320 | 10, now 17 | 1.8, now 3.1 | 2.9, now 4.9 |

**For Cody to decide.** The jeep's is under three as well. It was left
alone: the handoff names the trucks, and the jeep's ride over the course
was set by eye.

## Older tests that changed

- Three asserted the no-choke cold start that step 3b shortened
  (`wear::tests::the_choke_helps...`, `tests::wear::starting_takes_longer...`,
  `tests::trucks::the_trucks_start...`): now 2.1 times and "nearly twice
  as long, under 4 s".
- `tests::wear::a_wall_damages_the_radiator_the_lamps_and_the_engine`
  asked for both lamps broken at 60 km/h. The jeep strikes at 59.4, just
  under `lamp_sure`, where the far lamp is a 59 % chance on seeded dice;
  they fall the other way now that a wheel touching the wall still
  carries. It asks for one at least.
- `access::target::tests::doors_lead_to_their_seats`: the named lines.
