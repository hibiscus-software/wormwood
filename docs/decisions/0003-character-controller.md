# 0003 — Kinematic character controller on Avian move-and-slide

## Decision

The player is a `RigidBody::Kinematic` capsule (radius 0.35 m, height 1.8 m)
with `CustomPositionIntegration`, moved by Avian 0.8's `MoveAndSlide` system
parameter in `FixedUpdate` (60 Hz), with `TransformInterpolation` for smooth
rendering. Based on Avian's `kinematic_character_3d` example, with additions:

- **Ground-plane velocity.** While grounded, the horizontal velocity is
  projected onto the ground plane (keeping its speed) and gravity is not
  integrated. Walkable slopes (up to 50°) therefore cause no sliding when
  idle and no "launching" off crests.
- **Ground snapping.** After move-and-slide, a grounded, non-jumping capsule
  is shape-cast down up to 0.45 m and placed on the ground. Without this, a
  capsule walking downhill leaves the ground every tick and falls back, which
  reads as jitter.
- **Steep surfaces.** In the slide callback, walking into a surface steeper
  than the slope limit drops the upward part of the slide, so walls can't be
  climbed by pushing into them.
- **Jumping.** Coyote time (0.12 s) and a jump buffer (0.15 s). Jump speed
  comes from the apex height (1.1 m) and gravity.
- **Pushing.** Move-and-slide treats dynamic bodies as obstacles. Each contact
  then applies an impulse to the body equal to a perfectly inelastic collision
  between an 80 kg character and the body, using the horizontal part of the
  contact normal only, so standing on a crate doesn't drive it into the
  ground.

## Why not a dynamic rigid body

A dynamic capsule pushes boxes for free, but slope handling (friction tuning,
sliding when idle, bouncing over seams and crests) is a constant fight. The
kinematic approach gives direct control over every case the acceptance
criteria name, and the single heightfield collider (0002) removes chunk seams
as a source of ghost contacts.

## Verification

`src/player/tests.rs` runs the real controller headless on the real terrain:
sprinting about 400 m across hills and chunk seams with zero airborne ticks,
no sinking and a bounded second difference of height (no jitter); standing
still on a slope without drift; jump apex; pushing a crate.

## After M3b: slopes do not hold the body back

Found in game on the flanks of the bridge's approach (40 to 48 degrees):
walking down them was a creep with the body turned aside. The velocity
was laid onto the ground plane each step (its share along the normal
taken off, then stretched back to the speed), and the next step began
from the horizontal part of what was left. On a 45 degree slope that
took about a third of the speed every step and turned the heading
towards the contour; a jog of 3.6 m/s settled at under 1 m/s.

Now the horizontal velocity is kept as it is and the climb or drop that
follows the ground is added to it (`locomotion::drive`). The slowing on
slopes is only what `speeds.uphill` and `speeds.downhill` say. Measured
by the test `a_steep_bank_is_walked_down`: 3.3 m/s down the same flanks.
The crate test's bar came down (0.9 m against 2.1 to 2.4 m): the body
no longer drifts after the crate as it tumbles off its line.
