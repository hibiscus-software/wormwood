# Animation credits

Every clip in `assets/animations/`. The clips are built by
`tools/retarget_animation` from untouched sources under
`assets/source/animations/` (fetched by `tools/retarget_animation/fetch.py`).

## Source

**Quaternius, Universal Animation Library and Universal Animation Library 2**
— https://quaternius.com/packs/universalanimationlibrary.html,
https://quaternius.com/packs/universalanimationlibrary2.html. Licence: CC0
1.0 Universal (public domain dedication). Made by hand in Blender, not
motion capture. "UAL1" and "UAL2" below.

## What was changed, for every clip

Retargeted from the library's 65-joint rig (T-pose) to the project's
101-joint character rig (A-pose): rotations for every joint, translation
for the pelvis only. Travel on the source's `root` joint left out (in
place). Pelvis motion scaled to leg length and set each frame so that
ground contact matches the source. Twist joints given their share of limb
twist. Loops closed and, for strides, started where the left foot comes
down. Speeds measured from the planted feet.

## `character/locomotion.glb`

| Clip | Source clip | Further changes |
| --- | --- | --- |
| `idle` | UAL1 `Idle_Loop` | |
| `walk_f`, `walk_fl`, `walk_l`, `walk_bl`, `walk_b`, `walk_br`, `walk_r`, `walk_fr` | UAL2 `Walk_Fwd_Loop`, `Walk_Fwd_L_Loop`, `Walk_L_Loop`, `Walk_Bwd_L_Loop`, `Walk_Bwd_Loop`, `Walk_Bwd_R_Loop`, `Walk_R_Loop`, `Walk_Fwd_R_Loop` | |
| `jog_f`, `jog_fl`, `jog_l`, `jog_bl`, `jog_b`, `jog_br`, `jog_r`, `jog_fr` | UAL1 `Jog_Fwd_Loop`, `Jog_Fwd_L_Loop`, `Jog_Left_Loop`, `Jog_Bwd_L_Loop`, `Jog_Bwd_Loop`, `Jog_Bwd_R_Loop`, `Jog_Right_Loop`, `Jog_Fwd_R_Loop` | |
| `sprint` | UAL1 `Sprint_Loop` | |
| `turn_l`, `turn_r` | UAL1 `Turn90_L`, `Turn90_R` | |
| `crouch_idle` | UAL1 `Crouch_Idle_Loop` | |
| `crouch_walk_f`, `crouch_walk_fl`, `crouch_walk_l`, `crouch_walk_bl`, `crouch_walk_b`, `crouch_walk_r`, `crouch_walk_fr` | UAL1 `Crouch_Fwd_Loop`, `Crouch_Fwd_L_Loop`, `Crouch_Left_Loop`, `Crouch_Bwd_L_Loop`, `Crouch_Bwd_Loop`, `Crouch_Right_Loop`, `Crouch_Fwd_R_Loop` | |
| `crouch_walk_br` | UAL1 `Crouch_Bwd_L_Loop` | Mirrored left to right (the library's `Crouch_Bwd_R_Loop` does not loop) |
| `prone_idle` | UAL1 `Crawl_Idle_Loop` | |
| `crawl_f`, `crawl_b`, `crawl_l`, `crawl_r` | UAL1 `Crawl_Fwd_Loop`, `Crawl_Bwd_Loop`, `Crawl_Left_Loop`, `Crawl_Right_Loop` | Speed as the library states it |
| `stand_to_prone`, `prone_to_stand` | UAL1 `Crawl_Enter`, `Crawl_Exit` | |
| `crouch_to_prone` | UAL1 `Crawl_Enter`, `Crouch_Idle_Loop` | Made in the tool: `Crawl_Enter` from where the pelvis passes crouch height, eased out of the crouched pose |
| `prone_to_crouch` | as `crouch_to_prone` | Made in the tool: `crouch_to_prone` played backwards |
| `jump_start`, `air` | UAL1 `Jump_Start`, `Jump_Loop` | |
| `sit_idle` | UAL1 `Sitting_Idle_Loop` | The placeholder for every seat of a vehicle (handoff V4) |
| `land_bend` | UAL1 `Jump_Land`, `Crouch_Idle_Loop` | Made in the tool: `Jump_Land` slowed to 1.6 times its length and sunk towards the crouched pose (a heavy landing), then stored as an additive clip: each joint's turn, and the pelvis's distance, from the standing pose the landing ends in. The game lays it over the pose, as much of it as the fall was hard |

## `character/rifle.glb`

**Source:** the BRN-180 motion set, round 2 (`Wormwood_BRN180_Bevy_R2.zip`,
handoff 12c, decision 0058): 37 takes that Cody's modelling agent made in
Blender on the pilot's rig, from Cody's `CHAR_MALE_01` character and
BRN-180 models, and that Cody reviewed on 2026-12-26. Not from a library
and not motion capture. Licence: the project's own. The set's archive,
its `.blend` and its build scripts stay local; only motion is taken from
it. It replaces the nine takes of pilot round 3.

**What was changed, for every clip** (`tools/player_motion/import_pilot.py`):
retargeted with the stage 11 retargeter from the set's 52 joints to the
101 of the character rig, by the joint map of `pilot_maps.py`: rotations
for every joint, translation for the pelvis only. A joint of the spine or
neck that the set lacks turns with the joint below it. Keys kept as
they are (30 a second), not sampled afresh. Events keep the game's names
(`pilot_maps.EVENTS`), with `look` and `eject` added where the set has
them as contacts.

| Clip | Further changes |
| --- | --- |
| `Ready`, `Sight`, `CrouchSight`, `ProneSight`, `Patrol`, `SprintHold`, `FoldedHold`, `BoltBackHold`, and each again as `_Bare` (no foregrip) | Loops closed; `ProneSight` and `ProneSight_Bare` are turned as a whole about the upright so that the sight line is the way the body faces |
| `SightShot`, `AimIn`, `AimOut`, `PatrolIn`, `PatrolOut`, `Raise`, `Lower`, `FromBack`, `ToBack` | |
| `MagOut`, `MagIn`, `MagOutDrop`, `Cycle`, `BoltRelease`, `MagCheck`, `ChamberCheck`, `StockAdjust` | |
| `SafeOff`, `SafeOff_SemiToAuto`, `SafeOff_AutoToSemi`, `SafeOff_SemiToSafe` | |

## `weapons/brn180/handling.gltf`

The same 37 takes, as what the rifle and its parts do in each: where
the rifle is in the right hand, and the nodes of the game's own BRN-180
parts that move (magazine, magazine release, bolt group and charging
handle, trigger, selector). Source and licence as `character/rifle.glb`.
Each track is carried from the pilot's node to the game part's node at
the same place, in the space of that node's parent.
