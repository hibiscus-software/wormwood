# 0047 — Hold and aim (handoff W3)

The player's own assembled rifle on the sling, on the back, in the
hands and at the eye. Nothing fires. Not watched in motion: every
figure here is from the test bench (`src/weapon/measure.rs`), read from
both bodies' files.

## Where things are

- Slots: `WeaponSlot::{Sling, Back}`, `Location::{Slung, Raised}`
  (inventory). Keys 2 and 3 (`Settings.controls.weapon_keys`), which
  are therefore not Quick Use.
- `weapon::held`: the rifle's model on the body, in its slot, on the way
  and in the hands. `weapon::grip`: the hands on the fitted parts.
  `weapon::aim`: the holds, the aim blend, the sight line.
  `weapon::muzzle`: the muzzle and the world. `player::weapon`: the
  keys, the shared-hands rule, the selector, the part keys, and
  `state::WeaponState`.
- Data: `assets/data/weapon_aim.ron`, `sight` in `movement.ron`,
  `handled` and the `aperture`, `post` and `rail_line` contacts in
  `items/weapons.ron`, `build` and `reach` in `grips/brn180.ron`.

## Choices

- **The rifle is placed from the view, never the camera from the
  rifle.** At the eye the rifle is turned by the shortest arc so that
  its sight line (aperture to post; the rail's line with the sights
  folded or one missing) lies on the view's forward, its near end the
  body's eye relief in front of the eye. The hands are then solved to
  it. The error is that of the arithmetic: 0.03 degrees and 0.00 mm at
  the worst over pitch -60 to +60, lean either way, three crouch
  heights, three builds, both bodies.
- **The eye is the stance's (`sight.base: StanceEye`), with an offset.**
  The takes have the head some 25 to 42 cm from the stance's eye, which
  the legs cannot follow, so the 12a eye stays and the view goes to the
  aiming eye by a measured offset per body and stance as the aim comes
  up: standing 148 mm (male) and 130 mm (female) down, 8 to 13 mm up
  half way down, 3 to 13 mm down crouched. `base: TakeEye` or zeroed
  offsets are one-line changes. The look's own shift of the camera is
  still capped by 12a's reach; the offset is constant over pitch.
- **A grip out of the arm's reach stays where the take has it.** The
  takes hold the handguard with the left arm all but straight (0.478 of
  0.484 m), 13 cm behind the foregrip's `support` point: the hand would
  be 7 to 12 cm short of a fitted foregrip. `reach` in the grips file
  is how far a grip may move; past it the take's is kept and it is
  logged once. The foregrip needs takes with a bent support arm.
- **The left hand goes to a part to move it** (Y, U rear and front
  sight; J, K the stock's hinge and length), out, a hold and back, with
  the state changed at arrival. The front sight is further than the
  arm: the hand goes toward it.
- **The selector** (B) plays `SafeOff` from Safe to Semi and turns the
  lever at the take's `fire_mode` event (0.22 s of 0.46 s); the other
  steps blend `HP_ThumbSafety` in and out over the same time. A weapon
  keeps the position it was left in; a new one is on Safe.
- **The muzzle**: a ball of the handguard's half width is cast along
  the bore from the butt to the `muzzle` contact of what is fitted
  (fore-end 0.504 m bare, 0.620 m with the suppressor), against the
  layers the player's movement collides with. The rifle comes back up
  to 10 cm and tips up for the rest; with more than a quarter of the
  fore-end blocked the aim is refused, until less than 15% is. A block
  is taken at once and eased out in 0.12 s. The cast is where the
  rifle was placed the frame before.
- **Aim is the right mouse button**, held or a toggle
  (`aim_toggle`). It is not rebindable yet: the bindings page has keys
  only.
- **No recoil, sway or kick** is in any hold (W5's), no sling strap is
  drawn (the modelling agent's), and no clip was added to the nine of
  rifle pilot 03.
- **`Corrections`** (the Weapon tab's switches): hands, grips, sights on
  the view, aiming eye, muzzle clearance, each on in play.

## Figures

- Hands with the weapon at the eye: 0 mm short half way down and
  crouched; standing, at the ends of the pitch range with full lean,
  the male right hand up to 102 mm and left 87 mm short, the female
  right 70 mm and left 129 mm. At a level look under 5 mm.
- The butt against where the take has it at the shoulder: 12 to 39 mm
  at a level look standing, 5 to 9 cm at 20 degrees, 28 to 34 cm at 60
  degrees up or down.
- Eye relief: male 107 mm, female 176 mm (the takes': 98.5 and 170.7).
- Cost on the bench: 0.007 ms a frame for a body (the rifle placed,
  cleared, both grips moved, both arms solved), against 0.15 ms. The
  shape cast is not in that figure.
