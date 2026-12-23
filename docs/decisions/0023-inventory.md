# 0023 — Inventory (stage 18)

The handoff names this note `0022-inventory.md`; `0022` was already taken
by `0022-ui-v3.md`, so the inventory is 0023 and the vitals are 0024.

## Asset inventory

Cody pointed at one folder of five archives: the two packs, the two
prototypes and a medical set. Triangles and bounds were read from the glTF
files and agree with each README.

| Asset folder | Scenes | Triangles | Bounds, x × y × z (m) | Maps | Item table row |
| --- | --- | --- | --- | --- | --- |
| `GEAR_PACK_RD54` | `_INV` | 4,048 | 0.413 × 0.283 × 0.149, base-centre pivot | 2K base colour, normal, ORM | RD-54 |
| | `_WORN` | 6,016 | 0.413 × 0.283 × 0.327, back-panel pivot | the same three | |
| `GEAR_PACK_BB102` | `_INV`, and `_ATACS_FG_`, `_MULTICAM_`, `_EMR_`, `_COYOTE_` | 4,828 | 0.340 × 0.560 × 0.298, base-centre pivot | one 2K base colour a finish; one normal and one ORM shared | BB-102, five finishes |
| | `_WORN`, in the same five | 4,652 | 0.373 × 0.565 × 0.504, back-panel pivot | the same | |
| `MED_DRESS_GAUZE` | `gauze` / `gauze_world` | 51,840 / 4,096 | 0.050 × 0.070 × 0.050, centred | 4K base colour, normal, ORM | Gauze bandage roll |
| `MED_DRESS_IPP1` | `ipp1` / `ipp1_world` | 58,932 / 5,612 | 0.110 × 0.030 × 0.070, centred | 4K, three | IPP-1 dressing packet |
| `MED_TOURN_ESMARCH` | `esmarch` / `esmarch_world` | 40,328 / 6,952 | 0.080 × 0.038 × 0.080 | 4K, three | Esmarch rubber tourniquet |
| `MED_SPLINT_IMPROV` | `splint` / `splint_world` | 73,760 / 11,952 | 0.300 × 0.019 × 0.040 | 4K, three | Improvised splint |
| `MED_SPLINT_KRAMER` | `kramer` / `kramer_world` (rolled) | 89,032 / 18,564 | 0.107 × 0.081 × 0.112 | 4K, three | Kramer wire splint |
| | `kramer_flat` | 89,032 | 0.600 × 0.080 × 0.012 | the same | none: a second pose, not used |

- The packs' two BB-102 nodes `Compression_Upper` and `Compression_Lower`
  are there in every scene and are left shown.
- Each medical item comes as an inspection mesh and a lighter "world
  pickup" mesh on the same maps. The inspection mesh is the inventory scene
  (cells, inspector); the world mesh is what lies on the ground. The packs
  have no separate world mesh and lie as their inventory scene.
- The medical archive's folder is `assets/wormwood/` with shared `maps/`;
  it is split into one folder an item id on import.
- **No asset, so no definition:** the steel jerrycan, the M-8V oil tin, the
  spark plug set and the canvas tool roll. They exist only as reduced
  preview meshes inside the drag-and-drop prototype's HTML, whose README
  says to keep the original project textures for production. Of the medical
  table only the five rows above have assets.
- No asset was found without a table row.

## Pick-up clip candidates

Read from the two Quaternius libraries in `assets/source/animations/`
(`UAL1.glb`, 120 clips; `UAL2.glb`, 134 clips).

| Library | Clip | Length (s) | Note |
| --- | --- | --- | --- |
| UAL1 | `PickUp_Table` | 0.833 | standing reach to table height; nearest to the 0.7 s asked for |
| UAL1 | `PickUp_Kneeling` | 1.933 | goes down on a knee: moves the legs, too long |
| UAL1 | `Interact` | 2.000 | a standing reach forward, long |
| UAL1 | `Crouch_Enter` / `Crouch_Exit` | 0.833 / 0.833 | legs only |
| UAL2 | `Chest_Open` | 1.367 | both hands, bent over |
| UAL2 | `Farm_Harvest` | 2.500 | bends to the ground, long |
| UAL2 | `Consume` | 1.333 | for using an item, later |
| UAL2 | `Bandage_Loop` | 0.667 | for dressing a wound, later |

## How the assets are kept

- `tools/items/import_items.py <folder>` unpacks Cody's archives, untouched,
  under `assets/source/items/` (local) and writes each scene to
  `assets/models/items/<ITEM_ID>/` **with no linked image**: every material
  names its maps in `extras` (`base_color`, `normal`, `orm`), as the
  character files do, and `character::materials` binds
  `assets/textures/items/<ITEM_ID>/<map>.<tier>.ktx2` at the texture
  quality tier. A glTF loader would otherwise load the PNGs it links.
- The maps are jobs `item_*` in `assets/textures/compress.ron`: BC7 sRGB
  base colour, BC5 normal, BC7 ORM, full mip chains. Ultra is the source
  size (2048 for the packs, 4096 for the medical items); the packs' High is
  also 2048, since they fill the inspector.
- Unlike the characters' ORM, an item's ORM has real metal in blue (the
  Kramer splint's wire, buckles); the item files keep `metallicFactor: 1`.
- Models and KTX2 files are committed through LFS (about 550 MB of
  textures), as the handoff asks: the sources are Cody's and not public, so
  a clone could not rebuild them. Recorded as an exception in `CLAUDE.md`.
- The MultiCam and A-TACS FG base colours are gitignored. A finish is
  "present" when its scene file and its base colour are on disk
  (`Definitions::load`); a finish that is not is left out of the spawn
  panel.
- The medical archive keeps all its items in one folder with shared
  `maps/`; the import gives each item id its own folder. `kramer_flat` is
  not imported.

## World items

- `Items` (a resource) is the authority: it says which instances are in
  the world. `inventory::world` gives each of those a body and removes the
  body of any that has gone elsewhere, every time `Items` changes, so a
  move can never leave a body behind or an instance without one.
- A body is a box collider from the model's bounds (read from the glTF
  accessors when the definitions load; no side thinner than 2 cm), mass the
  instance's loaded weight, dynamic, and it sleeps once settled (Avian's
  default).
- A new collision layer, `GameLayer::Item`: items rest on the terrain and
  on props and lie on each other; the player's capsule and its movement
  queries do not see them, so items never push or trip the player.
- The medical items lie as their lighter "world" mesh; the packs as their
  inventory scene.
- A drop is placed 1 m in front of the holder at chest height (0.78 of
  the eye height), facing the way the holder looks. Numbers in
  `assets/data/inventory.ron`.
- **Ground.** Each holder has a `Ground`: the world items within 2 m of
  its eyes, each with the cell of the 8 × 18 grid it was given. An item
  coming into reach takes the first free place in row order (nearest
  first); it keeps that cell while it stays in reach and loses it when it
  leaves, or when it is taken. Dropping onto a chosen Ground cell gives the
  item that cell. Reach is membership of `Ground`: nothing outside it can
  be acted on.

## Picking up (steps 5 and 6)

- F asks the inventory for the same action the Gear menu offers (`Take`,
  or `Equip` for a pack when none is worn; with one worn it opens Gear).
  The item enters the inventory at the contact (half way through the
  0.7 s), not at the press; the inventory checks reach and room again then.
- The look finds the item its ray hits, or the one it passes within
  `aim_slack` (0.15 m) of: a dressing packet in grass is thinner than the
  crosshair.
- The motion is procedural, not a clip. UAL1 `PickUp_Table` (0.83 s) is the
  nearest clip, but it is a table-height reach and is not in the retargeted
  set; no node of the graph uses a mask yet, and a masked one-shot is stage
  12's work. Instead the stance is asked down (`Stance::stoop`, so the
  capsule, the eye and the legs' crouch blend follow as for any crouch), and
  `character::animation::reach` bends the spine and turns the right arm
  onto the item in `AnimationStages::Procedural`. How deep depends on how
  low the item lies; prone, only the arm goes out.
- `HandTargets` does not exist. `player::interact::pick_up_hand_target` is
  the hook: it says where the hand goes and how far it has got, and feeds
  the procedural reach today.
- While it lasts the body goes no faster than a walk (`Locomotion::busy`)
  and a second press is ignored. All numbers are in
  `assets/data/interact.ron`.

## Pack names and sizes (Cody, during stage 18)

These replace the handoff's figures.

- `GEAR_PACK_BB102` is the "WARTECH Berkut BB-102 backpack"; its full name
  carries the finish in brackets, as "WARTECH Berkut BB-102 backpack
  (A-TACS FG)" (`ItemDef::full_name`). Its short name is "Berkut BB-102".
  It holds one compartment, four cells by five: 20 cells.
- `GEAR_PACK_RD54` is the "RD-54 Airborne Assault Backpack", short name
  "RD-54". It holds one compartment three cells wide and four tall: 12
  cells.
- The footprints the packs take up as items (3 by 4 and 3 by 3) are
  unchanged.
- Reach (2 m, `inventory.ron`) is measured from the chest, not the eyes:
  from the eyes, something on the ground half a metre to one side of the
  feet was already out of reach.

## Item pictures and names on tiles (Cody, during stage 18)

- A picture shows the item's broadest side: something lying flat (a
  dressing packet) is turned to show its face, not its edge. A stick (four
  times longer than wide: the improvised splint) is laid from the top left
  corner of its cells to the bottom right and not tilted, so it fills them.
  Everything else is stood the way its cells run and tilted a little
  (`ui/gear/thumbs.rs`).
- Every item in a cell carries its short name (`label`) in capitals at the
  top right, at 11 px on tiles too small for the prototype's 13 px name.
  The prototype names only tiles larger than 82 px.
- One cell size on the whole screen, 56 px: the worn pack's grid, the
  pockets, the special slots, the Ground and Quick Use. The prototype drew
  them at 46, 52, 66 and 65; 56 sits between the pack's old size and the
  Ground's, so a large pack will not crowd the Carried column. The Ground
  is still eight cells wide, now 448 px in the middle of its column, with
  fourteen rows in view. A pack too wide for its column at 56 px would be
  drawn smaller (`layout::measure`); neither pack is.
- Only a really flat thing is turned face-on (its thinnest side under 0.6
  of the next): the Kramer roll and the gauze are seen from the side, as
  they stand.
- Pictures are drawn at 112 px a cell, twice what a cell shows, and the
  studio's lamps are set so white cloth is not burnt out (about 3,100 lux
  is white at the camera's default exposure).

## Item menu and contents windows (step 8)

- The action glyphs and the three vitals marks are drawn by
  `tools/ui/gen_ui_textures.py` (white on clear, tinted when drawn), like
  the rest of the UI pack.
- A contents window uses the same 56 px cell as every other grid, so it is
  as wide as its pack needs (330 px at least) rather than the prototype's
  418 px with 62 px cells. It offers Inspect, Equip and Drop of its pack.
- A window hides what is under it from the pointer: tiles, grids and
  slots. A box begun on the panel leaves out tiles a window covers.
- A dropped thing is put 0.7 m ahead and 0.6 m below the chest
  (`inventory.ron`). At 1 m ahead and chest height a pack tumbled to about
  2.07 m from the chest, just out of the 2 m reach, and vanished from the
  Ground the moment it was put down.

## Inspector (step 8)

- The item is drawn live on the studio's second stand, into a 1308 by 820
  picture (twice the 654 by 410 it is shown at), only while the inspector
  is open; closing it removes the item, the camera and the lamps.
- It is framed by its longest diagonal, so it stays in view however it is
  turned. Flat things start face-on, as in their cell pictures.
- The third figure is Storage for a pack, what is left for an item that
  is used up, else the definition's `detail`, else its type.
- The inspector takes every press while it is open; a press outside it
  closes it. An action from it closes it, except changing how the item is
  packed.

## Worn packs (step 9)

- `character::wearables` gives every character a pack mount: an entity on
  `socket_back`, at the socket itself. `player::body::pack` hangs the worn
  scene of the pack the inventory says is worn on it. `character` knows
  nothing of the inventory or the player.
- A pack has one worn scene for each body (`_M_WORN`, `_F_WORN`; `worn` in
  the item files is a map by the body key of `characters.ron`). Cody had
  the packs refitted on the pilot bodies and their shirts (the pack fit
  patch, 2026-12-22): the bag and its shaped straps are baked relative to
  `socket_back`, so the scene hangs there with no offset, turn or scale.
  A body with no scene of its own shows no pack.
- Before the patch one worn scene served both bodies, hung on
  `BB102_Socket` with a per-body offset and its straps wrapped onto the
  body at load. That never made the straps lie on the shoulders; the wrap
  and the `pack_fits` table are gone.
- The pack is rigid: it follows `spine_04` and does not bend with the
  chest or the arms. The patch checked it against the bind and standing
  poses only.
- The patch also carries preview scenes with the pilot bodies in them
  (`Preview_*`, `Pilot_*.bin`). Those are not brought in: they are
  MetaHuman meshes and the game has its own.
- The BB-102's compression straps are nodes of their own; the shoulder
  straps are still part of the bag's mesh, so the first-person camera
  draws none of the pack (it is on the own-head layer: the lights and the
  free-fly camera draw it). The handoff wanted the straps seen in first
  person; that needs them as a separate node.

## Captures (step 14)

Skipped at Cody's word (2026-12-23): he had seen the screen and the packs
in play and did not want the capture batches run. So `docs/screenshots/18/`
does not exist, no film was watched in motion for this step, and the cost
of the Gear screen and of the inventory and vitals systems was not
measured against the 0.5 ms and 0.05 ms budgets. The scripts that make
them are kept: `tools/film/stage18.py` (films) and
`tools/film/gear_shots.py` (each Gear state beside its prototype picture).
