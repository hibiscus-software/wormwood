# 0033 — Weapon parts and assembly: BRN-180 (handoff W1)

A weapon is a tree of part items. The BRN-180's lower receiver
(`WPN_AR_BRN180`) is the weapon; the other thirteen items fit its slots,
or the slots of parts already on it, by interface tag. A weapon can be
put together, shown whole (on the ground, in a cell, in the inspector, in
the hands), taken apart, and every part that moves can be played. Nothing
fires. Nothing is pushed: Cody reviews first.

Everything about this rifle (files, nodes, clips, slots, sizes, contact
points) is in `assets/data/items/weapons.ron` and
`assets/data/weapon_builds.ron`; nothing in `src/` names any of it.

## Where things are

- `inventory::defs::weapon`: what the data says (`WeaponDef`, `PartDef`,
  `SlotDef`, `StateDef`, `Motion`, `CycleDef`, `Contact`).
- `inventory::defs::rig`: our own reader of a glTF's nodes, rest pose and
  clips.
- `inventory::fitting`: the rules, with no ECS in them: what fits where,
  fitting and taking off, completeness, weight, footprint, states,
  cycles, builds.
- `inventory::model`: the assembled model. A `Spec` (a snapshot of the
  tree and its states) becomes one entity with a child for each part.
- `weapon`: the `WeaponPartMoved` message and the F11 panel.
- `Location::Fitted { parent, slot }` is a part's place on another item.

## Choices

**The tree is in `Items`, not in entities.** A fitted part is an ordinary
instance whose location is its parent and slot. Weight, size, reach and
saving all follow from the one table; the model is rebuilt from it.

**Our own clip sampler, not `AnimationPlayer`.** The clips are short
single moves of a few nodes that must run backwards, stop part-way when
turned round, and be read without a scene (for bounds and tests).
`Rig::clip` samples the glTF's own keys; `model::pose::Moving` drives
them. A move turned round part-way starts from where it was.

**Parts are seated by arithmetic.** `OnRoot((x, y, z))` is a place in
the root's frame; `OnSocket("node")` is a node of the parent's rig, read
from the rig's world transforms in its present pose (so the stock
follows the folding adapter). No scene has to be loaded to know where
anything is, which is what lets the tests check it.

**Footprint.** The weapon's own size plus the columns each fitted part
adds (`extends.columns`), plus the most rows any part adds. A part's
columns are not counted while the state it names (`unless`) is off rest:
the stock adds none while folded. The upper counts the same way when it
lies loose (`detached: Sum`); any other loose group is as large as its
largest part on each axis. Nothing is ever smaller than its largest
part. The default build is 5 × 2 open and 4 × 2 folded. A change of
state that would make the item larger than the room it lies in is
refused ("No room to unfold").

**In a cell the barrel points left.** Thumbnails of what is put together
are rendered from the model's left side (a turn of the camera, never a
negative scale) and are cached by the tree and its states.

**Contact frames.** A contact is a place on a part where a hand goes:
origin on the surface, +Y out of the surface, +Z the way the fingers
point, +X to the thumb side of a right hand. Rotations are written as
Euler degrees in X, Y, Z order. Where two parts offer the same contact,
the part deeper in the tree wins (the foregrip's support hand over the
handguard's).

**Selector.** Safe 0°, Semi 90°, Auto 180° about the joint's own axis
(0, −1, 0) on `selector_011`. Checked in Blender against the engravings
(`docs/screenshots/33/selector_*.png`): the lever reaches all three
marks; SAFE and AUTO are engraved a little below the pointer's line.
The model's own `Selector_Fire` clip is the 90° turn.

**Lying in the world.** What is put together gets one box collider round
the whole in its present pose (re-boxed when a part goes on or comes
off or the stock folds), and is laid on its side when it is dropped or
spawned: the first run showed a rifle let go of upright stands on its
magazine.

**Interim Gear rules** (marked `// W2: replaced by the Modding screen`):
a part let go of over a weapon's tile goes on the first free slot in the
tree that takes it; the weapon's menu has "Remove part", a list of what
can come off, and the fold. The inspector shows the tree with empty
slots and marks an incomplete weapon.
(W2 took these out: see `0034-modding-screen.md`. `fit_in_place`,
`take_off`, `Target::Onto`, `Plan::Fit` and the menu's part lines are
gone; `set_state` stays for the F11 panel.)

## After the handoff (Cody, 2026-12-24)

- **A rifle is not called "lower receiver".** `weapon.name` in the data
  is what the weapon goes by once anything is fitted to it
  (`fitting::name`): in the inspector's title and in the prompt on the
  ground. Bare, the lower keeps its own name.
- **The inspector squashed what it showed** above a list of parts: the
  picture was drawn for the 410 px view and shown in the 300 px one. The
  camera now takes the shape of the place the picture is shown in.
- **The studio has a room.** Three lamps and a flat ambient gave dark
  steel nothing to reflect: black with pinpoint highlights. The studio's
  cameras (inspector and cell pictures) now carry a small generated cube
  map (`render::studio`): dim below, brighter overhead, a soft panel
  where each lamp is; the flat ambient is lowered to make room for it.
  Not yet seen in game: the levels are worked out, not judged by eye.
- **Inspectors are windows, as in Tarkov.** Up to six are open at once,
  each with its own live picture (a stand each in the studio); a seventh
  closes the one longest untouched. Each is moved by its title bar and
  stays on the panel; a press on one brings it to the front; the screen
  is no longer dimmed and a press beside one no longer closes it. What
  is not under an inspector is worked as ever. One closes by its cross,
  by Esc (front first) or when its item goes out of reach, and stays
  open after its own buttons are used. Inspectors are always in front
  of the contents windows, and something let go of over one goes back
  where it was.

## Names

No name in the handoff differed from the files. Rest poses are as the
handoff says (hammer cocked, selector on Safe, stock open, sights up,
magazine in). Every "to rest" clip ends at the rest pose.

## Checks

By tests, not films (Cody, 2026-12-24): `cargo test` passes 515, among them

- `inventory::fitting`: interfaces, required slots and completeness,
  fitting order, weight of the tree, footprints of both builds open and
  folded and of loose groups, refusal to unfold without room, cycles
  waiting for their states, the Gear rules (drop onto a weapon, the
  menu's lines, Remove part, fold).
- `inventory::defs`: every node, clip, socket and slot the data names is
  in the files (`rig_problems`, also logged when the game loads).
- `inventory::model`: where each part of the default build sits, the
  length of the rifle (0.855 m), the stock following the fold, the
  contact frames and their convention, hidden nodes.
- `weapon`: a state change reaches the model and is told once as
  `WeaponPartMoved`; a cycle plays and is told; a move turned round.

One capture was run before Cody asked for none: the default build on the
ground at 1920 × 1080, High, overcast 13:00
(`docs/screenshots/33/rifle_on_ground_1080_high.png`, taken before the
rifle was laid on its side). GPU time 6.90 ms a frame, frame time held
at the display's 60 Hz (16.6 ms), peak working set 5.0 GB, no warning
from the loader. **Not measured:** the same view without the rifle, ten
rifles, and the time the rifle adds to loading.

## Limits and differences from the handoff

- The weapon maps (156 KTX2, 842 MB) are committed through LFS, as the
  item and vehicle maps are (Cody, 2026-12-24).
- Polymer parts use `KHR_materials_specular`, which this build's glTF
  loader does not read; they render without it.
- The inspector's part list is not a drop target; parts are fitted by
  dropping them on the weapon's tile.
- "Remove part" opens as a second list in the same menu, not a fly-out.
- A part taken off that fits no pocket or pack is put on the ground in
  front of the holder.
- Rail parts sit at fixed places (front and rear sight, foregrip); there
  is no sliding along the rail until the Modding screen.
- A part placed `OnRoot` does not follow a moving ancestor; only
  `OnSocket` parts do (enough for this rifle: only the stock moves with
  something).
- Cycles do not cross parts: charging does not cock the hammer, and the
  magazine's "out" is the animation only (it stays fitted).
- The stock and adapter lying loose together are 2 × 1; the upper with
  its barrel is 3 × 1.
- `SlotDef.seconds` and `needs_tool` are read and kept but nothing uses
  them yet.
- The `_BODY` scenes are not used.
- No films, and no stills of the Gear screen, the inspector or the
  contact gizmos: see the list of things to look at in the hand-over.
