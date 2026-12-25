# 0045 — Moving water round the camera

Cody asked for the river to behave as water when one goes into it, and
chose the shallow-water beach solver of WateryJS (maxliebscher/WateryJS,
MIT, read at its head on 2026-12-25) as the method. Its source was read
for the mechanism; nothing was copied. `world::water::waves` is our own.

## What the reference does

Depth in every cell and velocity through every face between cells. Each
step: the velocities (upwind advection, gravity on the surface's slope,
quadratic bed friction and a thin-film drag solved implicitly, a speed
cap), then the depths in flux form with each cell's outflow limited to
what it holds. A face is shut unless the higher surface reaches over the
higher bed. The seaward edge lets waves leave and drives a wave train in.
Foam is made where the water converges. 120 Hz, 7 cm cells, a beach of
8 m.

## What we had, what was missing

- Had: where the water is, its depth and current (`Water`), the flat
  sheet and its ripples, a near mesh the shader may move, wading and
  buoyancy for the player.
- Missing: anything that answers to a body in the water. The surface
  did not know the player or the jeep was there.

## What was built

- `waves::solver::Grid`: the same family of scheme on a 128 by 128
  window of 0.3 m cells (38 m), at 60 Hz. The river's deepest water
  (7.5 m) is stable at that step with a tenth to spare; a test holds it.
- The window follows the camera in steps of 8 cells, keeps the water of
  the cells that stay, and sleeps when the bank is more than 25 m off.
- The river's own current is the rest state every face is pulled back
  to (0.25 /s), and every edge of the window is open: a wave leaves at
  its own speed.
- Any collider crossing the surface drags the water round it along and,
  falling in, throws it outward. Both keep the volume.
- The surface is drawn from how far each cell stands over where it has
  stood of late (4 s), so the slow heave the current gives a window on
  an uneven bed is never drawn, only what moves; its slope tilts the
  light, the near mesh is lifted by it, and its foam whitens.

## What was left out, and why

- The wave train, the infiltration into sand, the stranded foam and the
  material charts: a beach's, not a river's.
- The roller term that spreads a breaking bore: no surf here.
- The GPU version: 16,000 cells at 60 Hz are cheap on one core, and the
  bodies are on the CPU.
- The water does not yet push back: the player's and the vehicles'
  drag in water is still `Water`'s flat depth and current.
- Bridge piers are props, not bed, so the current does not part round
  them in the window.
- The brook: too small for 0.3 m cells.

## What the tests hold

Still water over any bed stays still; a heap spreads, loses under one
part in 10,000 and never goes negative; dry banks stay dry; waves leave
an open window; left and right behave alike; the deepest water is stable
at the game's step; a wading body leaves a wake; the window on the slice
holds the river for a minute and draws under 3 cm of it.

## For Cody to look at in game

- Wade and run in the shallows: a wake behind, rings from a jump in.
- Drive the jeep through the ford: a bow wave, foam where it breaks.
- No line or step in the water 19 m out, where the window ends.
- No humps or twitching in the river with nothing in it.
- The frame cost near the river against away from it (not measured).
