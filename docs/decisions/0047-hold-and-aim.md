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

## Sighted hold fixes (handoff W3a)

What W3a changed in the choices above, and the figures before and
after. All figures are the bench's (`weapon::measure`, run with
`--nocapture`); none is from a capture.

### Choices

- **The body is not corrected here.** Nothing in the weapon code moves
  the shoulder, the head or the back to the rifle: that is handoff
  12c's. For it `WeaponState` now tells `placed` (the rifle in the
  body's space, as last placed, so the frame before) and `shoulder`
  (the butt pad's `shoulder` contact in the same space; `Bore` keeps
  the contact).
- **One aiming-eye offset for both bodies**, 30 mm at most
  (`SIGHT_OFFSET_MOST`, asserted when `movement.ron` is read): standing
  12 mm right and 22 mm down, half way down and crouched 12 mm right
  and 10 mm down. The per-body offsets (148 and 130 mm of drop) are
  gone; the `TakeEye` switch is kept.
- **Eye relief is the weapon's** (`eye_relief_m` in `weapons.ron`, 0.09
  for the BRN-180), not the body's take's. The per-body `eye_relief`
  left `weapon_aim.ron`.
- **The rifle comes to a hand that reaches for a part**
  (`weapon::reach`): drawn back along its own line first, then tipped
  about the bore's pivot toward the hand, by no more than `reach` in
  `weapon_aim.ron` allows (14 cm, 12 degrees). Not at the eye: whoever
  asks lowers the rifle to Ready first.
- **The folding sights have no keys** (Cody, during W3a). A state
  with `stands: Some(WithoutOptic)` is raised while the weapon has no
  part marked `optic` and folded while it has one
  (`inventory::fitting::stand_states`). No optic is in the data yet,
  so folding under one is not tested; folding off the weapon is. The front
  sight was out of reach anyway: 209 mm past the male arm with the
  rifle drawn back and tipped as far as it goes.
- **Aim can be bound to a mouse button or a key** (`core::Bind`,
  `weapon_keys.aim` in `settings.ron`, the Weapons page). This replaces
  "not rebindable yet" above. Only the aim takes a mouse button; the
  page waits for all buttons to be up before it listens, so the click
  that opens the row is not taken as the binding.
- **In first person the ready hold is placed from the view**
  (`ready_offset` in `weapon_aim.ron`, `aim::ReadyAt`), as the sighted
  one is, and both hands are solved to it; the aim blend takes the
  rifle from there to the eye. In third person and lying down it is
  where the `Ready` take has it. The offsets are the same standing and
  crouched: the rifle's origin 12 cm right, 24 cm down and 18 cm ahead
  of the eye, the muzzle 12 degrees down, 14 to the left, the top
  rolled 8 to the left. The handoff asked for the receiver in the
  lower right third of the picture. With real arms only its top is:
  the hold is as far forward as both bodies' left arms reach the
  handguard (4 cm further forward, or 3 cm further right, and the hand
  comes off), and at 18 cm the body of the receiver is under the
  bottom edge of a 75 degree view.
- **The rifle layer stays for as long as the weapon is off its slot**
  (`player::weapon::held_in`). See "The one-handed rifle" below.
- **A hand more than 10 mm from its grip at the eye is logged**, once
  for each hand (`grip::SIGHTED_MISS`), and the furthest each has been
  since the weapon came up is in the Weapon tab.
- **`Corrections`** gained "rifle to the hand" and "low ready".

### The one-handed rifle

The state was the put-away (and the same path when busy hands sling
the weapon). `player::weapon::show` gave the body its holds only while
the weapon was the raised one. The moment it was put away the holds
were emptied, and the rifle layer faded out in about 0.18 s while the
rifle still had 0.55 s to travel. The hands are held to the rifle by
as much as the layer has of the upper body, so both let go; and the
rifle, which is placed in the right wrist's space, rode the right arm
as it fell to the side: muzzle at the ground, left hand off. Now the
holds stay until the rifle is back on its slot.

### Figures, before and after

| | W3 | W3a |
|---|---|---|
| Sight line off the view, both bodies, all stances | 0.03 deg, 0.0 mm | 0.028 deg, 0.00 mm |
| View moved by aiming, standing | male 150 mm, female 136 mm | 25 mm, both |
| View moved by aiming, half way down and crouched | | 16 mm, both |
| Eye relief | male 107 mm, female 176 mm | 90 mm, both |
| Rear sight ahead of the eye (near plane 30 mm) | | 84 mm raised, 54 mm folded |
| Right hand short at the eye, worst of the range, male | 102 mm | 0 mm |
| Left hand short at the eye, worst of the range, male | 87 mm | 75 mm (look +60, lean -22, standing) |
| Right hand short, female | 70 mm | 70 mm (look -60, lean +22, standing; 64 half way down) |
| Left hand short, female | 129 mm | 15 mm |
| Hands at a level look, any lean | under 5 mm | under 5 mm |
| Butt from where the take has it, level look, standing | 12 to 39 mm | male 138 mm, female 156 mm |
| Same, half way down / crouched | | male 73 / 140 mm, female 94 / 87 mm |
| Ready hold in first person: muzzle under the view's middle | 40 to 43 deg (the take's) | 21 deg, bore 12 deg under the view line |
| Ready hold: rear sight under the view's middle | 43 to 49 deg | 23 deg, at +0.37, -0.56 of the picture |
| Ready hold: hands from their grips | | 0 mm, both bodies, all stances and leans |
| Stock latch and length lever: wrist from the part | | 0.0 mm, with the rifle not moved at all |
| Camera with the look, of its 60 mm aside and 40 mm up | | at the caps, never past; at most 72 mm with the aiming eye |

- The butt is now further from the shoulder than in W3, as expected:
  the eye no longer drops to the take's, so the rifle is higher than
  the take's shoulder. Closing that is 12c's, with `placed` and
  `shoulder`.
- The misses that are left are all at the ends of the range standing
  (60 degrees up or down with a full lean): the female right hand at
  70 mm, the male left at 75 mm. They are arms too short for where the
  view puts the rifle against a body that has not come to it, so they
  are 12c's too, not new takes'.
- On the bench the `Ready` take was already low (the first row of the
  ready hold), which does not match the rifle seen at eye height in
  play before W3a. The bench did not show why. The new hold does not
  depend on the answer, being placed from the view.
