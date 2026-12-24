# 0036 — The rifle pilot in the game (handoff 11c)

The nine rifle takes, ten finger poses and the grips of pilot 03
(`target/player_motion/pilot3/`, see 0032-rifle-pilot) are in the game's
data, play on the male character with the rifle in his hands, and can be
stepped through in the F5 panel. Nothing fires, reloads or binds a key;
the hand solver is handoff 12.

The pilot was imported as built (Cody, 2026-12-24): no hand-edited
`.blend`. The split archive `Wormwood_Player_Motion_V3_Pilot_Round3.zip`
holds the same 147 files, byte for byte.

```
python tools/player_motion/import_pilot.py . [<pilot folder>]
```

## What the importer writes

| File | What |
|---|---|
| `assets/animations/character/rifle.glb` | the nine takes on the 101 contract joints |
| `assets/animations/weapons/brn180/handling.gltf` | the rifle in the right wrist's space and its moving parts, per take |
| `assets/data/player_motion.ron` | per take: length, loop, layer, hold it plays over, events, contact windows, the chest track, the view |
| `assets/data/hand_poses.ron` | the ten finger poses and the limit table they were checked against |
| `assets/data/grips/brn180.ron` | per take and hand: wrist frames in rifle space, finger pose weights, contact windows; the pouch socket; the fitted poses |

It is deterministic (two runs, identical bytes) and leaves
`locomotion.glb` untouched: `tools/retarget_animation` was given the
joint maps as a parameter and key times per clip, and still writes the
locomotion set byte for byte as before.

## Retarget

- The pilot has 52 joints under Mixamo names whose rest orientations are
  the contract's. Three contract joints it lacks (`spine_02`, `spine_04`,
  `neck_02`) turn with the joint below. That is the only correction.
- Largest line-up error of a joint: 0.575°. Key joints sit 9.1 to 10.0 mm
  from the pilot's relative to the pelvis: the game body's spine is shaped
  a little differently and the upper body rides on it rigidly.
- The left wrist is 1.26 to 1.56 mm, 0.06°, from the pilot's grip frame
  in every take. The right is exact: the rifle is placed from it.
- No joint but the pelvis has a translation track, so no bone changes
  length. A test checks the written file.
- Keys are frames at 30 a second except the last, which is at the take's
  stated length (0.33, 1.33, 1.37, 1.15, 0.46 s). The pilot's own key
  times are kept.

## How a take is laid on the body

- The takes are clips under the same blend node as the locomotion. An
  upper-body take is masked off the pelvis and legs. While it is in, the
  locomotion's weights are scaled to a floor of 1e-4: Bevy normalises a
  blend by relative weight, so the legs are still wholly the
  locomotion's and the upper body is the take's. `ProneSight` is not
  masked. A headless test runs Bevy's own blend to hold this.
- A take was made on a pelvis that stood still. Each carries `chest`:
  the top spine joint's rotation in the character's space, frame by
  frame. After the clips are applied the spine is turned, shared evenly
  over its five joints, until the chest is there. Arms, head and rifle
  ride on the chest. Without it the sight line swings up to 15° off the
  view while walking (beyond the constant turn below).
- The pilot's sighted holds aim about 20° left of where its hips face
  and cant the rifle about 2°. That turn is folded into `chest`, so in
  the game the sights point where the body faces, upright. A handling
  take uses its hold's turn. The prone hold is turned about the upright
  only, into the whole body; its 5° of pitch and cant go to the view.
- Sighted takes carry `view`: the eye in the head joint's space and the
  view's sway. The eye is placed from the rifle, not from the pilot's
  head: where the pilot's camera is from the rifle is what makes a sight
  picture, and the game's head is 9 mm from where the pilot's would be.
  (The first import carried it on the head and was 6.1 mm off the sight
  line; its report printed metres as millimetres and hid that. The
  measurement test found it.) In first person the camera goes to that
  eye and takes the sway, by as much as the take is in.
- One clock, the character's rifle layer, runs the body and the rifle.
  It moves on in `Update`, before the item models, so the parts are
  never a frame behind the hands.
- Events are sent as `RifleEvent` (character, take, event name) when a
  take's time passes them. Nothing reads them yet.

## The rifle

- `weapon::held`: the model is a child of the right wrist joint, placed
  by the parts file's root track. Its parts are overridden by name and
  by channel (`PartModel::hold`), over their own states, so fitted parts
  follow.
- The review's rifle is the build of `WPN_AR_BRN180` with both sights
  raised, as the pilot had it (`states` in `player_motion.ron`). It is
  nobody's item.
- Pilot and game part meshes coincide (0.000 mm); bolt travel 73 mm in
  both.
- The pilot's `SafeOff` turns the selector 70° the opposite way about
  the rifle's X to the game's own `Selector_Fire` clip (90°). The
  pilot's motion is kept, because the thumb follows it. One of the two
  needs to give when the weapon logic arrives.
- When a take ends its parts go back to the rifle's own states: the
  magazine taken out is in again. That is the missing weapon logic.

## Measured in code

`src/weapon/measure.rs` poses the male body from the files the game
plays, the way the game lays them, and measures. Run
`cargo test measure -- --nocapture`.

| | Standing | Walking forward |
|---|---|---|
| `Sight`: sight line off the view | 0.000° | 0.000° |
| `Sight`: rifle rolled in the view | 0.000° | 0.000° |
| Eye off the sight line | 0.07 mm | 0.07 mm |
| Eye behind the optic point | 98.5 mm | 98.5 mm |
| Right eye to the rear sight | 103.8 mm | 103.8 mm |
| Butt pad to the right shoulder joint | 106 to 114 mm | 106 to 114 mm |
| Left wrist to its grip frame, worst take (`Cycle`) | 1.56 mm | 1.56 mm |
| Right wrist to its grip frame | 0.00 mm | 0.00 mm |
| The eye moves over (x, y, z) | 27 x 11 x 20 mm | 74 x 58 x 21 mm |

`CrouchSight` is the same on the line; crouch-walking the eye moves over
106 x 63 x 13 mm.

Not measured: the rifle and hands against the clothed body, which needs
the skinned mesh. The pilot measured that on its own body (peak
stock-body depth 4.98 mm in `Sight`), and the retarget moves the upper
body rigidly by about a centimetre. Frame cost of the layer was not
measured: no capture runs this stage.

## Known limits, for handoff 12

- Looking up or down leaves the sights: the rifle points where the body
  faces, level. The review's camera row levels the view when it goes to
  first person.
- Walking, the hold keeps its aim but rides the hips: the view sways
  74 mm side to side and bobs 58 mm.
- Between two holds the arms blend joint by joint, so the left hand is
  off the rifle while one gives way to the other (about half a second).
- Going to `ProneSight` from a standing hold, the legs go to the take at
  once.
- The takes load on the female body: every joint they key is in her
  file (a test checks it). They were not fitted to her proportions.
