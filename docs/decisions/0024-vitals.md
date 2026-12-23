# 0024 — Vitals (stage 18)

The handoff calls this note `0023-vitals.md`; 0023 was taken by the
inventory note (0022 was already in use), so it is 0024.

## Where things live

- `character::health`: the seven zones, their conditions and the rules
  for damage, spreading, bleeding and pain. Any character can have it; it
  knows nothing of the player.
- `player::vitals`: what the player's condition does to movement.
  `needs` is hydration, energy and stamina; `load` is the carried weight.
- Every number is in `assets/data/vitals.ron`. `character::health` reads
  its `health` section, `player::vitals` the rest; each ignores the
  other's.

## Movement

- The controller is not forked. `locomotion::drive` multiplies the values
  of `movement.ron` by a `Limits` component (speed, walk, sprint, jump,
  may sprint, may jump). `player::vitals::limit` writes it each frame from
  health, stamina and the burden. With full vitals and nothing carried
  every multiplier is 1 and stage 11 behaves as before.
- The controller reports what it did (`Locomotion.sprinting`, `.jumps`,
  `.landed`); the vitals read that. Nothing is spent for a sprint the
  limits refused.

## Health

- A zone at zero is destroyed. Damage to a destroyed arm, leg or stomach
  is shared equally among the zones still standing at 0.7 of its size.
  A destroyed head or thorax is death.
- Pain comes from a fracture or a zone under 20 % and blocks the sprint.
  `Health.numbed` (painkillers) lifts the block, a broken leg's too; the
  broken leg still walks at 0.6.
- A landing harder than `movement.ron`'s heavy landing costs each leg
  8 health for every m/s above it. Above 9 m/s each leg breaks with a
  chance of one half. The chance has a generator of its own
  (`vitals::Chance`), so nothing else's random numbers shift.
- Death: there are no saves, so "a fresh session" is read as: what was
  carried is put down where the body fell, health and needs are made
  full, and the player stands at the place the session began. The world
  is not rebuilt.

## Needs

- Times are real seconds of play, not game-clock time.
- Hydration and energy only go down in this stage; food and drink come
  later. Sprinting doubles thirst. Sprinting or carrying more than 20 kg
  makes hunger 1.5 times faster (the two do not stack).
- Stamina: at nothing it is "spent" and there is no sprint or jump until
  it is back above 20. If the pool itself is under 20 (low energy and an
  after-effect together), a full pool counts as back.
- Crouched means the stance is half way down or lower; prone counts too.
  Moving means faster than 0.2 m/s over the ground.

## Load

- Bands: up to 20 kg free; to the soft limit (40) the sprint speed, jump
  height and stamina recovery go in a straight line to 0.8, 0.7 and 0.5
  and the sprint's drain to 2×; past it no sprint and no jump; at the hard
  limit (60) every speed is multiplied by 0.
- The handoff says walking drains stamina past the soft limit and gives
  no rate. It is 2 a second (`load.walk_drain`), and while walking
  overloaded stamina does not come back at all; standing still it does,
  at the load's half speed. Empty stamina does not stop the walk.
- A lift (Bemitil) raises the soft and the hard limit together; the
  falling-off then runs from 20 kg to the raised soft limit.
- The burden is weighed again only when the inventory or the boosts
  change.
- The Gear header shows the soft limit as it stands.
