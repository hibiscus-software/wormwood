# 0038 — Update order: stance, pose, camera

Stage 11. The order in which a frame moves the player, poses the body and
places the camera, and the slots stage 12 gets. (It was
`0011-update-order.md` until handoff 12, which shared a number with the
weather note. What stage 12 put in its slots is in `0039-upper-body.md`.)

## The order

Fixed step (`FixedUpdate`, 60 Hz, `player::fixed_systems`), before Avian's
step:

1. `controller::detect_ground`: is there ground under the shape.
2. `stance::update`: the stance moves towards what is asked, the posture
   state machine runs, the shape (capsule height, or the prone capsule
   laid along the ground) is rebuilt where it changed. Room above is
   measured before the capsule grows.
3. `locomotion::drive`: keys to velocity; jump; in the air or not; landing.
4. `controller::move_and_slide`, then `push_dynamic_bodies`.

Every frame:

| Schedule | What | Where |
| --- | --- | --- |
| `PreUpdate` | keys to `Actions`; debug tools may rewrite them (`InputOverrideSystems`); then the player's intent (crouch tap, wheel steps, prone, walk) | `input`, `player::stance::intent`, `player::locomotion::intent` |
| `RunFixedMainLoop` | the fixed step above, zero or more times; then the player's transform is eased between the last two steps | `player`, Avian |
| `Update` | mouse look; the prone body turns after the view where it fits; the body's transform takes its facing and its lie; the player's state becomes the body's `AnimationDrive` | `player::camera`, `player::stance::turn`, `player::body` |
| `PostUpdate` | **`AnimationStages::Drive`**: the weight and time of every clip from the drive | `character::animation::driver` |
| | Bevy's animation (`AnimationSystems`): clips are sampled and blended onto the joints | Bevy |
| | **`AnimationStages::Fit`**: the pelvis's travel is scaled to the body's legs | `character::animation` |
| | **`AnimationStages::Procedural`**: the legs of a seat, the chest of a rifle take, then the lean, the look and breathing, then what the hands hold and reach for | `character::animation`, `character::procedural` |
| | **`AnimationStages::Ik`**: the feet on the ground, then the hands on their targets (right, then left) | `character::ik` |
| | **`AnimationStages::Camera`**: the eye point is found from the finished pose and the camera put there | `player::camera::eye` |
| | `TransformSystems::Propagate`, then visibility, then rendering | Bevy |

The four stages after Bevy's animation are chained and all run before
transform propagation.

## Why the camera is before propagation, not after

The handoff asks for the camera to read the head "after animation and
transform propagation". Read literally, the camera would move after
`GlobalTransform`s were computed, so it would either be a frame late or
have to write its own `GlobalTransform` and be ordered before every
reader of it (visibility, frusta, the sky, the grass, the audio
listener): a rule that every later system would have to know.

What the requirement is for is that the camera uses this frame's head and
not last frame's. The camera stage gets that without the cost: it runs
after the pose is final (after the fit, the procedural layers and IK) and
works the head out itself, composing the local transforms of the joints
from each eye down to the body (about a dozen joints a side). It then
writes the camera's local transform, and propagation carries camera and
body together. Nothing downstream needs to know.

Stage 12 must keep that order: anything that moves the head or the spine
goes in `Procedural` or `Ik`, never after `Camera`.

## What the camera takes from the pose

- A steady eye for every stance and posture, from the mean eye position
  of the standing, crouched and prone still clips (`locomotion.ron`,
  `eyes`), scaled to the body; between standing and the full crouch by
  `Stance::height`, between upright and prone by the progress of the
  change. It is eased over 45 ms per frame, because the stance moves on
  the fixed step and the view is drawn every frame.
- As far as the lean and the look moved the posed eyes this frame
  (`procedural::Posed::eye_shift`), in full: this replaced stage 10's
  nod about the base of the neck in handoff 12.
- Plus `video.head_motion` (0 to 1, `settings.ron`, default 0.35) times
  the distance of the posed eyes from the steady eye this frame. At 0 the
  animation cannot reach the camera at all.
- Minus the landing dip (`air.camera_dip` in `movement.ron`).
- Rotation is the mouse's, rolled by a share of the lean
  (`lean.view_roll`).

## Things that are on the fixed step and read per frame

`Stance::height`, `Posture` progress and `Lie` change 60 times a second.
The body's transform and the animation drive read them as they are (the
pose's own fades hide the steps); the camera eases, as above. The player's
position is interpolated by Avian's `TransformInterpolation`. Landings and
jumps are timestamps on the fixed clock; readers compare them with the
fixed clock plus its overstep.
