# 0058 — Rifle poses that look right in the game (handoff 12c)

The handoff asks for the next free number: 0053 to 0057 were taken while
this was built, so this is 0058. Nothing here was watched in play or
filmed: tests and printed figures only, as Cody asked. The list at the
end is what to look at in the game.

## The set

- Imported: `Wormwood_BRN180_Bevy_R2.zip` only, 37 takes, by
  `tools/player_motion/import_pilot.py <repo> <unpacked folder>`
  (default `target/player_motion/r2`, which git ignores). Motion, hand
  poses and grip frames are taken; no mesh of it is in the repository.
- The archive is Cody's, at `D:\Downloads\Wormwood_Weapon_Anims\`. Its
  `WW_BRN180_R2.blend` (202 MB) and `build/` are inside it and are
  **not** committed: the handoff leaves them out unless Cody agrees to
  about 200 MB through LFS under `tools/player_motion/r2/`. That is
  still his to say.
- The importer writes `build` (`BRN-180 default`), `gripped`
  (`BRN-180 full`) and `reach` (0.1) into `assets/data/grips/brn180.ron`
  itself, so a re-import keeps them.
- Steps 1, 2, 4 and 5 are one commit (`import rifle motion set`): the
  engine does not build with the new takes and the old names, grips or
  importer, so they could not be split into commits that build.

## Events

Every clip name and event name the game had is kept. The set's names
are mapped on import (`pilot_maps.EVENTS`, `MORE_EVENTS`):

| Set | Game | Where |
| --- | --- | --- |
| `support` | `grip` | every take |
| `press` | `fire` | `SightShot` |
| `press` | `fire_mode` | the four `SafeOff` takes |
| `pickup` | `receive` (from `Socket_MagPouch`) | `MagIn` |
| `hook`, `stop`, `let_go` | `handle`, `rear`, `bolt_forward` | `Cycle`, `ChamberCheck` |
| contact `look` | `look` | `ChamberCheck` key 29 (0.967 s), `MagCheck` key 42 (1.4 s) |
| at `stop` | `eject` | `Cycle`, `ChamberCheck` (0.767 s) |
| a key after `press` | `eject` | `SightShot` |
| contact `reset` | `reset` | `SightShot` |

`release`, `detach`, `retain`, `seat`, `pull`, `return` are as they were.

## Left to the game, as the set says

- `SightShot` has no recoil in it: `weapon::recoil` makes it.
- The selector's lever and the stock's hinge are driven from the
  weapon's data; the set keys them only in the takes that move them.
- The butt is off the shoulder on purpose in the reloads, `MagCheck`,
  `StockAdjust`, `SprintHold`, `FoldedHold`, `Raise`, `Lower`,
  `FromBack` and `ToBack` (`weapon::shoulder::share`): the shoulder is
  not drawn to it there.
- A weapon with no foregrip is held as the `_Bare` holds have it; one
  fitted or taken off in the hands changes over 0.2 s.
- Only the upper body of a take is used; the legs are the locomotion's.

## The body behind the rifle

In order each frame: lean, the aim's shares of the pitch (12a's, kept as
what the spine makes before the solve and when lying), the steadying,
then `procedural::aim::shoulder` (the back leans and the chest pitches
after the butt, the neck turns back so the head stays as it was, the
hips go after the butt as far as the view's eye and the legs let them),
then `aim::clear_view`; after the feet and the rifle are placed,
`ik::shoulder::seat` turns the upper chest and the right collar bone the
last of the way, and the arms reach the grips with a soft end to their
reach (`two_bone::Bend::soft`, 0.96 of the arm) in place of the hard
0.995.

Butt pad to the pocket of the shoulder, millimetres, the take as it
stands and then seated (no foregrip; with one within 4 mm):

| | level | to 45 degrees | at 60 |
| --- | --- | --- | --- |
| male standing | 9 → 2 | 137 → 110 | 236 → 206 |
| male crouched | 17 → 4 | 49 → 22 | 105 → 63 |
| female standing | 10 → 2 | 122 → 78 | 218 → 173 |
| female crouched | 25 → 7 | 65 → 21 | 97 → 50 |

Targets: 15, 30, 80. **Met level and crouched; not met standing past a
level look.** The rifle turns about the eye, so its butt goes 12 to 18
cm up or forward; the view's eye stays where the stance has it; and the
rifle takes already stand 5 to 6 cm under the view over the idle clip's
staggered feet, so the legs have no length left to take the shoulder
after it. Closing it needs either the view's eye to give (W3a fixed it)
or standing takes with the knees a little bent. Step 8 costs some of
it: under a look down the body draws back, away from the butt (before
that step standing was about 100 / 160 male, 70 / 127 female).

Wrists from the grips: 0 level; to 45 degrees 12 mm at most (target 10;
male standing, left hand, no foregrip; 16 mm for the female crouched at
a walk with full lean); at 60 degrees up to 64 mm (target 40). The left
hand is on a fitted foregrip in every hold; the female's is 12 mm short
of it in the crouched `Ready` with the rifle riding the hands.

Sighted at a level look: head 6.5 to 7.7 degrees from upright (12),
shoulder joints 58 to 104 mm **below** the still pose's (no more than
20 above).

## The skin (step 6b)

`the_skin_holds_its_shape_in_the_rifle_holds` compares the game's
linear blend with the same weights blended as turns, per vertex, at
looks to 45 degrees. That reference is this stage's choice of "a smooth
bend"; it overstates a little where two joints are turned more than a
right angle apart.

| | shoulder | armpit | elbow | wrist |
| --- | --- | --- | --- | --- |
| male, body and sweater | 51 mm | 100 mm | 34 mm | 7 mm |
| female, body and outfit | 24 mm | 35 mm | 23 mm | 4 mm |

**Not met on the male body.** The side of his sweater under the left
arm hangs about half on the upper arm and half on the spine; with that
arm out to the handguard it collapses (30 to 70 vertices past 3 cm at a
level look, some 900 under a look up). That is the bunching the set's
author saw. It is in the sweater's weights, made by the garment
conversion (`tools/metahuman/blender`), and was not rebuilt here: it
needs Blender, the local exports and eyes on the result. No twist joint
is in it, and none was changed; the wrists and elbows hold with the
twists the takes carry. The test holds each figure where it is.

## The view out of the body (step 8)

- `aim::clear_view`: from 30 degrees down the hips go back (to 13 cm)
  and down (5 cm) under the view. Vertices of body and clothes, arms
  apart, in sight nearer than 0.25 m at the worst look: unarmed 1057 /
  1351 (male / female) before, 6 / 0 after; rifle at the eye 1353 /
  2077 before, 70 / 39 after standing (the right shoulder under the
  butt, nearest 217 mm; male crouched 30, nearest 140 mm). Level and up
  it is clear. **Lying is not done**: the right shoulder is not lowered
  in prone, and prone is not in the test.
- The neck: a dark unlit disc across `neck_01`, on
  `render::FIRST_PERSON_LAYER` (10), which only the first-person camera
  draws and no light.
- The rifle on the back is moved to the layer of the body's own head
  while it rides there (`player::body::pack::hide_weapon_on_back`), so
  the first-person view does not draw it and its shadow stays.

## Takes played through W3 (step 9)

`player::weapon::play_way` plays `Raise` and `Lower` (sling) and
`FromBack` and `ToBack` (back) on W3's `WeaponRaised` and `WeaponSlung`
messages. W3's state machine and its times are as they were
(`bring_up_s` 0.45, `put_away_s` 0.55); the takes are 0.6 and 1.0 s
long, so the rifle is home before a take ends.

**`StockAdjust` is not played: the hook is missing.** The take folds
and lengthens in one 2.8 s (presses at 0.77 and 1.63 s); W3 works one
part a key in 0.85 s, and the rifle layer cannot play a span of a take.
`SprintHold` is not played either: no step asks for it, the first
person keeps its hold placed from the view, and on foot there is no
third-person view yet.

## Against the pacing targets

- Reload, `MagOut` + `MagIn`: 1.47 + 1.60 = 3.07 s against about 2;
  the hand work (release to seated) about 1.9 s against about 1.
  **Misses.**
- `SprintHold`: the rifle across the body, 49 cm under the eye, muzzle
  up and to the left, off the line of sight: as the target has it. The
  swing in step is the game's (`weapon_sway.ron`). It is not the game's
  own first-person sprint hold, which points down and left, 23 to 25 cm
  and 85 degrees from it.
- `FromBack`, keys 18 to 20: on the male body the sweater's right
  sleeve is 57 mm from the stock's middle at key 20, 36 at 21 and 16 at
  22, so it brushes it there; the female's is clear (65 mm and more).

## For Cody to check in the game

In the order of the handoff's seven faults.

1. Sighted, from the free camera (Shift+F1), both bodies, standing and
   crouched: head nearly upright, shoulders down, the butt in the
   shoulder. Then look up and down: crouched it should stay in; standing
   it leaves the shoulder by 8 to 11 cm at 45 degrees.
2. Ready, free camera: both elbows bent, the rifle close, the left hand
   wrapped round the handguard; with a foregrip fitted, round the
   foregrip. Fit and take off the foregrip in the hands: the hold
   changes in a moment, no snap.
3. Ready, first person: low and right, the sights well under the eye
   line (W3a's; nothing changed here).
4. Look straight down, unarmed and armed, standing and crouched: no
   chest filling the view, no hole at the collar (a dark neck instead).
   Armed, a little of the right shoulder may show under the butt. Prone
   is not done.
5. Bring the rifle up from the sling (2) and the back (3) and put it
   away: the hands follow the takes, the left hand stays on until the
   rifle goes. The rifle's own path is still W3's.
6. Rifle on the back, crouched, first person: no stock in the corner of
   the view; its shadow is still there.
7. Rifle hanging on the sling: W3a's; look once that it still hangs
   right.

Also: the male sweater under the left arm while sighted and looking up
(it bunches); J and K, which have no hands' take; the reload's length.
