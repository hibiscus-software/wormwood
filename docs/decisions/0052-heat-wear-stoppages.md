# 0052 — Heat, condition, fouling and stoppages (handoff W6)

The first free number (0044 and 0045 are each used twice). Nothing here
was watched in play: tests and bench figures only, as Cody asked.

## Where things are

- `weapon::heat`: the three bodies and their thresholds, no ECS in it.
- `weapon::wear`: the data (`assets/data/weapon_wear.ron`), what is kept
  of each weapon between shots (`Kept`, by `ItemId`: heat, fouling, its
  own sequence of chances, its last ten stoppages), what a shot wears
  off, and what all of it makes of a shot (`shoots`).
- `weapon::faults`: the chances of a stoppage and the one draw a step
  gets (`Draw`), and the messages `WeaponStopped`, `StoppageCleared`,
  `WeaponUnfit`, `ChamberLooked`.
- `weapon::action`: what each kind of stoppage is and what clears it.
- `weapon::stuck`: the bolt held part open and the case in the port.
- `weapon::effects::heat`: the smoke and the glow.
- `weapon::wear_debug`: the Weapon tab's part.
- `player::weapon::stoppage`: the lines in the HUD's feed.
- `src/inventory/` was not touched. Condition is `Instance.condition`
  through `Items::set_condition`; everything else is keyed by item id in
  `weapon_wear.ron` and checked against the item data at startup.

## Heat

- A shot leaves 1,900 J in the barrel (M193 1,750 J): 5.17° on the
  0.75 kg barrel. A suppressor takes 900 J a shot (4.71°); a bare
  muzzle device 150 J, which the handoff did not give.
- From 9° air at 700 a minute: 30 rounds bring the barrel to 164°,
  120 rounds to 624°. It is ruined at 700°, about 135 rounds without a
  pause.
- Cooling is worked in closed form, so it does not depend on the step.
  The barrel's difference from still air halves in 7 minutes, the
  muzzle body's in 5. Wind adds 12 % a metre a second, rain 10 % a
  millimetre an hour (to twice in all), a bolt on the catch 25 %. A
  weapon in a pack is out of the wind and the rain.
- The handguard has no heat of its own from a shot: it goes toward 45 %
  of the barrel's difference from the air, two minutes behind it.
  Smoke off the handguard is by the barrel's temperature, since that is
  what burns the oil.
- Cook-off is on (`cook_off: true`): 2 % a second at 350°, 30 % at
  500°. It fires through the action in any fire mode, so on a hot
  barrel one round sets off the next. In a slot or a pack the round is
  gone and the barrel hotter, and nothing is shown.
- The glow is the emissive of the barrel's and the suppressor's own
  material, on carried weapons only.
- **Mirage was not built.** There is no cheap way in the tree: it needs
  the picture behind the barrel bent, which is a screen-space pass of
  its own.

## Wear and fouling

- Per shot, of 100: barrel 0.004, upper 0.003, suppressor 0.006, muzzle
  device 0.001, and the magazine 0.002 for each round it feeds. Times
  the load (M855A1 1.3, M995 and SSA AP 1.6) and the heat (2 from 300°,
  4 at 500°). The magazine's takes neither.
- Fouling rises 0.0012 a shot, twice that suppressed, and only cleaning
  lowers it.
- A worn barrel opens the group from x1 at 100 to x3 at 20 and takes up
  to 4 % off the speed. Both are factors applied in `fire::run`;
  `group_moa` is as it was. The Modding window's Accuracy and Muzzle
  velocity follow the barrel's condition, not its heat.
- Under condition 5 in the barrel or the upper the trigger is dead.

## Stoppages

One draw a step, from a generator seeded by the weapon's `ItemId`, and
only for the steps of a shot's own cycle: a hand on the handle brings
on nothing new. `Step::Cock` and `Step::Close` are gone; nothing ever
failed there.

| Kind | Step | What is found | What clears it |
| --- | --- | --- | --- |
| Misfire | Fire | hammer down on a round still chambered | charge: the dud is thrown out |
| Failure to extract | Extract | fired case in the chamber, bolt closed, a click | charge; one time in four it takes a second pull, never a third |
| Stovepipe | Eject | case in the port, bolt 45 % back | charge |
| Failure to feed | Feed | chamber empty, bolt 35 % back on the top round | charge: that round is thrown out live |
| Double feed | Feed | two rounds out of the magazine, bolt 60 % back | magazine out, charge twice (a round falls each time), magazine in, charge |
| Bolt did not lock back | Lock | bolt closed on an empty chamber, a click | a magazine and a charge |

- The chance of a stoppage on a shot is `base` (1 in 5,000) times a
  table each for the upper's condition, the fouling, the barrel's heat
  and (the feed only) the magazine's condition, and a factor by load
  that is 1 for every load so far. It is shared 25 % extract, 35 %
  eject, 40 % feed (a quarter of those double).
- Measured over 200,000 shots each: 1 in 4,348 at 100 / 0, 1 in 370 at
  60 / 0.5, 1 in 40 at 25 / 0.9. The first is 46 stoppages where 40
  were expected, which is as close as that many draws come.
- A dud is 1 in 3,000 for every load (measured 1 in 2,564 over 200,000).
  It leaves the port as a case does and is no round any more.
- The two rounds of a double feed are held with the action
  (`fire::Triggers`), out of the magazine and out of the inventory,
  until they fall clear. Nothing saves them yet, as nothing saves heat.
- The trigger pressed on a stopped weapon, and a pull that does not
  clear it, send `WeaponStopped` again with `again: true`.

## What is told

The UI guide has no place for heat or stoppages, so there is no new
HUD element: stoppages go to the HUD's feed. With the readout on
`Exact` the kind is named at once; on `Checked` the feed says
"Stopped" and names it after the chamber is looked into, which for now
is the Weapon tab's "Check magazine and chamber". Heat is seen on the
rifle (smoke, glow) and read on the Weapon tab.

## Cost

Twenty rifles, test profile:

- A shot's heat, wear and fouling 10 µs, its chances 10 µs.
- A fixed step with twenty hot rifles that are not fired: 1 µs to cool
  them, 1 µs for the cook-off's draw. The bolt on the catch is kept
  with the heat, so cooling reads nothing from the parts tree.
- Twenty rifles firing on Auto: 0.86 ms a fixed step for all of the
  action. Most of that is reading the action out of the parts tree
  each step, which was W4's; reading the parts once instead of twice
  halved it.

## Left for later

- Cleaning and repair are the Weapon tab's "Clean" and "Repair".
- The double feed's hands and the chamber check wait for the reload
  takes (12c). Until then a double feed is cleared with the magazine
  taken out in the Modding window.
- W7 hangs its sounds on `WeaponStopped`, `StoppageCleared`,
  `WeaponUnfit` and the existing `DryFire`.
- `WPN_FX_GLOW`, `WPN_FX_DUST` and `WPN_FX_MARK` had not arrived, so
  the stand-in sheets stayed. They are loaded since handoff W6b (record
  0051, "The real sheets"), and the hot wisp's alpha is four times
  what it was for them.
