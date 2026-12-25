# 0021 — Locomotion and stance (stage 11)

What stage 11 built and why it is shaped the way it is. The clip sources
are in `0037-animation-sources.md`, the order of a frame in
`0038-update-order.md`; this note is the rest.

## One stance value

`Stance.height` runs from 0 (standing) to 1 (the lowest crouch) and
everything follows it: the capsule's height, the top speed, the blend
between the standing and the crouched strides, the eye. `Posture` says
what the body is doing with itself (upright, going prone, prone, getting
up, in the air). Prone is a posture, not a stance below the crouch: its
shape is a different one (a capsule lying along the body), so it cannot
be reached by shrinking the upright capsule.

- The player's transform is the point under the feet. The capsule stands
  on it (`BodyShape`), so changing its height never moves the feet and
  nothing else has to know how tall the capsule is.
- The stance moves by a critically damped follow (`change_time` in
  `movement.ron`): a wheel step is a small ease, not a snap.
- Rising is checked first (`Clearance`): a thin ball is cast up from the
  top of the capsule and the body rises only as far as fits. Under a low
  roof the stance stays where it is and goes up when there is room
  **only if the player asks again**; nothing stands the body up by itself.
- Going prone and turning while prone are checked the same way, against
  everything but the terrain itself.
- Prone lies on the ground's own slope (`Lie`): four rays under the chest,
  legs and sides give the plane the body is laid on.

## Keys

`C` tapped goes between standing and the last crouch height; `C` held
with the wheel moves one of `stance.steps` steps (6) and letting go of
`C` after scrolling is not a tap. `X` is prone, Caps Lock the slow walk,
Shift the sprint (forward only, standing only: it stands the body up).
Space jumps standing, stands up crouched, rises to a crouch prone. All
through `input::Actions` and rebindable. **The wheel is read only while
`C` is down**; the bare wheel stays free for stage 13.

## Speeds

All in `assets/data/movement.ron`. The top speed is interpolated between
the standing and the crouched speed by the stance (`stance_curve` bends
it), scaled for backward and sideways movement and for slopes, and by a
heavy landing while it lasts. Forward pace at the seven stance steps on
the male body: 3.36, 2.82, 2.47, 2.21, 1.87, 1.57, 1.29 m/s; sprint 6.35,
slow walk 1.49, crawl 0.69.

## Animation: Bevy's own graph, driven by hand

One `AnimationGraph` for every character: all pose clips under one blend
node, and one additive node above it for the landing's knee bend. No
state machine and no transitions: every frame the driver
(`character::animation::driver`) works out the weight and the time of
every clip from an `AnimationDrive` (velocity in the body's frame,
stance, posture, landing) and sets them on paused clips.

Why not a crate: what is needed here is small (two-dimensional stride
blends that share one phase, a few one-off clips, one additive layer),
Bevy 0.20's graph does all of it, and an animation crate would be one
more dependency to wait for at every Bevy release. Driving weights and times directly also makes
the pose a pure function of a few numbers, which is what lets a film or
a test reproduce it.

- Strides are blended by direction (eight for walk, jog and crouch walk,
  four for the crawl) and by speed, and all share one phase, advanced at
  the cadence at which the blend's feet do not slide.
- The pelvis is fitted after the pose (`AnimationStages::Fit`): its
  travel about its rest place is scaled by the body's leg length, which is
  how one clip set serves both bodies.
- `character` knows nothing of the player. The player fills
  `AnimationDrive` (`player::body::animate`); any other character could.

## Hooks for sound and stage 12

- `player::LocomotionState` (a component on the player, written every
  frame): speed, stance, posture, grounded, slow walk, the ground under
  the feet and the last step.
- `player::Footstep` (a message): which foot, where, how fast, at what
  stance, on what. They come from the clips: the retarget tool marks where
  each foot comes down in each stride (`footfalls` in the manifest), the
  driver sends a `character::animation::Footfall` when the pose passes
  the mark of the stride clip it is mostly made of, and the player passes
  its own on with the ground. The crawl clips are marked where each hand
  and knee comes down (`crawl` in the manifest, handoff 12), and a crawl
  sends those with `kind` saying which: `Foot`, `Hand` or `Knee`.
- "Ground material" is the terrain's `GroundCell` (grass cover, trampled,
  wetness, dead grass) when the feet are on the terrain, and `None` in the
  air or on anything built: nothing in the world says what a floor or a
  crate is made of yet. Whoever adds footstep sound will want that first.
- For stage 12: mask groups `LOWER_BODY_MASK_GROUP` (0) and
  `UPPER_BODY_MASK_GROUP` (1) are already set on every joint's target
  (the split is at the pelvis: the spine and everything above it is
  upper); `AnimationStages::Procedural` and `AnimationStages::Ik` are
  empty slots between the pelvis fit and the camera.

## Debug

The character panel (F5) shows, under the body's measurements, the stance
and its step, the posture, the capsule, the clearance result and the
speed, then the animation's group weights, the stride phase and the
heaviest clips. The panel is in `character` and must not know the player,
so the player writes its lines into an `OwnerNotes` component on its
body. The F3 overlay has one line from `LocomotionState`.

## Films

`WORMWOOD_FILM` (in `src/debug/film.rs`) plays a script of key presses
with the clock stepped a frame at a time and writes every frame; the
films are the same on any machine. `tools/film/film.py` runs the scripts
in `tools/film/scripts/` in first person and from a free camera and
encodes them with Blender (there is no ffmpeg here). The films of this
stage are in `docs/screenshots/11/`, through LFS.

## Budgets

CPU time of the player's fixed step (ground, stance, locomotion, move
and slide, pushing) and of a frame's animation (driver, Bevy's animation
systems, pelvis fit, the camera's eye), one character in the world.
Release build, 1920 × 1080 borderless, vsync off, 13:00, scattered cloud,
the last 600 steps and frames of a scripted run (jog, sprint, jump,
crouch walk, prone, crawl, rise). Measured by `WORMWOOD_PROFILE`
(`debug::profile::locomotion`) as wall time between a system before and
one after, so they are upper bounds.

| tier | controller, a step: mean / 99th / worst | animation, a frame: mean / 99th / worst |
| --- | --- | --- |
| Low | 0.091 / 0.237 / 0.396 ms | 0.171 / 0.348 / 0.928 ms |
| Medium | 0.091 / 0.227 / 0.401 ms | 0.171 / 0.421 / 0.526 ms |
| High | 0.096 / 0.246 / 0.442 ms | 0.177 / 0.352 / 0.424 ms |
| Ultra | 0.105 / 0.249 / 0.349 ms | 0.185 / 0.372 / 0.476 ms |

The fixed step runs 60 times a second, so at 60 frames a second the two
together are under 0.3 ms a frame, and they do not follow the tier:
nothing in either is tiered, and nothing needed to be. The budget kept
from here on: **0.25 ms a step for the controller and 0.5 ms a frame for
one character's animation** (the 99th percentiles above are inside both).
More animated characters will cost more animation in proportion; that is
for the stage that adds them.

A windowed capture at 1920 × 1080 comes out 800 × 600 on this machine
(the monitor is 1080p; why the window ends up that small was not looked
into); borderless gives the true size.

## Known shortcomings

- The source jog is a bounding 6 m/s run and the walk is 1 m/s, so the
  game's 3.6 m/s jog is a blend of the two and reads as stylised. The
  crouch walk clip is slower (0.74 m/s) than the crouch speed and is
  played fast. A motion-captured set would fix both; see the
  recommendation in `0037-animation-sources.md`.
- No foot IK: on slopes the feet follow the clip, not the ground, and
  the female body's feet are within 2.7 cm of the ground, not on it.
  Stage 12.
- Prone, looking down steeply puts the shoulder close to the camera.
- `head_motion` (how much of the head's own motion the view takes, 0 for
  a perfectly steady view) is in `settings.ron` only; the settings menu
  has no row for it yet.
