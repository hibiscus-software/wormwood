# 0044 — Handling: the jeep spun out too easily (handoff V6b)

Cody's report: "the UAZ469 spins out too easily". Driven on the keys it
is now forgiving on tarmac and dirt, slides and comes back on loose and
wet ground, pushes its nose wide before its tail comes round, and still
spins when it is abused. Nothing is pushed: Cody drives it first.

No films were made. Cody's standing preference is tests in code and a
list to check in the game, so the before and after are the table below
and the tests in `src/vehicle/tests/handling.rs`; that departs from the
handoff, which asked for films of every test.

## Step 0: stamina drained in the driving seat

Cody's guess was that the game took driving for running. It was close:
`Locomotion.sprinting` is written only by `locomotion::drive`
(`src/player/locomotion/mod.rs`), which runs only on foot
(`seat::on_foot`). Sprinting up to the jeep and getting in left it set
for the whole ride, and `vitals::need` read it: stamina drained and
energy and water went at the sprinting rate. The jeep's speed was never
the cause (the seated body is disabled and has no velocity) and neither
was the sprint key (the actions clear it while driving).

Fixed at the source, commit `a3dced6`: `vitals::doing` treats a body
that is carried (`Seated`) as at rest whatever its locomotion state
says, and `seat::board` clears the sprint. Footsteps and breath come
from the animation's footfalls and the seated pose, not from speed, and
needed nothing. Test `a_carried_body_is_at_rest`: five minutes at
80 km/h with a stale sprint loses no stamina, costs what standing still
costs, refills as standing still does, and sprints again once out.

## How it was measured

`src/vehicle/tests/handling.rs` drives the jeep headless on a flat plain
of one surface with one 80 kg driver, by the keys where the test is about
the keys and by a scripted driver on the circles, and logs every step:
per wheel load, slip angle, slip ratio, side and forward force; for the
body speed, yaw rate, side-slip and lateral g. `measure` (ignored; run
with `cargo test vehicle::tests::handling::measure -- --ignored
--nocapture`) prints the table, and writes each run as CSV where
`WORMWOOD_HANDLING_LOG` names a folder. A spin is a side-slip beyond 45
degrees. "Settled" is the time from letting go to straight again.

Three things about the rig:

- The plain is a 1 km slab. On the 8 km cuboid the other vehicle tests
  stand on, Avian's shape casts are centimetres noisy, wheel loads jump
  between 0 and 20 kN and the jeep spins for no reason of its own.
- The handoff gives the key limit as 0.8 g; the repository has had
  `limit_g: 0.6` since V5 (0030). The tests use the data.
- Mud holds 38 km/h at the most in third, so the mud flick is at 35.

The "before" column is the finished rig with the old values put back
(both axles 1.0, no cap on spin, no grip limit on the keys, no slide
following), so both columns are measured the same way.

## The cause

On dry tarmac it did not spin on the keys at all: flicks at 60 km/h
settled in 0.5 s with no swing back, lift-off and braking in a turn
tightened or held the line, the lane change was clean to 70. But the
balance was neutral to tail-first with the rear wheels driving: on the
40 m circle the rear was at 1.16 of its peak's slip angle with the front
at 0.70.

It spun on gravel, grass, wet grass and mud, with the rear wheels
driving, turning on the throttle (never in four-wheel drive):

1. Balance. Both axles had the same tyre, and the rear also drives, so
   on the limit the rear let go first.
2. The friction circle. An open differential spins the unloaded inner
   rear wheel (slip ratio 1.3 on gravel, 6 to 21 on grass), and a wheel
   spinning that far had no side grip left at all: the whole rear axle
   went wherever it was pushed. Power on in second on dry grass:
   140 degrees.
3. The keys. A held key asked for 0.6 g whatever the ground: more than
   gravel (0.56), grass (0.43), wet grass (0.37) or mud (0.19) can give,
   so both axles went past their peaks (about 10.5 degrees on gravel)
   and stayed there. And a released wheel came back to the middle of
   the body in 0.3 s, so in a slide the front wheels pointed 12 to 23
   degrees away from where the jeep was going and kept feeding the yaw.
   Key turn at 30 km/h: 80 degrees on gravel, 91 on dry grass, 112 on
   wet grass.

Not the cause, and left alone: breakaway (the fall after the peak),
tyre lag and yaw inertia. The flicks show no oscillation (no swing back,
settled in half a second), which is what those three would show up as.
Brake bias was not to be changed and the numbers do not ask for it.

## What was changed, in order

Every number is in `assets/data/vehicles/uaz469.ron`.

1. **The rear has more side grip than the front.** `axles[].
   side_stiffness` and `side_peak`, multiples of the ground's side grip
   (`Axle::grip`): front 1.0 and 1.0, rear 1.08 and 1.12. With 1.08 and
   1.08 the gravel key turn stopped spinning (80 to 5.5 degrees) and the
   20 m circle went front first; the 40 m circle with the rear wheels
   driving stayed a tie until the peak went to 1.12. Grass and wet grass
   still spun (92 and 95 degrees), which is what the next two are for.
2. **The keys ask for what the ground can give** (the handoff's fix 6).
   `controls.steering.limit_grip: 0.68`: a held key asks for no more
   than 0.68 of the side grip of the ground the front tyres stand on,
   which is 85% of the 0.8 of it the jeep corners at; `limit_g: 0.6`
   still rules on tarmac. With no key held the wheel comes back to the
   way the jeep is going, not to the middle of the body: once the rear
   tyres slip more than `slide_from: 0.7` of their peak's slip angle the
   wheel turns into the slide by `slide_follow: 1.0` of what is beyond
   that, at the centring rate. After this the key turns at 30 km/h were
   2.5 to 2.8 degrees on every loose surface.
3. **A spinning wheel keeps some side grip** (the handoff's fix 4).
   `tyres.spin_counts: 2.5`: against the side grip a forward slip counts
   for no more than 2.5 times the slip of its peak
   (`dynamics::tyre::combined`); the forward force is untouched. Power
   on in second with the rear wheels driving went from a spin to 4 to 5
   degrees of side-slip on dry and wet grass, and pulling away in a turn
   from 15 km/h on wet grass from 84 degrees to 4. Tried: 1.5 (nothing
   spins the jeep at all), 3 and 4 (the 40 m circle goes back to a tie);
   2.5 keeps the handbrake able to spin it on grass.
4. **Steering help**, a setting (below).

Not applied, because the numbers did not call for them: a softer
breakaway, tyre lag, a larger yaw inertia, an engine braking cap. Centre
of mass, mass, gear ratios, brake bias and suspension are untouched.

Two choices that differ from the handoff's wording:

- The released wheel follows the rear axle's direction of travel, not
  the front's. A front wheel aligned with its own travel is a fixed
  point: at low speed it would never come back to the middle. The rear
  axle's slip is the slide itself, and the dead zone (`slide_from`)
  keeps ordinary cornering out of it.
- With the pedal flat the front wheels lock (there is no ABS) and the
  line opens to about a fifth of its curvature instead of tightening;
  before, it went straight on and a little the other way. By the keys,
  where the foot comes off to let the jeep steer (0030), the line
  tightens: 117 degrees turned from 60 km/h, no spin.

## The setting

Settings, Controls, Assists, "Steering help", on by default
(`Settings.controls.steering_help`). In a slide (rear tyres past
`help_from: 1.0` of their peak's slip angle) a steering key held into
the turn turns the wheel no further in and `help_lock: 0.5` of the
slide's angle the other way; a key held against the slide may go as far
as the slide does, past the key limit. It does nothing while the rear
grips, so every dry tarmac figure is the same with it on or off, and all
the targets are tested with it off. What it is for shows on wet grass:
two seconds of handbrake and a steering key at 40 km/h spin the jeep
without it and are a 23 degree slide with it.

## Before and after

Steering help off unless a row says so, one driver, flat ground.

| Steady circle | before: most held | before: which end first (slip as a share of the peak's angle, front / rear) | after: most held | after: which end first |
| --- | --- | --- | --- | --- |
| 20 m, tarmac, 2WD | 0.74 g at 41 km/h | rear (0.88 / 0.94) | 0.74 g at 42 km/h | front (0.87 / 0.77) |
| 20 m, tarmac, 4WD | 0.72 g at 44 km/h | front (0.92 / 0.73) | 0.73 g at 44 km/h | front (0.92 / 0.64) |
| 40 m, tarmac, 2WD | 0.75 g at 56 km/h | rear (0.70 / 1.16) | 0.75 g at 58 km/h | front (0.80 / 0.77) |
| 40 m, tarmac, 4WD | 0.72 g at 61 km/h | front (1.10 / 0.73) | 0.72 g at 61 km/h | front (1.06 / 0.64) |
| Circle, gravel, 20 m, 2WD | 0.56 g at 36 km/h | front (1.11 / 0.93) | 0.56 g at 36 km/h | front (1.32 / 0.80) |
| Circle, dry grass, 20 m, 2WD | 0.43 g at 31 km/h | rear (1.04 / 1.20) | 0.43 g at 33 km/h | front (1.02 / 0.87) |
| Circle, wet grass, 20 m, 2WD | 0.37 g at 26 km/h | rear (1.19 / 1.51) | 0.37 g at 30 km/h | front (1.02 / 0.88) |
| Circle, mud, 20 m, 2WD | 0.18 g at 22 km/h | front (0.65 / 0.60) | 0.19 g at 22 km/h | front (0.67 / 0.54) |

| Test | before: peak yaw, peak side-slip, settled, swings | before: spun | after: peak yaw, peak side-slip, settled, swings | after: spun | after: more |
| --- | --- | --- | --- | --- | --- |
| Key flick, tarmac, 60 km/h, 0.5 s | 15 deg/s, 2.1 deg, 0.5 s, 0 | no | 15 deg/s, 1.9 deg, 0.4 s, 0 | no | ends at 60 km/h |
| Key flick, tarmac, 60 km/h, 1.0 s | 19 deg/s, 2.8 deg, 0.5 s, 0 | no | 17 deg/s, 2.4 deg, 0.4 s, 0 | no | ends at 60 km/h |
| Key flick, tarmac, 60 km/h, 2.0 s | 19 deg/s, 2.7 deg, 0.5 s, 0 | no | 17 deg/s, 2.2 deg, 0.4 s, 0 | no | ends at 60 km/h |
| Lift-off, 20 m, 90% | 36 deg/s, 2.2 deg, never, 0 | no | 37 deg/s, 2.4 deg, never, 0 | no | from 0.64 g at 41 km/h in 3; 5.6 m inside, 0.4 m outside; inner rear slip 0.04 |
| Power on, second, 20 m, 70%, 2WD | 35 deg/s, 2.8 deg, never, 0 | no | 34 deg/s, 2.2 deg, never, 0 | no | from 0.50 g at 36 km/h in 2; 0.0 m inside, 6.1 m outside; inner rear slip 0.15 |
| Power on, second, 20 m, 70%, 4WD | 33 deg/s, 2.7 deg, never, 0 | no | 32 deg/s, 2.1 deg, never, 0 | no | from 0.50 g at 36 km/h in 2; 0.0 m inside, 7.0 m outside; inner rear slip 0.06 |
| Brake in a turn, 60 km/h, pedal flat | 9 deg/s, 1.5 deg, 0.8 s, 1 | no | 8 deg/s, 1.2 deg, 0.1 s, 0 | no | line's curvature 19% to 100% of what it was; stopped in 2.6 s |
| Brake in a turn, 60 km/h, by the keys | 40 deg/s, 14.6 deg, never, 0 | no | 48 deg/s, 15.1 deg, never, 0 | no | turned 117 deg; stopped in 4.0 s |
| Key turn, tarmac, 20 km/h, 3 s, 2WD | 49 deg/s, 5.5 deg, 0.8 s, 0 | no | 47 deg/s, 5.7 deg, 0.6 s, 0 | no | inner rear slip 0.96; ends at 60 km/h |
| Key turn, tarmac, 20 km/h, 3 s, 4WD | 45 deg/s, 4.9 deg, 0.5 s, 0 | no | 44 deg/s, 5.0 deg, 0.5 s, 0 | no | inner rear slip 0.08; ends at 62 km/h |
| Key turn, tarmac, 30 km/h, 3 s, 2WD | 33 deg/s, 1.7 deg, 0.5 s, 0 | no | 32 deg/s, 1.7 deg, 0.4 s, 0 | no | inner rear slip 0.09; ends at 64 km/h |
| Key turn, tarmac, 30 km/h, 3 s, 4WD | 34 deg/s, 1.8 deg, 0.5 s, 0 | no | 33 deg/s, 1.8 deg, 0.4 s, 0 | no | inner rear slip 0.05; ends at 64 km/h |
| Key turn, tarmac, 50 km/h, 3 s, 2WD | 20 deg/s, 2.4 deg, 0.4 s, 0 | no | 19 deg/s, 2.0 deg, 0.4 s, 0 | no | inner rear slip 0.05; ends at 67 km/h |
| Key turn, tarmac, 50 km/h, 3 s, 4WD | 21 deg/s, 2.4 deg, 0.4 s, 0 | no | 20 deg/s, 2.0 deg, 0.4 s, 0 | no | inner rear slip 0.03; ends at 67 km/h |
| Lane change, 50 km/h | 18 deg/s, 1.8 deg, 2.8 s, 1 | no | 17 deg/s, 1.5 deg, 2.7 s, 1 | no | completed; 0.7 m past the line, ends 0.0 m off it |
| Lane change, 60 km/h | 16 deg/s, 2.3 deg, 3.4 s, 1 | no | 15 deg/s, 2.0 deg, 3.6 s, 1 | no | completed; 1.1 m past the line, ends 0.0 m off it |
| Lane change, 70 km/h | 13 deg/s, 2.3 deg, 3.9 s, 1 | no | 12 deg/s, 2.0 deg, 4.1 s, 1 | no | completed; 1.3 m past the line, ends 0.1 m off it |
| Full lock and throttle, tarmac, 60 km/h, Second, 5 s | 49 deg/s, 17.6 deg, 1.2 s, 0 | no | 47 deg/s, 8.0 deg, 1.3 s, 0 | no | ends at 28 km/h |
| Full lock and throttle, gravel, 50 km/h, Second, 5 s | 45 deg/s, 15.5 deg, 1.4 s, 0 | no | 44 deg/s, 10.1 deg, 1.4 s, 0 | no | ends at 21 km/h |
| Full lock and throttle, wet grass, 40 km/h, Second, 5 s | 31 deg/s, 34.5 deg, 3.0 s, 0 | no | 29 deg/s, 8.1 deg, 1.5 s, 0 | no | ends at 10 km/h |
| Full lock and throttle, tarmac, 15 km/h, First, 5 s | 63 deg/s, 8.0 deg, 1.2 s, 0 | no | 62 deg/s, 8.2 deg, 1.3 s, 0 | no | ends at 12 km/h |
| Full lock and throttle, gravel, 15 km/h, First, 5 s | 64 deg/s, 4.5 deg, 1.8 s, 0 | no | 53 deg/s, 4.5 deg, 1.6 s, 0 | no | ends at 8 km/h |
| Full lock and throttle, dry grass, 15 km/h, First, 5 s | 37 deg/s, 12.6 deg, 1.6 s, 0 | no | 36 deg/s, 12.7 deg, 1.6 s, 0 | no | ends at 4 km/h |
| Full lock and throttle, wet grass, 15 km/h, First, 5 s | 34 deg/s, 12.3 deg, 2.3 s, 0 | no | 34 deg/s, 12.4 deg, 2.3 s, 0 | no | ends at 4 km/h |
| Full lock and throttle, mud, 15 km/h, First, 5 s | 32 deg/s, 5.7 deg, 1.9 s, 0 | no | 30 deg/s, 6.6 deg, 2.0 s, 0 | no | ends at -0 km/h |
| Handbrake turn, tarmac, 60 km/h, 1.0 s | 84 deg/s, 173.5 deg, 2.4 s, 0 | SPUN | 35 deg/s, 5.4 deg, 0.7 s, 0 | no | ends at 60 km/h |
| Handbrake turn, tarmac, 60 km/h, 2.0 s | 89 deg/s, 176.0 deg, 3.7 s, 2 | SPUN | 35 deg/s, 5.4 deg, 0.6 s, 0 | no | ends at 60 km/h |
| Handbrake turn, gravel, 50 km/h, 1.0 s | 81 deg/s, 146.7 deg, 4.6 s, 0 | SPUN | 36 deg/s, 10.7 deg, 0.9 s, 0 | no | ends at 50 km/h |
| Handbrake turn, dry grass, 50 km/h, 1.0 s | 82 deg/s, 172.4 deg, 3.4 s, 0 | SPUN | 27 deg/s, 9.5 deg, 1.0 s, 0 | no | ends at 50 km/h |
| Handbrake turn, wet grass, 40 km/h, 0.5 s | 27 deg/s, 8.9 deg, 2.9 s, 0 | no | 11 deg/s, 3.5 deg, 0.9 s, 0 | no | ends at 40 km/h |
| Handbrake turn, wet grass, 40 km/h, 1.0 s | 78 deg/s, 156.7 deg, never, 0 | SPUN | 25 deg/s, 9.7 deg, 1.1 s, 0 | no | ends at 40 km/h |
| Handbrake turn, wet grass, 40 km/h, 2.0 s | 72 deg/s, 150.9 deg, 6.5 s, 0 | SPUN | 51 deg/s, 49.5 deg, 2.7 s, 0 | SPUN | ends at 33 km/h |
| Handbrake turn, gravel, 50 km/h, 3.0 s | 85 deg/s, 162.9 deg, 4.0 s, 2 | SPUN | 49 deg/s, 33.6 deg, 2.5 s, 0 | no | ends at 50 km/h |
| Handbrake turn, dry grass, 50 km/h, 3.0 s | 80 deg/s, 164.1 deg, 4.6 s, 2 | SPUN | 56 deg/s, 114.9 deg, 4.8 s, 2 | SPUN | ends at 36 km/h |
| Handbrake turn, wet grass, 40 km/h, 3.0 s | 72 deg/s, 154.6 deg, 5.6 s, 0 | SPUN | 51 deg/s, 73.7 deg, 4.5 s, 0 | SPUN | ends at 31 km/h |
| Handbrake turn, mud, 35 km/h, 1.0 s | 51 deg/s, 61.6 deg, 2.1 s, 0 | SPUN | 20 deg/s, 7.3 deg, 0.9 s, 0 | no | ends at 30 km/h |
| Key flick, gravel, 50 km/h, 1.0 s | 19 deg/s, 4.7 deg, 1.0 s, 0 | no | 13 deg/s, 3.1 deg, 0.6 s, 0 | no | ends at 50 km/h |
| Key turn, gravel, 15 km/h, 3 s, 2WD | 60 deg/s, 8.3 deg, 2.3 s, 0 | no | 39 deg/s, 4.7 deg, 0.9 s, 0 | no | inner rear slip 1.17; ends at 55 km/h |
| Key turn, gravel, 30 km/h, 3 s, 2WD | 77 deg/s, 80.4 deg, 5.0 s, 0 | SPUN | 23 deg/s, 2.8 deg, 0.5 s, 0 | no | inner rear slip 0.12; ends at 60 km/h |
| Key turn, gravel, 30 km/h, 3 s, 4WD | 31 deg/s, 4.4 deg, 0.8 s, 0 | no | 23 deg/s, 2.9 deg, 0.5 s, 0 | no | inner rear slip 0.06; ends at 61 km/h |
| Power on, gravel, second, 20 m, 70%, 2WD | 39 deg/s, 17.8 deg, never, 0 | no | 30 deg/s, 6.2 deg, never, 0 | no | from 0.37 g at 31 km/h in 2; 0.0 m inside, 5.6 m outside; inner rear slip 0.37 |
| Power on, gravel, second, 20 m, 70%, 4WD | 26 deg/s, 5.8 deg, never, 0 | no | 26 deg/s, 5.2 deg, never, 0 | no | from 0.37 g at 31 km/h in 2; 0.0 m inside, 10.3 m outside; inner rear slip 0.09 |
| Key flick, dry grass, 50 km/h, 1.0 s | 17 deg/s, 4.9 deg, 1.1 s, 0 | no | 10 deg/s, 2.6 deg, 0.6 s, 0 | no | ends at 50 km/h |
| Key turn, dry grass, 15 km/h, 3 s, 2WD | 84 deg/s, 75.9 deg, 5.1 s, 0 | SPUN | 36 deg/s, 4.5 deg, 1.1 s, 0 | no | inner rear slip 2.21; ends at 48 km/h |
| Key turn, dry grass, 30 km/h, 3 s, 2WD | 76 deg/s, 90.7 deg, 5.1 s, 0 | SPUN | 17 deg/s, 2.5 deg, 0.5 s, 0 | no | inner rear slip 0.11; ends at 54 km/h |
| Key turn, dry grass, 30 km/h, 3 s, 4WD | 31 deg/s, 4.5 deg, 0.9 s, 0 | no | 18 deg/s, 2.6 deg, 0.5 s, 0 | no | inner rear slip 0.05; ends at 55 km/h |
| Power on, dry grass, second, 20 m, 70%, 2WD | 88 deg/s, 140.2 deg, 3.9 s, 0 | SPUN | 29 deg/s, 4.7 deg, never, 0 | no | from 0.29 g at 28 km/h in 2; 2.0 m inside, 0.6 m outside; inner rear slip 1.07 |
| Power on, dry grass, second, 20 m, 70%, 4WD | 23 deg/s, 4.9 deg, never, 0 | no | 23 deg/s, 4.4 deg, never, 0 | no | from 0.29 g at 28 km/h in 2; 0.0 m inside, 10.2 m outside; inner rear slip 0.10 |
| Key flick, wet grass, 40 km/h, 1.0 s | 22 deg/s, 5.7 deg, 1.2 s, 0 | no | 10 deg/s, 2.5 deg, 0.6 s, 0 | no | ends at 40 km/h |
| Key turn, wet grass, 15 km/h, 3 s, 2WD | 79 deg/s, 84.0 deg, never, 0 | SPUN | 33 deg/s, 4.0 deg, 1.2 s, 0 | no | inner rear slip 2.77; ends at 44 km/h |
| Key turn, wet grass, 30 km/h, 3 s, 2WD | 68 deg/s, 111.8 deg, 5.4 s, 0 | SPUN | 14 deg/s, 2.6 deg, 0.5 s, 0 | no | inner rear slip 0.12; ends at 53 km/h |
| Key turn, wet grass, 30 km/h, 3 s, 4WD | 30 deg/s, 5.0 deg, 1.0 s, 0 | no | 15 deg/s, 2.7 deg, 0.5 s, 0 | no | inner rear slip 0.05; ends at 53 km/h |
| Power on, wet grass, second, 20 m, 70%, 2WD | 90 deg/s, 153.8 deg, never, 0 | SPUN | 27 deg/s, 4.7 deg, never, 0 | no | from 0.25 g at 25 km/h in 2; 2.8 m inside, 0.4 m outside; inner rear slip 1.43 |
| Power on, wet grass, second, 20 m, 70%, 4WD | 21 deg/s, 5.0 deg, never, 0 | no | 21 deg/s, 4.6 deg, never, 0 | no | from 0.24 g at 25 km/h in 2; 0.0 m inside, 10.3 m outside; inner rear slip 0.10 |
| Key flick, mud, 35 km/h, 1.0 s | 22 deg/s, 6.6 deg, 1.7 s, 0 | no | 9 deg/s, 2.2 deg, 0.5 s, 0 | no | ends at 34 km/h |
| Key turn, mud, 15 km/h, 3 s, 2WD | 28 deg/s, 2.9 deg, 2.7 s, 0 | no | 29 deg/s, 3.0 deg, 1.9 s, 0 | no | inner rear slip 2.43; ends at 23 km/h |
| Key turn, mud, 30 km/h, 3 s, 2WD | 49 deg/s, 65.9 deg, 3.0 s, 0 | SPUN | 15 deg/s, 5.3 deg, 1.4 s, 0 | no | inner rear slip 1.07; ends at 38 km/h |
| Key turn, mud, 30 km/h, 3 s, 4WD | 26 deg/s, 5.1 deg, 1.1 s, 0 | no | 12 deg/s, 2.5 deg, 0.5 s, 0 | no | inner rear slip 0.05; ends at 39 km/h |
| Power on, mud, second, 20 m, 70%, 2WD | 15 deg/s, 3.1 deg, never, 0 | no | 18 deg/s, 1.0 deg, never, 0 | no | from 0.11 g at 18 km/h in 2; 1.7 m inside, 0.3 m outside; inner rear slip 2.95 |
| Power on, mud, second, 20 m, 70%, 4WD | 18 deg/s, 3.4 deg, never, 0 | no | 18 deg/s, 3.0 deg, never, 0 | no | from 0.12 g at 18 km/h in 2; 0.0 m inside, 3.7 m outside; inner rear slip 0.07 |

| With the steering help | off: peak yaw, peak side-slip, settled, swings | off: spun | on: peak yaw, peak side-slip, settled, swings | on: spun |
| --- | --- | --- | --- | --- |
| Handbrake turn, tarmac, 60 km/h, 1.0 s | 35 deg/s, 5.4 deg, 0.7 s, 0 | no | 35 deg/s, 5.7 deg, 0.6 s, 0 | no |
| Handbrake turn, tarmac, 60 km/h, 2.0 s | 35 deg/s, 5.4 deg, 0.6 s, 0 | no | 35 deg/s, 5.7 deg, 0.6 s, 0 | no |
| Handbrake turn, gravel, 50 km/h, 1.0 s | 36 deg/s, 10.7 deg, 0.9 s, 0 | no | 36 deg/s, 10.7 deg, 0.9 s, 0 | no |
| Handbrake turn, dry grass, 50 km/h, 1.0 s | 27 deg/s, 9.5 deg, 1.0 s, 0 | no | 27 deg/s, 9.5 deg, 1.0 s, 0 | no |
| Handbrake turn, wet grass, 40 km/h, 0.5 s | 11 deg/s, 3.5 deg, 0.9 s, 0 | no | 11 deg/s, 3.5 deg, 0.9 s, 0 | no |
| Handbrake turn, wet grass, 40 km/h, 1.0 s | 25 deg/s, 9.7 deg, 1.1 s, 0 | no | 25 deg/s, 9.7 deg, 1.1 s, 0 | no |
| Handbrake turn, wet grass, 40 km/h, 2.0 s | 51 deg/s, 49.5 deg, 2.7 s, 0 | SPUN | 32 deg/s, 23.4 deg, 1.9 s, 1 | no |
| Handbrake turn, gravel, 50 km/h, 3.0 s | 49 deg/s, 33.6 deg, 2.5 s, 0 | no | 39 deg/s, 12.1 deg, 0.7 s, 0 | no |
| Handbrake turn, dry grass, 50 km/h, 3.0 s | 56 deg/s, 114.9 deg, 4.8 s, 2 | SPUN | 58 deg/s, 89.5 deg, 3.2 s, 1 | SPUN |
| Handbrake turn, wet grass, 40 km/h, 3.0 s | 51 deg/s, 73.7 deg, 4.5 s, 0 | SPUN | 37 deg/s, 32.0 deg, 2.8 s, 1 | no |
| Handbrake turn, mud, 35 km/h, 1.0 s | 20 deg/s, 7.3 deg, 0.9 s, 0 | no | 20 deg/s, 7.3 deg, 0.9 s, 0 | no |
| Key flick, gravel, 50 km/h, 1.0 s | 13 deg/s, 3.1 deg, 0.6 s, 0 | no | 13 deg/s, 3.1 deg, 0.6 s, 0 | no |
| Key turn, gravel, 30 km/h, 3 s, 2WD | 23 deg/s, 2.8 deg, 0.5 s, 0 | no | 23 deg/s, 2.8 deg, 0.5 s, 0 | no |
| Key flick, dry grass, 50 km/h, 1.0 s | 10 deg/s, 2.6 deg, 0.6 s, 0 | no | 10 deg/s, 2.6 deg, 0.6 s, 0 | no |
| Key turn, dry grass, 30 km/h, 3 s, 2WD | 17 deg/s, 2.5 deg, 0.5 s, 0 | no | 17 deg/s, 2.5 deg, 0.5 s, 0 | no |
| Key flick, wet grass, 40 km/h, 1.0 s | 10 deg/s, 2.5 deg, 0.6 s, 0 | no | 10 deg/s, 2.5 deg, 0.6 s, 0 | no |
| Key turn, wet grass, 30 km/h, 3 s, 2WD | 14 deg/s, 2.6 deg, 0.5 s, 0 | no | 14 deg/s, 2.6 deg, 0.5 s, 0 | no |
| Key flick, mud, 35 km/h, 1.0 s | 9 deg/s, 2.2 deg, 0.5 s, 0 | no | 9 deg/s, 2.2 deg, 0.5 s, 0 | no |
| Key turn, mud, 30 km/h, 3 s, 2WD | 15 deg/s, 5.3 deg, 1.4 s, 0 | no | 15 deg/s, 5.3 deg, 1.4 s, 0 | no |

Against the targets, help off: the front lets go first on both circles
in both drives and the limit is 0.72 to 0.75 g; the 1.0 s flick at
60 km/h settles in 0.4 s with no swing back; lift-off, braking in a turn
and power in second do not spin it in either drive; the lane change is
clean at 50, 60 and 70. On gravel and dry grass the flick at 50 slides
and recovers. Wet grass and mud no longer spin on power with the rear
wheels driving either (the handoff allowed that they might). Abuse still
spins it: three seconds of handbrake and a steering key on grass.

The tests that hold this: `the_nose_pushes_wide_first_on_tarmac`,
`a_key_flick_at_60_settles`,
`lifting_braking_and_power_in_a_turn_do_not_spin_it`,
`a_lane_change_at_60_is_clean`, `loose_ground_slides_and_recovers`,
`the_help_recovers_a_flick_on_wet_grass_and_mud`,
`abuse_still_spins_it_and_the_help_catches_a_slide`.

One thing got tamer than it may need to be: a handbrake turn on dry
tarmac at 60 km/h used to spin the jeep in a second and is now a 5
degree slide. `spin_counts` is the number to raise if that should come
back; 4 brings it part of the way at the cost of the 40 m circle.

## After the handoff: turning at speed

Cody, 2026-12-25: "Turning is too hard and not quick enough when going
straight very fast."

Measured on dry tarmac with a steering key held for two seconds: the key
asked for 0.6 g and the jeep gave 0.52 g at 40 km/h, 0.46 at 60, 0.39 at
80 and 0.35 at 90, with the front tyres at 0.42 to 0.65 of their peak.
The key's lock was worked out as if the jeep went where its front wheels
point. It does not: it pushes wide by about 1.5 degrees at the road
wheels for each g, and at speed that is most of the lock (at 90 km/h the
lock for 0.6 g is 1.3 degrees).

`controls.steering.understeer: 1.5` (degrees for each g) is now added to
the key's lock (`hands::steer_limit`). Nothing else changed.

| Key held 2 s, tarmac | before: lateral g, turning | after: lateral g, turning | after: front tyres, of their peak |
| --- | --- | --- | --- |
| 40 km/h | 0.52 g, 26.1 deg/s | 0.59 g, 29.6 deg/s | 0.76 |
| 60 km/h | 0.46 g, 15.5 deg/s | 0.58 g, 19.2 deg/s | 0.71 |
| 80 km/h | 0.39 g, 9.8 deg/s | 0.57 g, 14.1 deg/s | 0.70 |
| 90 km/h | 0.35 g, 7.8 deg/s | 0.57 g, 12.8 deg/s | 0.70 |

How soon the jeep answers did not change: it reaches 63% of its turning
rate about 0.27 s after the key goes down, and that is the body and the
tyres, not the wheel's rate. Doubling the steering's rate at speed
(`slow_speed` 22.2 for 11.1) made it 0.25 s, so it was left alone. What
is quicker is how far it turns: 23 degrees in two seconds at 90 km/h
where it was 14.

All seven tests above still pass; nothing spins that did not. The key
flick at 60 km/h now peaks at 22 deg/s (was 17) with 3.1 degrees of
side-slip and settles in 0.4 s; the lane changes are as they were. Test:
`a_held_key_turns_it_at_speed`.

To check in the game: at 80 to 100 km/h on the road, hold A or D. It
should turn clearly harder than before and still come straight when the
key is let go.

## The earlier checks

All of V2's and V3's still pass. What they are judged by moved by less
than 2%: braking distances (21.6 m from 60 on dry tarmac, the same to
the centimetre), top speed, acceleration (0 to 60 in 12.3 s), the
circle's limit, the climbs, the kerb, the descent, the side slope and
parking. Moved by more than 3%:

| Figure | before | after |
| --- | --- | --- |
| Slalom at 60 km/h, most lateral g | 0.70 | 0.61 |
| Slalom at 40 km/h, most lateral g | 0.27 | 0.26 |
| Slalom at 40 km/h with five aboard, most lateral g | 0.25 | 0.22 |
| Circle (rear wheels driving), most slip ratio | 0.86 | 1.06 |
| Braking and steering by the keys (0030): most yaw rate | 0.38 rad/s | 0.61 rad/s |
| the same: the brake foot comes off to | 0.39 | 0.20 |
| Braking from 60 on soaked tarmac, peak g (the distance is the same) | 0.72 | 0.59 |
| Braking from 60 on grass, peak g, dry and soaked | 0.49, 0.42 | 0.51, 0.44 |
| A corner without its wheel: load on the drum | 3,517 N | 3,254 N |
| Side slope: least load on an uphill wheel | 962 N | 1,020 N |
| Side slope: most steering used | 0.09 | 0.11 |
| One-wheel bump at 20 km/h: peak upward g | 0.83 | 0.87 |
| Braking from 60 on dry tarmac at 144 frames a second: peak g (the distance moved 0.2%) | 0.76 | 0.90 |

The rest of what moved by more than 3% are momentary peaks that the
checks record but are not judged by: the highest slip ratio of a wheel
while accelerating or climbing (0.6 to 1.3 either way), fractions of a
millimetre a second while parked, hundredths of a degree of yaw while
braking straight.

## After the handoff: hills

Cody's report (2026-12-25): "I can't seem to drive up hills or turn to
the left up a hill". Measured on the keys, first gear, the throttle key
held for ten seconds from a standstill on a tilted plain
(`loose_hills_want_the_front_axle`):

| Ground, slope | Rear wheels driving | Front axle in |
| --- | --- | --- |
| Gravel, 10 degrees | 39.9 m | 53.3 m |
| Gravel, 15 degrees | 3.4 m | 38.4 m |
| Dry grass, 10 degrees | 0.1 m | 49.9 m |
| Dry grass, 15 degrees | slides back 15 m | 27.7 m |
| Wet grass, 10 degrees | 0 m | 48.3 m |
| Wet grass, 15 degrees | slides back 27 m | 21.1 m |
| Tarmac, 15 degrees | 31 m | |

So nothing is broken, and nothing was changed: a key is the whole
throttle, the rear wheels spin away their grip (slip ratio 16) and the
jeep stands or slides back, which is what the V6 grass hill check
records for rear drive. With the front axle in (G) the same key climbs
15 degrees of gravel and grass; 20 degrees of gravel goes at a crawl,
20 degrees of grass does not. Left and right are the same to within a
metre in every case measured; a steering key held on a slope turns the
jeep across it and down, either way.

Two things were tried and taken out again. A foot on the throttle key
that eases when a wheel spins (as the brake key's does when one locks):
by slip ratio it lifted at every pull-away, by slip speed it lugged the
engine under the automatic clutch, and both climbed less than no help
at all. It wants the clutch helper's take-up worked together with it,
which is its own piece of work. And one thing to know: the gearbox
takes first only below 1.7 m/s, so a jeep that has started to roll
back has to be braked to a stop before first goes in again; with the
key held meanwhile the engine only revs.

Open, for Cody: whether the jeep should start with the front axle in,
whether the HUD should say "front axle" when the rear wheels spin on a
slope, or whether the throttle key should get the easing foot done
properly.

## For Cody to check in the game

- Dry tarmac at 40 to 70 km/h: tap and hold A and D, lane changes. It
  should lean, push a little wide and come straight by itself.
- Gravel road and a field, rear wheels driving: turn while holding W
  from a walking pace and from 30 km/h. The tail may step out; it should
  come back when the key is let go.
- Wet grass (F4 for rain): the same, then with G (front axle) in.
- Handbrake (Space) and a steering key at 40 to 50 km/h on grass: it
  should still come round.
- Settings, Controls, Assists, Steering help off and on, on wet grass.
- Sprint to the jeep, get in, drive: the stamina bar should refill.
