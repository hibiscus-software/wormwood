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
  three keys are in the settings menu since 12a (Controls, General);
  the toggle is on its Assists page.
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

## Handoff 12a: the view held steady

What 12 got wrong was the eye: the camera took the whole of what the
look and the rifle takes did to the head. Figures below are from tests
in code on both bodies; see the end for what was not run.

- **The eye is the authority.** First person is the stance eye, plus
  the lean's shift, plus the look's shift capped at 0.06 m flat and
  0.04 m up or down (`pose.aim.eye`). `Posed::first_person_eye` is the
  one place that says so; `player::camera::tests` holds it over the
  whole pitch range, every stance, armed or not, both bodies.
- **Before** (male, pitch to 60 degrees each way, flat / up-down):
  standing unarmed 0.048 / 0.130 m, standing `Ready` 0.196 / 0.326,
  standing `Sight` 0.126 / 0.329, crouched `Ready` 0.198 / 0.343,
  `CrouchSight` 0.127 / 0.363, prone unarmed 0.037 / 0.114,
  `ProneSight` 0.171 / 0.270. Female: standing unarmed 0.038 / 0.098,
  `Ready` 0.129 / 0.277, crouched `Ready` 0.130 / 0.292, `ProneSight`
  0.148 / 0.234. **After:** at most 0.060 / 0.040 everywhere.
- **Shares by stance** (`pose.aim.pitch`, `pose.aim.held`): the spine
  makes very little of the pitch now (0.05 in all without a rifle, 0.12
  to 0.20 with one), the neck and head the rest. With a rifle the arms
  are turned as one piece for what the chest did not make, about a point
  on the line of the shoulders nearer the arm with less reach to spare
  (by the square of what is spare). Turned each about its own shoulder
  the hands came 167 mm apart; this way the left hand stays on.
- **The body under the eye** (`procedural::steady`). Two things. The
  rifle takes do not put the head at the stance eye even with the view
  level (male: standing `Ready` 0.09 m to the side, crouched `Ready`
  0.34 m above and 0.40 m behind, `ProneSight` 0.36 m to the side), so
  that offset is taken out, eased over 0.25 s. Then what the look
  carries the head beyond the cap is taken back: first by bending the
  back about the line of the shoulders (up to 45 degrees, the arms
  turned back about the same line so the rifle stays), then by the
  pelvis (0.30 m flat, 0.25 up, 0.30 down). What is left stays in the
  body. The hips' counterbalance is 0.5 of the head's travel standing
  (it was 0.7: hips far over straight legs lower the head) and 0.3
  crouched.
- **How close:** the posed eye is within 0.10 m of the camera to 60
  degrees in every case (largest: male standing `Ready` 0.088). Past
  about 75 degrees down, standing, the male is 0.115 (unarmed) and
  0.140 (`Ready`) off, all of it height: the eye drops 12 to 16 cm
  looking straight down, the camera takes 4, and straight legs cannot
  lift the rest. The test allows 0.15 there.
- **Sighted** the camera's base is still the take's own level sight eye
  (11c), not the stance eye, so nothing is settled there; the cap holds
  from that base. The ground part of the foot placement moves the camera
  with the body (`Footing::ground`); the pelvis fit does not.
- **Sights** (`weapon::measure::the_sight_line_after_a_look_and_a_lean`,
  angle between the sight line and the view / camera to the sight
  line). Level: male 0.42 degrees / 5 mm, female 0.51 / 27 mm. Full
  lean: under 0.7 degrees. At 60 degrees up or down the line is 20 to
  105 mm from the camera on both bodies and within 0.7 degrees on the
  female; the male is up to 6.1 degrees off looking up with a full lean
  right, 4.2 looking down with none. Not fixed here (W3). The male's
  0.42 level is the right hand's target at weight 0.3 from 12; without
  it the figure is 0.00.
- **Lean, one rule.** Standing, both bodies' hips go against the lean by
  `counter` (0.1) of the head's reach for each metre of leg: 1.6 cm
  male, 1.4 to 1.5 female. The roll is then what it takes to carry the
  head `head_offset`, within 30 percent of the angle given: 22 degrees
  male, 25 female. Both feet stay on their places. Crouched is as it
  was (the roll as given, hips with the lean 6.5 to 7.6 cm).
- **Wrist to the side** (`ik::hands`): 20 degrees toward the thumb, 35
  toward the little finger, applied before the bend limit. Over the
  nine rifle takes on both bodies the wrists use -31.1 to +13.4, so it
  changes nothing there and no grip became unreachable.
- **Left wrist to its grip** over 504 poses a take: `Ready` 0.83 mm
  (male), `Sight` and `CrouchSight` 0.00, female 0.00.
- **Cost** on the bench is now about 22 microseconds a character a
  frame (17 before).
- The second note numbered 0032 is now `0042-interaction-vehicle-hud.md`.
- **Cost in the game:** one capture run (borderless 1920x1080, vsync
  off, the settings' tiers, the male standing unarmed, 1200 frames,
  `WORMWOOD_PROFILE`): everything from the driver to the camera's eye,
  Bevy's own animation included, is 0.196 ms a frame for the one
  character (99th percentile 0.280, worst 0.387), an upper bound. The
  budget of `0021-locomotion.md` is 0.5 ms. The controller is 0.082 ms
  a step.
- **Not run:** no films (Cody chose the cost run only). Stage 10's
  figure, the frame time with the body there and removed over four
  tiers and two views, was not repeated.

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
