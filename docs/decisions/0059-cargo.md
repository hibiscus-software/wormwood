# 0059 — Cargo storage (handoff V8)

Each vehicle has a cargo grid, opened at the tailgate and worked on the
Gear screen, and three places for its tools. What is in them weighs on
the body. Wrecks have the same grid and start empty.

**Not seen.** Nothing of this was looked at in the game: tests and
figures only, as Cody asked. 24 new tests; the whole suite is 1074
passing, 6 ignored, none failing. One existing test was touched (see
"Awkward", 1). What only an eye can judge is the list at the end.

## Step 0 (commit `d9981a3`)

- The Ural's fog lamps are `Lights`: they glow and beam with the
  headlamps (`Cab::light_the_rest`).
- Rain no longer falls through glass: every pane has a cover mesh of
  its own four corners that the rain's occlusion sees
  (`vehicle::effects::panes`), carried by the pane's node, so a door's
  glass follows the door. The rain test covers it. There is no state
  for broken or wound-down glass yet, so a cover is always there.
- The 0.12 m log target stands. `suspension.travel_down` was not
  changed.

## Where things are

- `src/inventory/storage/store.rs`: a **store**, a grid owned by
  something that is not a person. `Grid::Store { store, compartment }`
  beside `Pocket`, `Pack` and `Ground`. A store has named compartments,
  a weight limit and the set of holders it is open to. A compartment
  can take only named items (`only`), can be left out of the weight
  (`counted`) and can be shut (a lid). Stores live in `Items`, so a
  move into one is validated like any other.
- `src/vehicle/definition/cargo.rs`: the `cargo` block of a vehicle's
  data file. A vehicle without it has no cargo. Nothing in code names a
  vehicle.
- `src/vehicle/cargo/`: the vehicle's side. The store is made when the
  vehicle is and removed with it; `Cargo` (component) is what the store
  weighs; `watch` shuts the window, `reweigh` updates the mass, `draw`
  shows the stowed tools. `debug.rs` is the Vehicle tab's Cargo page.
- `src/vehicle/access/target.rs`: the lines offered (`Deed::Cargo`,
  `Load`, `Stow`, `Unstow`). `src/player/interact/vehicles.rs` does
  them.
- `src/ui/gear/windows.rs`: the cargo's window on the Gear screen.

## The grid

| Vehicle | Compartment | Cells | Payload |
|---|---|---|---|
| UAZ-469 and its wreck | Cargo | 10 × 8 | 600 kg |
| GAZ-66 and its wreck | Bed | 18 × 14 | 2,000 kg |
| Ural-4320 and its wreck | Bed | 20 × 16 | 5,000 kg |

These are the handoff's sizes, unchanged. At 0.1 m a cell the trucks'
floors would be about 21 × 33 and 24 × 40, which no screen shows and no
play needs; the jeep's 10 × 8 is close to its floor. So the trucks'
cells stand for more floor than the jeep's. The Ural's 16 rows do not
fit the window at the usual cell size, so a store's cells shrink to fit
(about 51 px there).

- It takes any item, hands-only ones and packs with their contents
  included (`Grid::takes_anything`).
- Refusals: "No room" (no free place), "Too heavy" (past the payload),
  "Open the tailgate", "Too far", and one the handoff did not list,
  "Stop the vehicle", said when it is moving faster than walking pace
  (5 km/h, `still_below_kmh`).
- Only one store is open to a person at a time.

## Opening it

- "Cargo" is on the scroll selector at `socket_cargo` (a sphere of
  0.35 m) and on the tailgate's own interaction, while the tailgate is
  open. On the trucks it is also offered from inside the bed. The GAZ-66
  wreck has no tailgate panel, so it is always open; the Ural wreck's
  tailgate lies open (`lies_open`).
- It opens the Gear screen with the compartments as one window beside
  Ground. The window shuts by itself when the player is further than
  `reach` from the socket (2.5 m jeep, 3.5 m GAZ-66, 4.0 m Ural), when
  the vehicle moves faster than walking pace, or when the tailgate is
  shut; the reason is told as a hint. Closing the Gear screen closes the
  store.
- With a carried thing in the hands, the line reads "Load" and F stows
  it. In the window, Carry on a hands-only item takes it into the
  hands. Dragging is as in a pack.
- The window uses a sentinel id (`windows::CARGO`, `ItemId(u32::MAX)`)
  so that the window code keyed by item id works as it is.

## The three tools

Each vehicle has places for the jack, the tool roll (the wrench set)
and the wheel wrench. Each is a one-item compartment that takes only
its tool, is not counted against the payload, and is tied to a socket.

- **Jeep** (the handoff asked which sockets): jack at `socket_jack`,
  tool roll at `socket_roll`, wheel wrench at `socket_jack_b`. All
  three are stowage; none is a lifting point (those are in the chassis
  data). All are behind the tailgate.
- **GAZ-66**: `socket_jack`, `socket_roll`, `socket_wheel_brace`; no
  lid.
- **Ural-4320**: the three places are behind `toolbox_lid`, which must
  be open, and use the sockets' `itemOffsetLocal`.
- A stowed tool is drawn at its socket and hidden when the place is
  empty. It is taken and put back from the scroll selector at the
  socket ("Take Jack", "Stow Jack" with the tool in the hands or on the
  player) or as a named cell in the cargo window. A place under a shut
  lid is shown dimmed, "(lid shut)".
- What is under an open lid also offers the lid's "Close", as VT1c
  asked; `every_open_lid_can_be_shut` passes with the new targets.
- **Items in the grid are not drawn in the world.** Only the three
  stowed tools are.

## Tools for work

Repairs and the wheel change accept a tool on the player, in that
vehicle's three places or in its cargo grid. The refusal names the
tool as before. The tools in the vehicle count whether or not the
tailgate or the lid is open (they are the vehicle's, and asking the
player to open the toolbox before each bolt adds nothing). A jack
taken from the vehicle for the lift is handed to the player when it
is lowered, not put back by itself.

## Presets

- **Complete**: jack, wrench set and wheel wrench in their places.
- **Bare**: none. **Wrecks**: empty.
- A complete vehicle's mass stays the definition's `mass_kg`: where a
  vehicle has `fittings`, its tools are in that figure already, so
  they weigh as a difference (taking the jack out makes it lighter).

## For V11

`vehicle::cargo::fill(items, defs, def, vehicle, &["ITEM_ID", ...])`
makes one new item for each id, in order. A tool goes to its own place
while that is empty; everything else to the compartments. It returns
what went in and the ids that did not (no room, too heavy, unknown).
The vehicle's store exists from the moment the vehicle is spawned and
its commands applied. `Items::stow` is the same thing for one existing
item.

## For V9

Four messages, all in `vehicle::cargo`:

- `CargoOpened { vehicle }`, `CargoClosed { vehicle }`
- `CargoLoaded { vehicle, item }`: an item went in by Load.
- `ToolStowed { vehicle, place, stowed }`: a tool was put in its place
  (`stowed: true`) or taken out.

Moves by dragging inside the Gear screen do not send a message; they
are the inventory's and sound as any drag does.

## Mass

The store's weight is added to the body as a point load at
`socket_cargo` (mass, centre of mass and inertia), when the store
changes and not each frame. The tools weigh at their own sockets.

Tarmac, level, no driver. Height is the body's, against empty.

| Vehicle | Load | Height | 0–60 km/h | Stop from 60 | Rear springs risen, of 80 mm |
|---|---|---|---|---|---|
| UAZ-469 | 0 | 0 | 11.9 s | 21.6 m | 12 / −1 |
| | 300 kg | −16.6 mm | 13.4 s | 26.0 m | 50 / 36 |
| | 600 kg | −31.8 mm | 14.9 s | 30.8 m | 77 / 72 |
| GAZ-66 | 0 | 0 | 21.4 s | 24.9 m | 8 / −7 |
| | 1,000 kg | −23.1 mm | 26.9 s | 28.5 m | 51 / 32 |
| | 2,000 kg | −38.8 mm | 33.2 s | 34.6 m | 68 / 66 |
| Ural-4320 | 0 | 0 | 27.7 s | 27.7 m | 3 / −3 (rear axle) |
| | 2,500 kg | −22.9 mm | 35.8 s | 32.0 m | 56 / 51 |
| | 5,000 kg | −34.7 mm | 45.5 s | 39.0 m | 74 / 72 |

The full jeep stands nose-up by 2.0°, the full GAZ-66 by 1.0°, the
full Ural by 0.8°.

**The full jeep (600 kg) on V6b**: it does not spin.

- 20 m circle: 0.72 g at 42 km/h, **rear first**. 40 m circle: 0.70 g
  at 57 km/h, front first by a hair (1.49 against 1.43 of the peak's
  angle; an earlier run of the same check gave the rear first). Empty,
  the front goes first on both. With the load behind the rear axle the
  balance has moved to neutral and a little past it.
- Flick at 60: settles in 0.7 s (1 s) and 0.9 s (2 s), no spin. Key
  turn at 60 for 2 s: 8.6° of slip, no spin. Lane change at 60:
  completed.

**The trucks at full payload**:

- GAZ-66, 2,000 kg: 30 m circle 0.52 g at 44 km/h, no wheel lifts, roll
  4.6°. Lane change at 50: completed, roll 2.8°.
- Ural-4320, 5,000 kg: 30 m circle 0.49 g at 43 km/h, **no wheel
  lifts** (empty, one lifts at 44 km/h), roll 2.2°. Lane change at 50:
  completed, roll 0.8°. The load sits low on the bed and well inside
  the track, so it steadies the truck more than it tips it.
- Standing, the Ural's bogie is at 55 and 74 mm of its 80 mm, so
  inside the travel that keeps the tyres 35 mm off the platform.
- **On the circle at the limit the outer wheels go past the travel**:
  the Ural's to 87 mm (7 mm past, 28 mm of the 35 left), the GAZ-66's
  to 116 mm (36 mm past). The bump stop is a spring, not a wall. The
  tests assert the standing figure only. Whether the GAZ-66's tyre
  meets its platform at 116 mm was not measured against the model, and
  the same circle was not run empty for comparison; this is for Cody
  to judge.

## A fault found and fixed: full trucks shook where they stood

With the full load the GAZ-66 and the Ural never came to rest: wheel
loads and side forces swapped sides every physics step (0.77 g from
side to side, 60 times a second), the truck crept about 10 mm a second
and never slept. The first test runs showed it as nonsense figures
("0.62 g at 5 km/h").

The cause is the tyres' hold at low speed (`dynamics::step`, part 5).
It takes 60% of the contact's sideways speed off each step, reckoned
for the mass on the wheel. But the push is at the ground, below the
centre of mass, so it also rolls the body, and the contact moves as if
it were lighter. The measure is 1 + mass × height² / roll inertia: 1.9
for the jeep with a driver, 2.1 for the empty trucks, 2.7 and 3.1 for
the full trucks, because the load adds mass high up and almost no roll
inertia. With the suspension's own answer to roll, past about 2.4 each
step overshoots the last.

The fix (`HOLD_STEADY`, 2.15): up to that measure the hold is exactly
as it was; beyond it, it is eased by the square of the excess. Every
vehicle without cargo is below 2.15, so nothing that existed changes;
the two jeep circle tests that sit on a knife-edge between front and
rear pass as before. The full jeep is at 2.2 and barely touched.

What is left: a full vehicle standing shows a small ripple in the rear
wheel loads from step to step (the springs are close to the bump stop)
but settles and sleeps in about a second.

## Debug

Vehicle tab (F4), page **Cargo**, for the nearest vehicle: the contents
and their weight, the payload, a weight to fill to and "Fill", "Empty",
and a tick for each stowed tool. "Make complete" and "Make bare" on the
main page also set the tools.

Fill uses the heaviest vehicle items first. **The Ural's 5,000 kg
cannot be reached with real items**: the heaviest things there are fill
its 320 cells at about 3,000 kg. So the page also has a dead weight
(`Ballast`), which the tests use for the full-payload figures. The
jeep reaches 600 kg and the GAZ-66 2,000 kg with items.

## Awkward

1. `the_wreck_offers_its_three` asserted that the jeep's wreck has
   exactly three interactions. It now has seven (cargo and the three
   places). The assertion counts the wreck's own three and leaves out
   the kinds `cargo` and `tool`. Everything else in that test is as it
   was.
2. `Found` gained a field (`cargo`), so two test helpers that build one
   got `cargo: None`.
3. The test rigs gained a switch (`course::laden(kg, run)`) that puts a
   load at the cargo's socket.
4. The scripted driver of my truck circle never changes down to first:
   the trucks' first has no synchromesh and stays out until they have
   all but stopped, which left the full GAZ-66 coasting in neutral.
5. The rig sets a vehicle down at its empty height, so a loaded one
   drops onto its springs first (the Ural moves 13 mm doing so). In
   the game a load is put in a piece at a time.
6. On the GAZ-66 the tools' sockets can be looked at only from the bed
   or beside it; from the ground at the tailgate they are out of reach
   of the look. They are always in the cargo window.
7. Loose items do not ride a moving bed, there is no glovebox, nothing
   locks, nothing is saved, nothing sounds: all out of scope.
8. The cargo window's drawing and its mouse handling have no test of
   their own: the moves it makes are the inventory's, which are tested,
   but the window itself is only known to compile.
9. `audio::vehicle::voices::tests::every_loop_asked_for_has_one_voice_that_plays`
   was reported as failing in full runs. It passed in both full runs
   here. It was not skipped or changed.

## To check in game

1. **Open it**: walk to the back of the jeep, open the tailgate, scroll
   to "Cargo", F. The Gear screen opens with a "Cargo" window beside
   Ground. With the tailgate shut the line should say "Open the
   tailgate".
2. **Drag**: move things between pack, ground and cargo. Do the cells
   look right at 10 × 8? Is the weight line readable?
3. **Load and Carry**: pick up a wheel (hands-only), go to the cargo
   line: it should read "Load". Then Carry it back out from the window.
4. **Walk away** with the window open: it shuts with "Too far". Is
   2.5 m the right distance at the jeep, 3.5 m and 4.0 m at the trucks?
5. **Trucks**: the same from the ground at the tailgate and from
   standing in the bed. Is the Ural's 20 × 16 window usable with its
   smaller cells?
6. **Tools**: on a complete jeep, are the jack, the roll and the wheel
   wrench drawn in sensible places and the right way up? Take one from
   the selector, put it back. On the Ural, open the toolbox lid first;
   are the three tools inside it and not through its walls?
7. **Wheel change** with nothing in the pack: it should use the
   vehicle's jack and wrench. Note where the jack ends up afterwards
   (with you).
8. **Weight** (F4, Vehicle, Cargo): fill the jeep to 600 kg. It should
   sit visibly lower at the back and pull away more slowly. Does the
   nose-up stance look right or too much? Does the tail feel light in
   a fast bend (the figures say the rear goes first on the 20 m
   circle)?
9. **Full trucks standing**: fill the GAZ-66 to 2,000 kg and give the
   Ural the dead weight to 5,000 kg. They should stand still, with no
   buzz or creep. This is the fault fixed above.
10. **Full trucks cornering hard**: do the rear tyres of the GAZ-66
    come into the platform on a tight fast bend?
11. **Wrecks**: the jeep wreck's and the Ural wreck's cargo open; the
    GAZ-66 wreck's is open without a tailgate. All empty.
12. **Rain on glass** (step 0): in rain, sit in each vehicle. No drops
    inside through the windscreen or the door glass, doors open or
    shut.
13. **Ural fog lamps** (step 0): they light with the headlamps.
