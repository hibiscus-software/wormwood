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
