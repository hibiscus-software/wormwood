# 0034 — The Modding window (handoff W2)

Right-click a weapon in the Gear screen and choose Modding (or use
Modding in its inspector): one window over the screen, readouts and the
tree of fitted parts on the left, the weapon on the right, turned by
dragging and zoomed by the wheel, with a 62 px cell floating by it for
every slot and a thin line from each cell to its place on the weapon. A
cell lists the parts within reach that fit; a row is tried on the model
and the readouts while it is pointed at, and fitted when it is clicked.

The spec is `docs/ui/gear/modding/README.md`; this note records where
things are, what was chosen, and where the result differs from the
README or from the handoff. Nothing is pushed.

## Where things are

- `inventory::modding`: the one edit path. `Edit::{Fit, Remove, Swap,
  Pose}`, `plan` (on a copy), `commit` (plans again on the live
  inventory and puts the copy in its place), `candidates`, `readout`,
  `alive`, `place_name`. No ECS, no screen.
- `inventory::defs::weapon`: `Anchor` and `Callout` on `SlotDef`,
  `anchor`, `requires`, `provides` and the four unread performance
  fields on `PartDef`. `needs_tool` is now read.
- `ui::gear::modding`: the window. `floating` (where the cells go, the
  lines; the prototype's `floating.js` ported), `view` (framing,
  projection, the studio stand), `paint`, `mod` (the session and its
  input), `tests`.
- `ui::gear::canvas`: a `Line` shape (a thin node turned to the line's
  angle, or one for each dash) and `Layer::Modding`, between the contents
  windows and the inspectors.
- `ui::gear::thumbs`: `want` / `of_parts`, for pictures of a fitted part
  alone (the cells and the Remove row).
- `weapon::modding`: `ModdingOpened`, `ModdingClosed`, `PartFitted`,
  `PartRemoved`, `ModdingRefused`. Poses are told by W1's
  `WeaponPartMoved`. Nothing reads them yet; no sound.

## The edit path

An edit is planned on a clone of `Items` and `Ground` and checked there,
in this order, each with its own words:

1. The interface: "Wrong interface" (also "Slot occupied", "Empty slot",
   "Out of reach" for an edit that makes no sense as asked).
2. What is required: the slot's tool ("Needs wrench set"), then what
   every part of the *proposed* tree `requires` (the part's own
   `reason`: "Needs 16 in barrel").
3. The weapon's new cells at its present origin and turn: "No space".
4. A place for what came off: "No room for the removed part".

What comes off goes, with everything fitted to it, to: the cell the
incoming part left (a swap), the two pockets, the worn pack's
compartments in order, the Ground; rows left to right. The weapon's new
footprint is taken first (the removed part is placed on the copy in
which the weapon already has it). Nothing is ever discarded: with
nowhere to go, the edit is refused.

`commit` runs `plan` again on the live inventory and swaps the planned
copy in, so tree and places change together or not at all. The window's
hover preview is the same `plan`, kept and never committed; it writes no
message and touches nothing (tested: the inventory is byte-for-byte the
same after any number of previews and refusals).

Candidates are every loose instance in reach whose interface the slot
takes: carried first, then in the bags whose contents windows are open,
then the Ground. One that cannot go on is listed with its reason. Two of
a kind are told apart by where they are ("Pockets · Right 1").

The session ends when `alive` fails: the weapon is gone, out of reach,
or no longer the root of its tree.

### Choices

- **`provides` was added beside `requires`.** The handoff asks for
  `requires` only. A requirement is a tag ("barrel_16in") with a reason;
  it is met when some part of the proposed tree `provides` the tag. Tags
  and not item IDs, as slots match by interface and not by item.
- **The tool is the wrench set** (`VEH_TOOL_WRENCH_SET`, on the upper's
  barrel slot). It is 3 x 1, so it is carried in a pack; any carried
  instance counts. The prototype's "tool roll" is this item.
- **On the Ground the weapon is not moved to make room.** W1's `settle`
  gave a grown weapon another Ground cell; the README says the footprint
  is checked "at the existing grid origin", and its "No space" exercise
  is on the Ground. The edit path follows the README. `set_state` (F11
  panel) still uses `settle`.
- **A detached upper with its barrel is three columns**, not the
  README's four: W1's data has the upper at two columns. Not changed.
- **A fitted part's own menu is Inspect only.** It comes off in the
  window.
- **Slot labels** follow the README: "Upper", "Muzzle", and the lower's
  rear rail slot is "Adapter".

## The view

The weapon is W1's assembled scene on stand 7 of the studio, drawn
orthographically into a 1260 x 840 picture stretched over the 978 x 652
view. It is seen from its left side, muzzle to the left (turned, never
mirrored), as in the grid.

Where a slot's point is drawn is computed, not read back from the
camera: `Frame::project` applies the same turn, centre and scale the
stand and the camera are given. So the line's end is on its point in the
frame the weapon is turned (no one-frame lag), and it can be tested: a
test puts the point through the stand transform and an orthographic
camera's arithmetic and compares (under a pixel at 3x; the stand is
4 km down, where f32 is good to a fraction of a millimetre).

Framing: the weapon's box is fitted to the view as it is turned (x 1.12
margin), never closer than a half-height of 0.344 m for a weapon, then
enlarged by the zoom. It is framed by the live tree, so a row tried on
does not shift it.

The cells' places are the prototype's algorithm. The prototype looks at
the right side of the rifle and the game at the left, which is the
prototype's view mirrored left to right with the pitch reversed; the
offsets and fan values in the data are the prototype's with their
horizontal sign turned, and the formula in `floating::place` is the
prototype's seen in that mirror. Cells are placed again only when the
view or a point changes; while a list is open they are pinned and only
the points follow the preview.

### Anchors

In `weapons.ron`. A slot's `anchor` (on the part that has the slot,
used while it is empty) and a part's `anchor` (in its own space, used
while it is fitted); either may name a node. The values are the
prototype's `assembly.js`, with x negated (the near side is -X here):

| Fitted part | Anchor (part space) |
|---|---|
| Upper | (-0.014, 0.043, 0.01) |
| Barrel | (-0.011, 0.010, -0.134) |
| Handguard | (-0.018, 0.035, 0.049) |
| Muzzle device | (-0.011, 0.01, -0.008) |
| Suppressor | (-0.02, 0.02, -0.02) |
| Magazine | (-0.013, 0.061, 0) |
| Pistol grip | (-0.014, 0.061, 0) |
| Front / rear sight | (-0.013, 0.008, 0) / (-0.014, 0.01, 0) |
| Foregrip | (-0.014, 0.025, 0) |
| Adapter | (-0.016, 0.022, -0.091) |
| Stock | node `socket_buttpad`, (-0.016, 0.085, -0.049) |
| Butt pad | (-0.018, 0.061, 0.004) |

Changed from the prototype: the empty-slot positions are given in the
space of the part that has the slot (the prototype gives them in the
assembly's), so they were re-derived by subtracting each owner's
`OnRoot` place; the adapter's stock slot and the stock's pad slot use
the models' own sockets (`socket_stock`, `socket_buttpad`) so they
follow the fold and the extension. These have not been looked at in the
engine and are the first thing to check (list below).

## Differences from the README and the handoff

- **Muzzle left** everywhere (Cody); the README's "muzzle right" is read
  as left.
- **Outline for clearance**: the README splits the assembled *vertices*
  into local boxes. Here each mesh's own box (from the rig) is cut into
  5 cm pieces along its length and each piece's corners are projected.
  Coarser for a mesh that is not box-like (the magazine's curve), no
  vertex data needed.
- **Pose buttons**: one for each state in the tree that has `menu`
  labels, in the tree's order (front sight, rear sight, fold, extend on
  the default rifle), not the prototype's fixed order; a part that is
  not fitted has no button, where the prototype shows it disabled.
- **Row deltas** are weight and cells (handoff), not the prototype's
  weight and ergonomics.
- **Refusals 3 and 4 have different words** ("No space" / "No room for
  the removed part"); the prototype says "No space" for both. The
  handoff asks for each its own.
- **Opening Modding closes the open inspectors**; an inspector opened
  from the window (right-click a cell, Inspect) is in front of it. The
  footer's Inspect closes the window and opens the weapon's inspector.
- **The inventory key**: where it is Tab (the default) it does not close
  the Gear screen while the window is open, because Tab goes from slot
  to slot there. Esc does.
- **No tracking** (letter spacing) on the capitals: the canvas has none.
- **Text is laid out by estimated width** (`text_width`), as elsewhere
  in the Gear screen: the "old > new unit" readout is three runs set
  end to end by estimate and may sit a pixel or two off.
- **The cell picture has no brightness filter or drop shadow.**
- **No static fallback** (handoff: not needed).

## Performance fields

`ergonomics`, `recoil`, `accuracy_moa`, `velocity_ms` are optional on
`PartDef` and unread; the four readouts show a dash. How they should
combine when there are numbers:

- **Ergonomics**: a sum over the tree of signed per-part values on a
  base the weapon gives; folding the stock a fixed penalty from the
  adapter's state.
- **Recoil**: multiplicative. The weapon gives a base; each part a
  factor (stock 0.88, compensator 0.96): percentages compound and order
  does not matter. Nothing while there is no barrel.
- **Accuracy** (MOA): the barrel's own figure, times factors from what
  changes it (a suppressor, a loose handguard). One part owns the
  number; the rest scale it.
- **Muzzle velocity**: the barrel's figure for the calibre, plus signed
  offsets (a suppressor adds a little). Later the ammunition gives the
  base and the barrel a factor by length.

So two kinds of field are wanted, an owner's absolute and a modifier's
factor or offset; the four `Option<f32>` are placeholders for that and
will want splitting when W-later fills them.

## Tests

`cargo test modding` (24) and the rest of the suite (553 in all, one
ignored as before):

- `inventory::modding`: every refusal and its words; the long barrel
  and long handguard (test-only definitions through
  `Definitions::from_repository_with`; they are not in `weapons.ron`):
  handguard refused until the barrel is on, the barrel refused without
  the wrenches, six columns with it, "No space" with the sixth taken; a
  swap into its own vacated cell; removal to pocket, pack, Ground, and
  refused with all three full; the upper off as a group and back with
  its children; poses; candidates' order and labels; reach; the item
  menu; 800 seeded random edits with nothing lost, doubled or
  overlapping and the mass unchanged.
- `ui::gear::modding`: the thirteen cells in the README's Tab order;
  side-on with the muzzle left; line ends on the camera's point, cells
  in view and apart, through side, three-quarter, end-on, reverse and
  two steep views at 0.5x, 1x and 3x; keys; preview then commit, with
  the messages; the cell menu and a refusal; pose buttons; dragging the
  window; loss of reach.

## Not done, and what to check in the game

No screenshots, no film and no frame time: by standing instruction the
handoffs are checked in tests and the game is not run for captures. The
window has therefore **not been seen running**. `docs/screenshots/34/`
does not exist. The UI guide's acceptance line ("Rotate the rifle
through side, end, reverse and steep views...") is met in tests for
projected endpoints, cell access, focus and an interrupted edit, and is
left unticked until it has been looked at.

To check, F8 a "BRN-180 default", the wrench set, a spare Triad, the
Polonium and the BCM grip:

1. Right-click the rifle: Modding is second, after Inspect. No "Remove
   part", no fold line. Dragging a part onto the rifle does nothing.
2. The window: 1280 x 760 at (320, 160); muzzle left; thirteen cells,
   Foregrip and Suppressor empty; each line ends on its part. **The
   anchors**: every line's square should sit on the near face of its
   part, the empty Foregrip and Suppressor points where the part would
   go.
3. Drag, wheel, double-click, 0. Past end-on the muzzle and butt cells
   trade sides; far-side lines are fainter; at 3x lines to points out of
   view are dashed to the edge.
4. Hover a cell (amber line), click Muzzle, hover the spare Triad
   (readouts and model change, footer says preview), move off, click it.
5. Barrel with the wrenches on the ground ("Needs wrench set"), then
   carried.
6. Remove the Upper: "Missing Upper", its slots go; fit it again.
7. The four buttons: fold makes the item 4 x 2 and the clip plays;
   refused with something in the fifth column.
8. Tab through the cells, Enter, Up/Down, Enter; Esc twice.
9. Walk away from a rifle on the ground with the window open (it
   cannot be done while Gear is open; drop the rifle from a pack and
   have something move it, or trust the test).
10. 1280 x 720: the whole window scales by two thirds.
11. Thumbnails in the cells and rows appear a moment after the window
    opens the first time (they are drawn on demand).
