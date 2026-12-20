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
