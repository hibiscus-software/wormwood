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
