# 0039 — Upper body: lean, aim, feet and hands

Handoff 12. What was put in the two slots stage 11 left
(`0038-update-order.md`), and the choices that are not obvious from the
code. Figures are from tests in code (`cargo test -- --nocapture`), on
both bodies read from their files; nothing here was measured or watched
in the running game.

## Order

`AnimationStages::Procedural`: `sit`, `rifle::hold_chest`,
`procedural::lay` (lean, then aim, then breathing), `hold`, `reach`.
`AnimationStages::Ik`: `ik::feet::plant`, then `ik::hands::reach_hands`
(right hand, then left). The camera stage follows.

All of it is written against `skeleton::Joints` (a joint's local
transform, the space above the root), so the same code poses the game's
entities (`BodyJoints`) and a body read from its file in a test
(`character::bench`).

## Lean

- Keys: `Q` / `E` held (or a toggle, `controls.lean_toggle`), `Left Alt`
  + `A` / `D` for the smooth lean. No conflict on foot: `Q` / `E` are the
  indicators and `Left Alt` the shifter only in the driving seat. The
  three keys are in `settings.ron`, not in the settings menu.
- Room is found with a ball the size of a head cast sideways from the
  steady eye; the lean stops at the largest amount that fits. The capsule
  does not move.
- The roll is about the way the body faces, shared up the spine
  (0.40, 0.25, 0.15, 0.12, 0.08); the neck takes 0.35 of it back.
- The handoff's starting values (15 degrees, 0.25 m) do not go together
  on these bodies: 15 degrees shared up the spine carries the eyes
  0.105 m. Standing is now 22 degrees for 0.19 m, crouched 20 degrees
  for 0.15 m.
- **Departure from the handoff.** It asks for the pelvis to counter-shift
  slightly. The roll alone carries the head 0.21 m on the male, 0.18 m on
  the female and only 0.06 m in a crouch (the back is bent forward there,
  and a roll about the way the body faces mostly twists it). The lean's
  clearance and the camera need one distance. So the hips make up the
  difference to `head_offset`: up to 5 cm against the lean (male,
  standing: 1.6 cm, the counter-shift asked for) and up to 12 cm with it
  (crouched: 6.5 to 7.6 cm). The feet are held by the foot placement.
- **Prone** is a small roll of the upper body (8 degrees, 0.05 m looked
  for) with no hips: lying, a roll about the body's length moves the head
  very little, and the clearance cast leaves the terrain out.
- Sprinting cancels a lean.

## Aim

- The look, relative to the way the body faces, is `Ry(yaw) * Rx(-pitch)`
  in the character's space. Each joint of the chain (five spine, two
  neck, head) is turned so that with those under it it has made its
  cumulative share; the head has made all of it, so it looks exactly
  where the player does.
- Without a rifle most is the neck's and head's (spine 0.10, neck 0.30,
  head 0.60 of the pitch): what the spine makes swings the head, and the
  view, a long way.
- With a rifle take on the upper body the spine makes all of it
  (0.06, 0.12, 0.22, 0.30, 0.30) and the head and arms go with the chest
  as one piece. The take lined the sights up along the way the body
  faces; the chest's turn is exactly lean then look, so the sight line is
  on the view (0.05 degrees in the test, at full lean and 60 degrees up
  and down, 85 included).
- A back bent to a look swings the head off over the feet (0.49 m back
  at 60 degrees up with a rifle). The hips go the other way and take back
  0.7 of it, up to 0.22 m, as a body does to stay standing. What is
  left, with a rifle: about 0.19 m back at 60 degrees up, 0.10 m forward
  and 0.32 m down at 60 degrees down, standing; in a crouch the eyes go
  0.37 m up and 0.49 m down. This is the part most in need of Cody's
  eye.
- The view's pitch limits are in `movement.ron` (`look`): 89.4 degrees
  on foot, 40 up and 25 down lying, blended by the posture. The prone
  figures are a first guess.
- While the camera flies free the body goes on looking where it looked.

## Head turn

Standing still the body's facing no longer follows the view at once: the
head and upper body make a look up to 50 degrees round, then the body
turns on the spot at 200 degrees a second until it faces the view; the
turn clips of stage 11 are played by how far the body has turned, as
before, so the feet step and do not slide. It is never left more than
70 degrees behind. Moving or in the air it turns to the view at 540
degrees a second. Crouched there is still no turn clip.

## Two-bone solver

No crate. Closed form (law of cosines), a pole direction, a reach clamp
(0.995 of full length, so it does not snap straight), a fold limit
(elbow 145 degrees, knee 150), a weight that moves the target back
toward where the end already is. Nothing is carried between frames.

## Feet and the pelvis fit

Ordered, not merged. `Fit` scales the clips' pelvis travel to the body's
legs; it works on what the clips wrote, which they write again every
frame. The foot placement runs two stages later on the finished pose and
adds to it. Neither reads the other's work.

- The ankles as the clips left them are recorded before the procedural
  layers move the hips; that is where the feet are put back.
- A foot the clips have on the floor is put on the ground with its ankle
  as high as it rests in the body's own rest pose
  (`BodyMeasurements::ankle_height`). This closes the gap: both bodies'
  ankles were about 1 cm off the floor standing still. A foot lifted
  more than 5 cm keeps its lift.
- The hips go with the lower foot, then as far down as it takes for both
  legs to reach.
- Faded out in the air, lying down and in a seat, over 0.2 s.

## Hands

- `HandTargets`: per hand an optional grip frame in any entity's space
  or the character's own, a weight, and finger poses by index.
- Limits: the elbow by the solver; the forearm is turned about its
  length by at most 85 degrees either way *from where the clips have
  it*; the wrist bends at most 75 degrees toward the palm and 70 back,
  measured between the line of the forearm and the line of the hand
  (from the knuckles), and does not twist. The bodies' rest rotations
  are not kept in the game, so the limits are geometric and not the
  pilot's Euler ranges; the wrist's side-to-side range (-35, 20) is not
  enforced.
- Rifle grips (`weapon::grip`): the right hand's target has weight 0.3.
  The rifle is a child of the right hand, so that target moves with the
  hand it corrects and does very little; it is there as the handoff
  specifies. The left hand is solved in full while the take has it on
  something and let go over 0.1 s otherwise.
- Left wrist from its grip in `Ready`, `Sight`, `CrouchSight`, over
  standing, walking forward and sideways, turning, jogging, crouch
  walking and three crouch heights, with leans and looks to 60 degrees
  (504 poses a take): male at most 1.5 mm as the takes leave it and
  0.69 mm solved; female at most 145 mm as the takes leave it (they
  were made on the male) and 0.00 mm solved. No pose was out of reach.

## Breathing

Chest (the two highest spine joints) and shoulders, with a slow sway;
the neck takes it back so the head does not turn. The eyes move at most
7.4 mm, and the view takes only `video.head_motion` of that. Not laid
over a rifle take.

## Camera

`eye = steady eye + lean and look shift (in full) + head_motion * (the
clips' own motion + breathing)`, then the landing dip and the sights.
The view rolls 0.35 of the lean's angle.

## Cost

About 17 microseconds a character a frame for the layers, both feet and
both hands, timed on the test bench (not the game, not per quality tier:
nothing in it depends on the tier). The game adds two ray casts and the
entity lookups. The budget is 250 microseconds.

## Not done

- No films or stills, and no measurement in the running game (Cody's
  standing instruction).
- Stage 10's body cost was not re-measured.
- The lean keys are not in the settings menu.

## For stage 13

- The head, and so the eye point, now moves with the lean and the look:
  `player::Eye::point` is the first-person eye from the point under the
  feet, after all of it. An orbit camera should pivot on the steady eye
  or the capsule, not on that.
- The camera is written in `AnimationStages::Camera`, before transform
  propagation; anything that moves a joint goes before it.
- `PlayerLook` is still the one view direction; the body's facing may be
  up to 70 degrees behind it standing still (`Facing`), and movement
  goes by the view, not the facing.
- Render layers are as they were: the body's own head is on
  `OWN_HEAD_LAYER`, hidden from the first-person camera.
