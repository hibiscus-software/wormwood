# 0048 — Ammunition, magazines and bullets (handoff W4)

The handoff asks for a free number: 0044 and 0045 are each used twice,
0048 is the first that is not used at all. Nothing here was watched in
play: tests and bench figures only, as Cody asked.

## Where things are

- Data: `assets/data/items/ammo.ron` (seven loads, twenty-one cartons),
  `magazine` on the PMAG in `items/weapons.ron`, the three handling
  times in `inventory.ron`.
- `inventory::defs::ammo`: what the data says (`AmmoDef`, `CartonDef`,
  `MagazineDef`, `Hides`). `inventory::ammo`: the rules, with no ECS in
  them (stacks, cartons, magazines, the timed `Job`).
  `player::rounds`: the player's job, driven by the clock.
- Models: `assets/models/weapons/ammo_556/`, maps in
  `assets/textures/weapons/ammo_556/` (jobs `weapon_ammo556_*`).

## Choices, steps 1 and 2

- **The archive was not in the tree.** It was found on drive D
  (`Wormwood_Weapon_Final/Ammo_556/`) and brought in with
  `tools/weapons/import_weapons.py`, which learned a second layout: a
  folder for each asset and one shared `Textures` folder.
- **One flat folder, not a folder an item.** The handoff says to import
  "under the item IDs without the state suffix". The item ids are those
  (`AMMO_556X45_M855`, `AMMOBOX_556X45_M855_30`), but the scenes lie
  flat in `ammo_556/` as the rifle's do in `brn180/`: the engine finds
  a scene's maps in the folder of its file, and all 59 assets share one
  set of brass and three of card. A folder an item would have copied
  the brass maps 59 times.
- **All three detail levels are imported**; the game uses `_LOD0` in
  cells and the inspector and `_LOD1` lying in the world. `_LOD2` and
  the clip are there for later.
- **A stack is one instance with a count** (`Instance.count`, 60 at
  most), not sixty instances. The same field is the rounds left in a
  carton. A stack's weight is its count times one round.
- **What a thing looks like follows its count** (`ItemDef::look`): one
  round is the single cartridge, more is the heap, with rounds hidden
  from the highest number down below ten; an opened carton is its open
  scene with clips, trays and rounds hidden as it empties. Lying in the
  world a thing is laid again when its look changes. Cell pictures are
  made a step at a time (`ItemDef::pictured`): one for each clip of the
  thirty, each tray of the hundred, each round of a small heap, and
  only when such a thing is first seen. The 250's heap is one mesh and
  does not change.
- **A single round's picture is seen from its left**, as a weapon's is
  (`side_on` in the data), so the bullet points left.
- **Dragging.** A stack let go of over its own load joins it as far as
  it fits. With Ctrl held when it is let go of, half goes to the cell
  (Ctrl on the press still toggles selection, as before). Rounds or a
  carton let go of over a magazine start a load.
- **Loading is a job** (`ammo::Job`), stepped by the clock: 0.45 s a
  round by hand, 0.2 s from a carton of thirty (its rounds are on
  clips), 0.3 s out. It stops when the magazine or the source is moved,
  when the player goes faster than 0.6 m/s or sprints, when another job
  is asked for and when the Gear screen closes. What went in stays in.
  Loading from a shut carton opens it.
- **Unloaded rounds** go onto the stacks of their load the holder
  carries, then into new stacks in the pockets and the pack, then onto
  the ground ahead. "Take rounds" takes only what there is room for and
  leaves the rest in the carton.
- **The progress is a line, not a ring.** Item use has no ring in the
  tree: the HUD's feed shows a bar with a phrase, and the Gear screen
  shows notices. The job is shown in both ("Loading 5 of 26").
- **Mixed loads** are allowed; a magazine is a list of loads, the last
  in on top.

## Starting values added

`fragment_chance` and `accuracy_moa` for each load, the cartons' own
weights (30 g, 60 g, 120 g) and the tracers' burn (70 to 800 m, red)
were not in the handoff. They are in `ammo.ron`, marked as estimates.

## Where the rest is (steps 3, 5 and 6)

- `weapon::action`: the action, with no ECS, no input and no animation
  in it: chamber, bolt, hammer, selector, trigger, and the magazine as
  a list of rounds lent to it for a call. `weapon::fire`: reads an
  action from a weapon instance, works it, writes it back, and on the
  fixed step fires the shots, throws the cases and tells of each thing.
- `weapon::ballistics`: `flight` (drag, gravity, the zero, the group),
  `terminal` (through, stopped or glanced; zones), `mod` (the bullet's
  step on a `Field`, the rules), `world` (the field of the game, the
  messages, wounding), `cases`, `tracer`, `debug`. The tree is
  `src/weapon/`, not the handoff's `src/weapons/`.
- `physics::Material` and `MadeOf`: what a collider is made of. In
  `physics` and not in `weapon` so that `world` and `vehicle` can say
  it without depending on weapons.
- Data: `assets/data/ballistics.ron`; `action`, `reference_load`,
  `accuracy_moa`, `velocity_factor` and `suppressor` in
  `items/weapons.ron`.
- `Settings.interface.ammo_readout` and its row on the Interface page;
  `ui::hud::weapon::shown`; `inventory::ammo::{estimate, reserve}`.

## Choices, step 3

- **The action is on the instance.** The chamber is `Instance.chamber`;
  the hammer, the bolt, the bolt catch and the trigger are W1's part
  states, named in the weapon's `action` block, so `src/` names no
  state of the model. Only the held trigger and the time since the last
  shot are kept beside it (`fire::Triggers`). A weapon saved with its
  parts' states is saved with its action.
- **A shot is one call.** The round fires, the case is drawn out and
  thrown, the hammer is cocked, the next round is fed and the bolt
  closes, all in the step in which the hammer falls: the bolt's 86 ms
  are not simulated, only waited for (no second shot sooner than
  `60 / rate_rpm`, on Semi too). Each of those is a `Step` that
  `Faults` is asked about first and may refuse; the action then stops
  where it is (a misfire, a case left in, a round not fed, a catch that
  fails). Nothing refuses anything yet.
- **The rate does not depend on the step.** `tick` fires every
  `60 / rate_rpm` seconds of held trigger and carries what is left of
  the step over, and says how far into the step each shot left; the
  bullet flies the rest of that step. Two seconds on Auto are 24 shots
  at 30, 60, 64 and 144 steps a second, 85.7 ms apart.
- **The bolt of a shot is a stroke on the model**
  (`inventory::model::PlayStroke`): the bolt state's slide thrown out
  and back in `stroke_seconds` without its value changing. The model
  has no clip for it; `Charge` is 0.55 s long and is the hand's. On the
  BRN-180 the charging handle rides with the carrier, as the state has
  it.
- **Charged from a locked bolt** the handle is not played: the bolt
  state goes forward by itself. With an empty magazine fitted the catch
  holds, and the bolt release does nothing.
- **A live round charged out** is an item on the ground in front of the
  holder (`ammo::let_fall`), never lost.
- **`MagazineOut` and `MagazineIn` are not defined yet**: nothing
  writes them until step 4, and an unwritten message is dead code.

## Choices, step 5

- **Drag** is `π/8 · ρ · v² · Cd(M) / (bc · 703.07)`, the G7 table in
  the data, ICAO sea-level air (1.225 kg/m³, 340.3 m/s), no wind. The
  flight is cut in 4 ms slices of the midpoint rule whatever the step,
  so 0.6 s of flight ends within 2 cm at 30, 60, 144 and 1000 steps a
  second.
- **The handoff's 300 m figure is not met, and the physics stands.**
  M855 at 948 m/s keeps 68.4% of its speed at 300 m (asked: about two
  thirds; met). From a 200 m zero it is 0.216 m under the line of sight
  at 300 m with sights 66 mm over the bore, and 0.249 m under a line
  through the bore; the handoff says about 0.3 m within 15%. A separate
  point-mass solution with the same inputs gives the same to the
  millimetre, so the test holds the code to that figure and to
  0.2–0.3 m, and the difference is left for Cody.
- **Never tunnels.** Each step the whole chord flown is cast, from
  where the bullet was to where it would be, however long; after going
  through something it carries on from the far side within the same
  step, up to eight things a step.
- **The zero.** The bullet leaves so as to cross the line of sight
  (`aim::SightLine`: the irons, or the rail) at `zero_m`, worked out in
  the weapon's own space with the weapon upright: a canted rifle
  shoots to the side at range, as one does. It is worked out with the
  speed of the round fired, so every load is on at 50 m. Without a line
  of sight, or with one that looks more than 8° off the bore, it leaves
  along the bore.
- **The group.** An accuracy in minutes of angle is the width of the
  circle 95% of shots fall in (`group_share`); the barrel's and the
  load's are added as squares (2.2 and 1.5 make 2.7).
- **Penetration.** A load's `penetration` is what it has to spend at
  its listed speed, less as the square of its speed. A material takes
  `per_cm` for each centimetre along the path. What is left over is the
  share of energy kept. The far side of a thing is found by a ray cast
  back from three metres ahead; what is thicker than that, and the
  terrain, has none. Bodywork and glass are `Shell`s: two skins and
  out the far side of the collider, however wide it is. A body is
  `AtMost` 25 cm of flesh, since its capsule is wider than it is.
- **What a collider is made of** is `MadeOf` on it or on its body. The
  rest is guessed: the player's layer is flesh, a vehicle sheet steel,
  a loose prop soft wood, the terrain soil, what has a footstep surface
  concrete under tarmac and soil under anything else, anything else
  that stands still concrete. Trunks are tagged thick wood and the test
  shelter soft wood; nothing else in the tree is a building yet. The
  footstep kinds (`Surface`) are kinds of ground and say nothing of
  walls, which is why there is a second tag.
- **Ricochet**: under the material's angle off the surface, with its
  chance at the flattest falling to nothing at the angle; it leaves
  flatter than it came, a little to one side, with a share of its
  speed.
- **Damage** is the load's at its listed speed, less as the square of
  the speed; over 760 m/s in flesh it may break up (the load's chance)
  and do half as much again. A body with `Health` loses it in the zone
  struck and bleeds there, heavily from 40 up. The zone is read off the
  box of the collider struck: height up it, and how far to the body's
  side.
- **`BulletPassed`** is told once for a bullet and a body, when the
  bullet has gone by within 4 m and did not hit; not to the shooter in
  the first 30 m.
- **Cases** are 64 small bodies on the item layer (the player walks
  through them), made as they are first needed and used again, the
  oldest first; put away (hidden, body disabled) after 20 s.
- **Tracers** are an unlit streak as long as 12 ms of flight, from 70
  to 800 m. Its brightness (`tracer.brightness`) has not been seen
  against the game's exposure.
- **Firing without step 4** is the Weapon tab's: Fire one, Fire burst
  (the trigger held 0.45 s), Charge, Bolt release, and Check magazine
  and chamber. The selector is among the tab's moving parts.

## Choices, step 6

- **Exact** shows the count in the fitted magazine, "+1" or "+0" for
  the chamber, and under RESERVE every round of the calibre carried
  outside the weapon: loose, in cartons and in magazines.
- **Checked** shows a dash until the magazine's rounds are known to
  its holder (`Instance.known`: set by loading it by hand, and by a
  check), then FULL (four fifths or more), ABOUT HALF (three tenths or
  more), NEARLY EMPTY or EMPTY in place of the count. More than three
  rounds gone since, and it is a dash again. The chamber is shown only
  once it was seen (charging, the bolt release, a check) and for the
  same three rounds. The reserve is a dash: it is not looked at.
- **The Modding window** shows Accuracy (the group with the reference
  load) and Muzzle velocity (that load's from this barrel):
  2.7 MOA and 848 m/s for the default build. Ergonomics and Recoil
  stay dashes.

## Starting values added or changed, steps 3 to 6

None of the handoff's values was changed. Added, all estimates:

- `stroke_seconds` 0.07; `reference_load` M855.
- `ballistics.ron`: the air; `slice_s` 0.004; `spent_ms` 40;
  `clear_of_shooter_m` 2; `group_share` 0.95; `fragment_above_ms` 760
  and `fragment_damage` 1.5; `heavy_bleed_damage` 40;
  `passed_within_m` 4; every row of `materials`; `cases` (3.4 m/s,
  its shares and spin, the case's size and 6.2 g); `tracer`.
- What M855 goes through square on at the muzzle with those rows:
  41 cm of soft wood, 27 cm of thick wood, 6 cm of brick, 4 cm of
  concrete, 7 mm of steel plate; bodywork, glass and a body always;
  the ground never.
- The estimate's shares (0.8, 0.3) and the three rounds after which a
  count is forgotten are constants in `inventory::ammo`.

## Step 4: reloads and checks (handoff W4b, 2026-12-26)

Step 4 waited for handoff 12c's takes (record 0058) and was done after
W5 and W6. The W4 handoff itself is not in the repository, so what it
said of reloads beyond W4b's own text is inferred here and marked so.

- **Where.** `weapon::reload` is the job: no ECS, no input, no
  animation. `plan` lays the takes end to end with what happens at
  their events (read from `player_motion.ron` when the job is planned),
  `Job::step` moves it on, `Job::act` does one thing to the inventory
  and says what to tell. `player::weapon::reload` reads the keys, plays
  the takes on the body and sends the messages. Nothing was added to
  `src/inventory/`: a magazine comes off and goes on with
  `modding::commit` (which gives it a place) or, let fall, with
  `fitting::remove` and `Items::drops`.
- **Messages.** `MagazineOut`, `MagazineIn`, `MagazineDropped`,
  `PouchStowed`, `PouchDrawn` (the five names W7's `Cue::WAITING` has).
  The asks of the action go as `fire::WorkAction`; a look into the
  chamber as `faults::ChamberLooked`.
- **The catch.** The magazine's own `seat` state (which moves the
  receiver's release with it) is set `Out` at the take's `release` and
  `Seated` again when the magazine is off, reseated, or the job is cut
  short.
- **Events used.** Magazine off at `detach`, put away at `retain`; the
  new one in the hand at `receive`, seated at `seat`; `PullBack` at
  `rear` (the same moment as `eject`), `LetGo` at `bolt_forward`;
  `BoltRelease` at `press`; the looks at `look`; the trigger free at
  the last take's `grip`.
- **Keys** (Weapons page, rebindable): R reload, Y fast reload, U check
  magazine, I check chamber. R is also "turn the item", which is live
  only in the Gear screen; I is the key and starter, live only in the
  driving seat. A job starts only where the trigger could be pressed
  (weapon all the way up, no screen open, no sprint, no hand off the
  rifle) and while it runs the trigger, the aim, the selector, the
  stock keys and the Charge key wait. A sprint or the weapon going away
  cuts it short; the take gives way over `cut_s` (0.2 s).
- **Magazine choice** (inferred): of the loose magazines the holder
  carries that fit the well and have a round in them, the fullest;
  between equals the nearer to hand (pockets, special slots, pack, in
  cell order). A reload is refused when none is carried ("No loaded
  magazine") or none is fuller than the one fitted ("No fuller
  magazine"). The old magazine goes where `modding` puts a removed
  part: pockets, then the worn pack, then the ground. A fast reload
  lets it fall.
- **Bolt on the catch.** `MagIn` is played until the left hand lets go
  of the magazine (1.1 s of it) and `BoltRelease` from where its hand
  leaves the handguard (0.1 s), so the hand goes from the magazine to
  the catch. A bolt that is forward on an empty chamber is not charged
  by the reload: that is the T key.
- **Chamber check.** `ChamberCheck` draws the bolt 0.33 of its travel
  (`Cycle` draws it all the way), so nothing is asked of the action and
  the round stays. The take's own `eject` event is not acted on.
- **Double feed.** Known (`Exact`, or looked into on `Checked`), the
  reload key is one job: `MagOut` to `detach`, `Cycle` once for each
  round still under the bolt, `MagIn` from 0.25 s before `seat` with
  the same magazine, `Cycle`. `StoppageCleared` comes with the second
  pull (W6's rule), not at the job's end. The fast key drops the
  magazine and seats the fullest other with the whole of `MagIn`. Not
  known, the key changes the magazine and the stoppage stays. Cut
  short, the weapon is in a W6 state (magazine in with two rounds
  wedged; magazine off with two, one or none) and the key again goes
  on from there.
- **Stand-ins.** There is no take with a magazine held in the hand
  while the handle is worked: the magazine is given a place in the
  inventory at `detach` and the hand is the `Cycle` take's. `Cycle`
  follows itself without a crossfade (one clip cannot be at two
  moments). There are no prone, foregrip or mag-in-hand handling takes;
  the standing takes play in every stance. `StockAdjust` is not played
  (a take per part is the modelling agent's to make).
- **The stuck bolt.** `held::carry` gives the bolt to the hand from the
  moment a take has it further back than the stoppage holds it
  (`stuck::drawn_past`): in `Cycle` that is 0.73 to 0.77 s, before
  `rear` at 0.9 s, where the stovepiped case leaves.
- **Pacing.** `assets/data/weapon_handling.ron`: a rate by take name
  (`fast` for a fast reload's own), `blend_s` 0.1 between the takes of a
  job. The rifle layer could not play a take at a rate: `RifleDrive`
  gained `play_as: PlayAs { rate, from, blend }` and `stop`.

  | Path | As made | Shipped |
  |---|---|---|
  | Reload (`MagOut` 1.4 to `retain`, `MagIn` 1.4) | 2.90 s | 2.07 s |
  | Reload, bolt on the catch (+ `BoltRelease` 1.6) | 3.63 s | 2.49 s |
  | Fast reload (`MagOutDrop` 1.3, `MagIn` 1.5) | 2.67 s | 1.89 s |
  | Fast reload, bolt on the catch | 3.40 s | 2.32 s |
  | Charge (`Cycle` 1.6) | 1.60 s | 1.00 s |
  | Check chamber (`ChamberCheck` 1.25) | 2.00 s | 1.60 s |
  | Check magazine (`MagCheck` 1.3) | 2.93 s | 2.26 s |
  | Clear a double feed | 6.25 s | 4.04 s |
  | Clear a double feed, fast | 6.80 s | 4.37 s |

- **Hands.** At every event of the seven takes, on both bodies,
  standing and crouched, each hand that is on the rifle is on its grip
  to 0.0 mm, but for the female's left hand as it comes back to the
  handguard at `grip`: 11.8 to 13.3 mm short (the arm 0058 names). A
  faster take is at the same pose at its event, so the rate does not
  change these.
- **Sprint.** With the rifle up, a sprint mixes the `SprintHold` take
  (`_Bare` with no foregrip) into the holds over
  `weapon_sway.ron`'s `sprint_offset.blend_s` (now 0.2 s), and the
  first-person placement goes to where that take has the rifle in the
  hands; the placement from the view that stood in for it is gone. An
  interrupted reload goes there.
- **First person.** The rifle stays where the view's low ready has it
  through a job (W5's placement), so the takes' cant of the rifle is
  seen on the body and not from the eyes.
