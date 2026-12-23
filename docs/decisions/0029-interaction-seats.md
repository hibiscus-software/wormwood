# 0029 — Interaction and seats: UAZ-469 (handoff V4)

The player uses the jeep with F. Looking at a door, the hood, the
tailgate, the spare wheel or a fuel cap and pressing F opens or closes it;
looking at a door or a seat offers getting in. Seated, the player rides
with the vehicle, looks around, changes between the view from the eyes and
a view round the vehicle (V), moves to another seat and gets out. Where F
could do more than one thing a small panel by the crosshair lists the
choices and the bare wheel picks one. Driving controls are V5 and fitting
parts is V6; both are meant to reuse what is here. Films and stills of
every check are in `docs/screenshots/29/`.

## How it works

The vehicle side knows nothing of the player; the player side knows
vehicles only through what they publish.

1. **Data** (`src/vehicle/definition/access.rs`, the vehicle's `.ron`).
   Four lists: `panels` (what moves), `seats`, `interactions` (what F can
   be pointed at and what it offers there) and `seating` (times, limits,
   cameras). They are checked against the model at load: a name that is
   not a part, clip, socket or collision shape is an error with the file
   and the name in it.
2. **Panels** (`src/vehicle/access/panels.rs`). A panel is a set of parts
   turned together, or a pair of clips (the fuel caps). `Panels` on the
   vehicle holds each one's progress; `fraction()` is the eased share of
   its travel (smoothstep) and is what anything else reads. A press
   reverses a moving panel from where it is. `PanelOpened` and
   `PanelClosed` are sent when one reaches an end, with the speed it
   arrived at as a share of its full-travel speed (not sent under 0.02),
   for V9's sounds.
3. **The sweep.** A panel with a `sweep` shape tests that shape 6 % of its
   travel ahead of where it is, against the player, other vehicles, items
   and the ground (`GameLayer::panel_query_mask`, its own vehicle left
   out). If something is there it turns back once to where it came from
   and stays; it never pushes anything.
4. **Needs.** A panel may need another open or closed before it moves, with
   the words shown when it does not: the tailgate needs the spare wheel
   swung out ("Spare wheel in the way"), the spare wheel will not swing in
   over a lowered tailgate ("Tailgate is down"), the hood and the
   windshield each need the other in its place.
5. **Targets** (`src/vehicle/access/target.rs`). Each interaction has a
   target: one of the model's collision shapes (`Shape`), as it is posed,
   or a sphere on a node (`Sphere`: the fuel caps at 0.10 m, the seats at
   0.30 m). `resolve` takes the view's ray, the reach and what the world
   blocks, and returns the nearest target that has something to offer. A
   shape is the first thing the ray meets. A sphere is grown by the aim
   slack (0.15 m, `interact.ron`) and must be met before whatever blocks
   the ray; a seat's sphere is offered from outside only through one of
   its doors standing at least half open, and not at all when someone
   sits there.
6. **Offers** (`src/player/interact/`). Every source of targets (items on
   the ground, vehicles, later V6's sockets) pushes a `Target` with its
   `Offer`s into the player's `Candidates`; the nearest becomes
   `Interact.target`. An `Offer` is a verb, an optional reason it is
   refused, and an `Arc<dyn Act>` that does it. One offer shows as the old
   prompt; two or more show the selector. The highlight is remembered for
   the target looked at and returns to the top on another.
7. **Seats** (`src/vehicle/access/seats.rs`, `src/player/seat/`).
   `Occupants` on the vehicle says who is in which seat and what they
   weigh. The player's `Seated` carries the vehicle, the seat and a phase
   (opening the door, entering, riding, moving across, leaving, exiting).
   While seated the capsule and its collider are off, and the body's
   transform is the vehicle's times the seat's, with the posed pelvis
   pinned to the socket. It is written in `Update` and again after the
   pose is evaluated (`AnimationStages::Camera`), from the vehicle's
   interpolated transform, so the body, the eyes and the cab move as one
   at any frame rate.
8. **Mass.** `seats::carry` adds each occupant (80 kg, `interact.ron`,
   plus what they carry) at their seat's socket: the vehicle's mass,
   centre of mass and inertia are rebuilt when someone gets in or out.

## The data as built

### Panels

| Panel | Motion | Seconds | Sweep | Needs |
| --- | --- | --- | --- | --- |
| `door_fl`, `door_rl` | part, 0 to −70° | 0.6 | its own shape | |
| `door_fr`, `door_rr` | part, 0 to 70° | 0.6 | its own shape | |
| `hood` | `hood` 0 to 70°, `hood_prop` 0 to 90° | 1.0 | `col_hood` | windshield up, to open |
| `tailgate` | 0 to 90° | 0.7 | `col_tailgate` | spare wheel out, to open |
| `spare_carrier` | 0 to 90° | 1.2 | `col_body_spare` | tailgate up, to close |
| `windshield` | 0 to −114° | 1.5 | `col_body_screen` | hood shut, to fold |
| `fuelcap_l`, `fuelcap_r` | clips `fuelcap_*_open` / `_close` | 1.23 | none | |

Times are a full travel; a panel reversed part-way takes the share it
has to cover. The wreck has the hood (0 to 36°), the tailgate and the
spare wheel, without sweeps.

### Seats

| Seat | Socket | Faces | Ways out, in order (stand point x, z) |
| --- | --- | --- | --- |
| `driver` | `socket_driver` | ahead | `door_fl` (−1.45, 0.30), `door_fr` (1.45, 0.30) |
| `passenger` | `socket_passenger` | ahead | `door_fr`, `door_fl` |
| `rear_left` | `socket_rear_1` | ahead | `door_rl` (−1.45, 1.05), `door_rr` (1.45, 1.05) |
| `rear_middle` | `socket_rear_2` | ahead | `door_rl`, `door_rr` |
| `rear_right` | `socket_rear_3` | ahead | `door_rr`, `door_rl` |
| `fold_left` | `socket_rear_4` | to its right (−90°) | `tailgate` (−0.10, 2.85) |
| `fold_right` | `socket_rear_5` | to its left (90°) | `tailgate` (−0.10, 2.85) |

### Interactions

| Target | Looked at | Offers |
| --- | --- | --- |
| Four doors | the door's shape | Open / Close, Get in (its seat) |
| Hood, tailgate | the shape | Open / Close |
| Spare wheel | `col_body_spare` | Swing out / Swing in |
| Windshield | `col_body_screen`, from outside only | Fold down / Raise |
| Fuel caps | sphere 0.10 m on `socket_fuel_l` / `_r` | Open / Close |
| Seven seats | sphere 0.30 m on the socket | Get in (outside), Move here (seated) |

Items on the ground went onto the same path: `interact.ron` lists what F
offers for an item (`Pick up`) and for a pack.

### Seating

Enter 0.9 s, exit 0.7 s, seat to seat 0.8 s; nobody gets out above
15 km/h (`EngineState.speed`, "Moving too fast"); hold F 0.4 s to get out.

## The selector

`src/ui/hud/selector.rs`, drawn with the HUD. At 1080p:

| | |
| --- | --- |
| Place | its top left corner 30 px right of and 24 px below the aim point |
| Fill | the fill and hairline of every HUD panel (`HudLayout::fill`, `line`; it was opaque until Cody asked for it to match the rest of the HUD, during V5) |
| Width | 132 px at least, as wide as its longest line |
| Line | 26 px high, padding 8 × 5 px, at most 5 lines |
| Highlighted line | `HOT` text with the F keycap (22 px) before it |
| Other lines | `BONE` at 45 %, no keycap |

The wheel moves the highlight one line a notch and stops at the ends; F
does the highlighted line. With one offer there is no panel, only the
prompt as before. A refusal ("Spare wheel in the way") shows in the
prompt's place for 1.5 s.

## Getting in and out

- **In.** From a door: the door opens if it is shut (the player waits for
  it, 3 s at most, then "No room to get in"), then the body is blended
  from where it stands to the seat over 0.9 s. From a seat's sphere
  through an open door the same without the wait. The door is left open.
- **Across.** Seated, looking at a free seat offers "Move here": 0.8 s,
  no door.
- **Out.** Hold F 0.4 s. The seat's doors are tried in order: the door is
  opened if shut; its stand point is tested (ground within reach under
  it, not on a vehicle, slope's normal at least 0.7 up, a standing capsule
  clear). If the door cannot open or the place is taken the next door is
  tried; if none serves, "No room to get out" and the player stays.
- **Removed.** If the vehicle is removed the occupant is put out where
  they are.

## Cameras

- **First person.** The eye is the seated body's posed eyes. Yaw ±150°
  from the way the seat faces, pitch −60° to +70°, the player's own field
  of view (`fov_scale` 1.0).
- **Third person** (V while seated; V on foot does nothing). Orbits a
  point 1.2 m above the vehicle's origin; the wheel sets the distance 3
  to 9 m in 0.5 m steps from 5.5 m, unless the selector is showing; pitch
  −10° to +75°. A sphere of 0.25 m is cast from the pivot and the camera
  comes in to what it meets. The player's head is drawn. After the mouse
  has been still 2 s the camera turns after the vehicle's heading (yaw
  only) over about 0.6 s. Nothing can be pointed at from this view.
- All of these are in the vehicle's `seating` data.

## What changed outside this stage's files

- `Axis::Free(x, y, z)` for a part's axis (`hood_prop` is not on a
  principal axis).
- Vehicles on wheels have `TransformInterpolation`: without it a seated
  view shook against the cab between physics steps at frame rates that
  are not a multiple of 60.
- `CameraMode::ThirdPerson`; the character driver has a fifth clip group,
  seated (`sit_idle`, from Quaternius' `Sitting_Idle_Loop`, listed in
  `assets/animations/CREDITS.md`). It is the placeholder until V12.
- Rear `roll_limit` 0.04 to 0.08 m (0027's follow-up), bump cut unchanged.
- V3's debug-drive keys and V are in the fixed-keys list of
  `src/input/actions.rs`, so nothing can be bound over them. The clutch
  (Left Shift) is left out: it is the sprint key, and listing it would
  forbid that binding.
- Vehicles parked by `WORMWOOD_VEHICLES` have the handbrake on.

## Checks

`cargo test`: 431 pass, 2 ignored (one of them the parking fault below). Every line
here has a film in `docs/screenshots/29/`; the distances and verbs are
from the film logs (`film: interact on <name> at <d> m: <verb>`).

| Check | Film | Result |
| --- | --- | --- |
| Four doors opened and closed twice | `seat_doors`, `_outside` | pass |
| Hood and windshield twice, each refusing the other ("Hood is open", "Windshield is down") | `seat_front`, `_outside` | pass |
| Tailgate refused with the spare in ("Spare wheel in the way"), allowed with it out; spare refused over a lowered tailgate; twice each | `seat_rear`, `_outside` | pass |
| Wreck, both finishes: hood, tailgate, spare wheel twice | `seat_wreck_burnt`, `seat_wreck_rusted` | pass |
| Door opened into the player | `seat_door_into_player`, `_outside` | stops at 44 % and returns shut; opens after a step back |
| Selector on a door (Open, Get in): wheel to the second line, F | `seat_selector` | pass |
| Into each of the seven seats and out | `seat_every_seat`, `seat_cargo_seats`, `_outside` | pass; the middle rear seat by "Move here" (see awkward points) |
| Driver to passenger and back without getting out | `seat_change` | pass, three times |
| Blocked exit: wall along the driver's side | `seat_blocked_exit`, `_outside` | lands at the passenger's door |
| Seated over rough ground at 30 and 144 FPS | `seat_ride`, `seat_ride_144` | steady (below) |
| Third person: orbit, zoom, beside a wall | `seat_third_person` | 3 to 9 m; comes in to 1.1 m on the wall's side |
| Third person on a slope | `seat_third_person_slope` | lowest view all the way round at 5.5 and 9 m: never under the ground |
| Gear screen while seated | `seat_gear_screen` | opens and closes, driver and passenger |
| Fuel caps, near and at the limit of reach | `seat_caps` | found crouched at 0.27 to 0.36 m, standing against the body at 0.29 to 0.40 m, and from stand points out to 3.6 m from the centre line on the left and 3.4 m on the right (logged 2.19 and 2.28 m); nothing a step of 0.2 m further |
| One-wheel bump, rear `roll_limit` 0.08 | test `one_wheel_bump_tilts_the_axle` | pass: front tilt 5.68°, rear 3.99°, body roll 3.17°, rose 39.5 mm, 0.84 g |
| Slalom at 40 km/h, five aboard (400 kg) | test `slaloms_with_five_aboard` | upright; most roll 2.32° (1.55° empty) |

**Steadiness.** Measured on the films at 720p as the frame-to-frame shift
of the sill and dashboard against the picture's edge. At 30 FPS: 0.18 px a
frame on average pulling away, 1.0 at most; braking 0.87 at most. At
144 FPS: 0.09 parked, 0.11 pulling away, 0.49 braking. The slow drift of
5 to 7 px/s is the idle clip's sway.

**Fuel caps at 10 cm.** The eyes cannot be put 10 cm from a cap: crouched
nearer than about 0.3 m they are inside the body's shape. The unit test
`a_fuel_cap_beats_the_surface_it_sits_on` covers 0.10 m, 1.0 m, 1.95 m and
out of reach.

### The seated pose

`sit_idle` with the pelvis on the socket. Stills `seat_<seat>_ahead`,
`_left`, `_right`, `_down`, `_behind` for all seven, and `legs_*` for the
driver. Ahead, to the sides and down every seat gives a sensible view.
Turned the full 150° the view is mostly the occupant's own shoulder.
Nothing in V3's poses was changed. What the driver's stills show:

- **Gear lever.** The right knee and shin are against it. In neutral, 1st
  and 3rd the knob is beside the knee; back in 2nd, 4th and reverse it is
  at or into the knee (`legs_gear_*`, `legs_levers`, `legs_footwell`).
- **Pedals.** The legs do not pass through them: both shins come down
  behind and to the right of the pedal pads (`legs_doorside`).
- **Floor.** The clip's legs are longer than the cab allows: the feet go
  through the floor, and the toes show from below (`legs_under`). The
  seat's hip point is about 0.29 m over the floor.

V12's seated clips need the knees higher and apart and the feet on the
floor; V5's hand on the lever will meet the knee until then.

## Found and not fixed

- **A laden jeep creeps on the handbrake at 25°.** The `park` check with
  the nose up holds empty (0.04 mm). With an 80 kg driver getting into the
  standing jeep it creeps 2 m in 17 s at up to 0.15 m/s; with 400 kg it
  runs away. Empty, the rear wheels stay locked (asked 3395 N each, under
  the handbrake's 0.5 x kerb weight share of 3924 N). Laden, the rear
  tyres carry more (4701 and 4578 N) and grip more (4101 and 4009 N) than
  the handbrake holds, and turn the wheels against it. The handbrake's
  force is set from the kerb mass (`handbrake_g` in `powertrain/mod.rs`
  and `dynamics/step.rs`), not from what the jeep weighs with people in
  it. It is V3's and was left alone; the ignored test
  `parks_on_25_degrees_with_someone_aboard` fails on it.
- **The scripted jeep slides on the meadow.** Placed by
  `WORMWOOD_VEHICLES` with the handbrake on, it slides about 9 m down the
  meadow's 8 to 10° before it stops, every run. The films start after it.

## What was awkward

- The middle rear seat cannot be pointed at from outside: the near seat's
  sphere is in front of it. It is reached with "Move here".
- The windshield folds with the top on, through it. The top is one part
  with the body.
- The wreck's collision shapes do not follow its hood, tailgate or spare
  wheel, so its panels have no sweep and pass through the player.
- Nothing can be pointed at in third person, and the selector shows verbs
  only ("Open", not "Open rear door").
- Avian's `cast_shape` let the orbit camera 0.11 m under the terrain at a
  shallow angle. `over_ground` in `player/seat/orbit.rs` now also walks
  the heightmap from the pivot and keeps the camera its clearance above.
- `PanelOpened.speed` is a share of the panel's own full speed, not m/s.
- Steps 1 to 6 went in as one commit (`bf0e53f`), not six.

## For V5 and V6

- **V5.** The player's seat is `Occupants::seat_of(player)`; write
  `VehicleControls` only while the player's `Seated.phase` is riding. The
  F10 debug drive already works from any seat and should give way to the
  real controls for the driver only. Pedals, lever and wheel are V3's
  posed parts; add them as `interactions` with a `Sphere` on their node
  and they show in the selector with no new code. Hands and feet on them
  need V12's clips (above). Fix the handbrake's force for a laden jeep
  first, or every parked check with a driver fails.
- **V6.** A socket is one more source for `Candidates`: push a `Target`
  with "Fit" / "Remove" offers and an `Act`. The fuel filler is the
  `socket_fuel_*` sphere with the cap's `fraction()` at 1; add "Pour" as a
  second offer there and the selector shows both. Parts taken off need
  their panel removed from `Panels` and their mass from the body, the way
  `seats::carry` adds an occupant's.

## Films

`python tools/vehicles/seat_films.py --blender <blender>` writes the
scripts (`tools/film/scripts/seat_*.film`) and makes
`docs/screenshots/29/` (26 films, 47 stills; about 35 minutes). New film
commands: `wheel`, `hold_interact`, `view`, `seat <name|out>`,
`stand <x> <z>`, `aim <x> <y> <z>` or `aim <part>`, `cab <seat>`,
`wall <x> <z> <yaw> <length> <height>` (a plain wall in the nearest
vehicle's frame), and `--fps` on `tools/film/film.py`. `look` is from the
way the seat faces while seated; in third person a positive pitch looks
up from below.
