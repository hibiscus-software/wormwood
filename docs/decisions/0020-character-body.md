# 0020 — Character body in the world (stage 10)

The player has a MetaHuman body where the stage 01 capsule was: it casts a
whole shadow, wears its garment and is seen from first person. Nothing
moves yet (stage 11) and skin, eyes and hair are shaded as plain PBR (stage
14). Everything below was measured at 1920×1080, the resolution Cody plays
at, not at the handoff's 1440p.

## One file per part and reach

The converter no longer writes one `<name>.glb`. Each part is two files:

```
assets/models/character/<name>/<part>.near.glb   LOD0
assets/models/character/<name>/<part>.far.glb    LOD1 and LOD2
```

Parts: body, head, hair, brows, beard, moustache, garment. Every file
carries the whole 101-joint skeleton; the engine binds every part to the
body's skeleton by joint name and removes each part's own copy. A
character that will only be seen far away loads the far files alone:
1.1 MiB of morph data with three targets (blink left and right, jaw open)
against 100.5 MiB.

Body nodes named `<Part>` are the skin that shows with the garment on;
`<Part>_under` is the skin under the cloth, hidden while it is worn. The
body files also carry the nine sockets and a two-key clip, `stand`.

**A file is only ever loaded whole.** Asking Bevy 0.20.1 for one labelled
piece of a glTF file that is already loaded (its scene, later its clip)
loads the file again, and the spawner then despawns and respawns every
scene made from it. A body respawned that way leaves the head, hair and
garment bound to joints that no longer exist, and they are drawn in the
rest pose at the world's origin. This showed in about half the runs and
looked like a level-of-detail fault for a long time. `CharacterPart` now
holds the `Handle<Gltf>` and takes the scene and the clip out of it.

## Textures

Shared by every character, built once from `pilot_male`
(`assets/textures/character/shared/`): the teeth maps and the eye normal,
which are byte for byte the same. Per character: everything else,
including `eye_BaseColor` (97% of its pixels differ between the two) and
the lashes.

Two maps are new. `eye_BaseColor` has a grey iris: its colour is a
material parameter. `body_TintMask` keeps palms, soles and nails out of
the skin tint.

## Measurements, not constants

`BodyMeasurements` is read from the body file's rest pose before the
player exists (loading waits for it). Nothing in `player/` holds a body
number.

| | pilot_male | pilot_female |
| --- | --- | --- |
| height | 1.803 m | 1.640 m |
| eyes, up / forward | 1.688 / 0.103 m | 1.542 / 0.075 m |
| neck pivot (`neck_01`), up | 1.512 m | 1.392 m |
| shoulder width | 0.378 m | 0.251 m |
| hip height | 0.926 m | 0.887 m |
| knee height | 0.495 m | 0.453 m |
| capsule, radius × height | 0.350 × 1.803 m | 0.232 × 1.640 m |
| step height | 0.450 m | 0.412 m |

- Capsule radius = 0.926 × shoulder width, which gives the male body the
  stage 01 radius of 0.35 m. The female preset's shoulders really are that
  narrow (joint to joint), so her capsule is slim.
- Step height = 0.91 × knee height, which gives the male body the stage 01
  step of 0.45 m.
- The controller tests run for both bodies and pass unchanged.

## First person

- **Eye point.** The camera sits at the eyes and pitches about the base of
  the neck, not about itself: `neck + R(pitch × 0.6) × (eye − neck)`. With
  the pivot at the head joint the chest filled the view looking down; with
  this one the feet show past it. The body does not bend with it yet.
- **Near plane 0.03 m** (was 0.05), so the chest does not clip looking
  straight down.
- **Head hiding.** Bevy 0.20 has no shadow-only switch on a mesh. A light
  draws into its shadow maps whatever is on one of the light's own render
  layers; a camera draws only its own. So the head of the player's body
  (head, eyes, teeth, lashes, hair, brows, beard) leaves layer 0 for layer
  6, the sun, the moon and the lightning light are on 0 and 6, and the main
  camera is on 0 alone in first person. In free-fly it adds layer 6 once it
  is 0.5 m from the eye point, since it starts inside the head. The shadow
  keeps its head throughout.
- **Standing pose.** The bind pose is an A-pose. The body files carry
  `stand` (arms down), played on a loop. A character is hidden until its
  pose has landed, three frames after it is put together.

## Colour

`CharacterColours` on a character: skin tint, iris at the pupil and at the
rim, and a colour for each hair part. They go into a material extension
(`shaders/character/colour.wesl`); each character has its own copies of
the materials that take them.

Known limits, for stage 14: the tint is on the body only, so a tint other
than white shows a seam at the neck; the underwear baked into the body
map takes the tint too; the garment has no colour map (two flat colours
from `characters.ron`).

## Levels of detail

Three levels, handed over at 8 m and 25 m (`lod` in `characters.ron`),
each dithered into the next over the last 1.5 m with Bevy's
`VisibilityRange`, so nothing pops. The player's own body is held at its
first level. `CharacterLod` on a character holds any level.

## Weather

Light needs nothing: the sun and moon with their cloud shadow maps, the
sky's image-based light and the lightning light reach a character through
Bevy's lighting, and the fog is laid over it by depth. Rain is told:
every mesh of a character carries `RainCover`. `mark_cover` used to
replace an entity's render layers; it now adds its layer to them, or the
player's head would have come back into the first-person view.

## Pack socket

`BB102_Socket` hangs on `spine_03` on both bodies:

| | in the body (left, up, forward) | from `spine_03` |
| --- | --- | --- |
| pilot_male | 0.000, 1.218, −0.085 m | 0.101, 0.129, 0.000 m |
| pilot_female | 0.000, 1.138, −0.039 m | 0.090, 0.072, 0.000 m |

Unrotated against the body on both. The female socket is 0.080 m lower
and 0.046 m nearer the body's axis.

**There is no RD-54 or BB-102 model** in the repository or on this
machine, so no pack was hung and no pack offset could be measured.
`WORMWOOD_CHARACTER_PACK=<model>` hangs any glTF file on the socket,
unfitted, for when there is one; it was tried with a plant model.

## Debug

- F5 opens the character panel (`character/debug`): character, garment,
  level of detail, own head, skeleton, skin tint, eye colour, and the
  measurements. F4 and F5 share the arrow keys, so opening one closes the
  other (`input::OpenPanel`).
- `character/` does not know the player. The panel acts on whatever
  carries `Inspected`; the player puts that on its body, follows a change
  of `Character` on it, and reads `DrawHead`.
- `debug/character.rs` has the capture switches (test characters, morphs,
  colours, level, bare, pack, panel, skeleton, head, switch, none).
- The capture tool placed a storm and a held flash on fixed frames of the
  run. Loading now takes longer than that, so both are counted from the
  frame the camera exists.

## Budgets (1080p, vsync off, 13:00, scattered cloud)

Mean frame time over 1200 frames, the player's body there and removed:

| tier | level view, with / without | looking down 60°, with / without |
| --- | --- | --- |
| Low | 7.09 / 6.68 ms | 5.18 / 4.82 ms |
| Medium | 9.44 / 9.29 ms | 7.28 / 7.07 ms |
| High | 17.53 / 17.35 ms | 13.12 / 12.91 ms |
| Ultra | 27.09 / 26.63 ms | 20.39 / 20.12 ms |

The body costs 0.15 to 0.46 ms a frame.

Memory on the GPU for one character:

| tier | pilot_male textures | pilot_female textures |
| --- | --- | --- |
| Low | 4.7 MiB | 4.5 MiB |
| Medium | 18.8 MiB | 18.2 MiB |
| High | 75.3 MiB | 72.7 MiB |
| Ultra | 301.3 MiB | 290.7 MiB |

Morph data does not follow the tier: 100.5 MiB for pilot_male (LOD0 99.4,
LOD1 1.1) and 62.5 MiB for pilot_female (61.8, 0.7), 40 named targets.
Triangles at the first level with the garment: 200,815 and 179,623.

**The two 8192 body maps were left as they are.** `body_Normal` and
`body_ORM` are 85.3 MiB each at Ultra. Capped at 4096 they would be
21.3 MiB each: 128.0 MiB less for each body, 301.3 to 173.3 MiB for
pilot_male and 290.7 to 162.7 MiB for pilot_female. Ultra only; High
already uses 4096.

## For stage 11

- 101 joints, named as the Unreal 5 mannequin names them (`pelvis`,
  `spine_01` to `spine_05`, `neck_01`, `neck_02`, `head`, `clavicle_l`,
  `upperarm_l`, `lowerarm_l`, `hand_l`, `thigh_l`, `calf_l`, `foot_l`,
  `ball_l`, the twist joints, fingers with metacarpals), plus toes and
  `eye_l`, `eye_r`.
- There is no `root` joint and there are no IK joints: `pelvis` is the
  root. A clip with root motion on `root` has nowhere to put it.
- Proportions are each MetaHuman's own, not the mannequin's, and differ
  between the two bodies. Mannequin clips need retargeting.
- Y up, facing +Z, metres. The bind pose is an A-pose.
- The only place that knows a joint's name is `character/skeleton/mod.rs`
  (`Bone`); `CharacterSkeleton` on a character gives the entity of each.
- `skeleton/pose.rs` plays `stand` through an `AnimationPlayer` on the
  body's animation root with a one-clip graph. Stage 11 replaces that
  graph; nothing else writes to the joints.
- The camera's pitch about the neck is worked out, not animated: the head
  and spine do not follow the view yet.
- Parts other than the body have no joints of their own after assembly, so
  one animated skeleton moves everything.

## Corrections in stage 11

**The female shoulder width is right; the capsule made from it was not.**
Both bodies are measured between the same joints, `upperarm_l` and
`upperarm_r`, read from the body file's rest pose. Those are the centres
of the shoulder joints, which lie inside the body, so the figure is
narrower than a shoulder breadth taken on the skin or on the bone ends:

| | pilot_male | pilot_female |
| --- | --- | --- |
| shoulder joints apart | 0.378 m | 0.251 m |
| skin across the shoulders at joint height | 0.596 m | 0.447 m |
| joint inside the skin | 0.087 m | 0.073 m |
| clavicle length (`clavicle` to `upperarm`) | 0.178 m | 0.120 m |

The joints sit in her mesh as they sit in his, so the skeleton fits the
body and the converter did not move them. 0.447 m across the skin is an
ordinary adult woman; the preset is narrow in the frame (short clavicles),
not mis-measured. Her preset also asks for 1.66 m and the body built is
1.640 m.

What was wrong was making the capsule from that number: it gave her a
capsule 0.464 m wide against 0.700 m for him. **The radius (0.350 m) and
the step (0.450 m) are now the same for every body** and live in
`assets/data/movement.ron` (`player::Movement`); `BodyMeasurements` no
longer makes either. Capsule height and eye height stay each body's own:

| | pilot_male | pilot_female |
| --- | --- | --- |
| capsule, radius × height | 0.350 × 1.803 m | 0.350 × 1.640 m |
| step height | 0.450 m | 0.450 m |

The crate test's bar went from 3.0 m to 2.0 m: the crate tumbles off the
player's line and the distance it covers varies with body height in no
order (3.1 to 5.6 m), so 3.0 m was passed by chance.

**Pack.** There is still no `GEAR_PACK_RD54_WORN` (or any RD-54 or BB-102
model) under `assets/`, so no pack offsets were measured.

**Resolution.** The budgets above were taken at 1920×1080, which is what
Cody plays at; stage 11's numbers are taken there too, not at the
handoff's 1440p.
