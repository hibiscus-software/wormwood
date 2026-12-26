# 0051 — Trigger, recoil, sway, flash and impacts (handoff W5)

The handoff asks for the first free number. 0050 was taken by the
vehicle audio while this was being built, so this is 0051. Nothing here
was watched in play: tests and bench figures only, as Cody asked.

## Where things are

- `weapon::trigger`: the trigger hand, no ECS in it. `player::weapon`
  drives it (`trigger`, `charge`).
- `weapon::recoil`: the recoil, no ECS in its core; data in
  `assets/data/weapon_recoil.ron`.
- `weapon::sway`: breath, step, lag and the sprint's hold; data in
  `assets/data/weapon_sway.ron`.
- `weapon::effects`: `pool` (the quads), `sheet` (the stand-in
  textures), `draw` (the meshes), `muzzle` (flash, light, smoke),
  `impact` (dust, bits, sparks, holes); data in
  `assets/data/weapon_effects.ron`.
- `src/inventory/` was not touched. The per-part and per-load values
  are keyed by item id in `weapon_recoil.ron` and `weapon_effects.ron`
  and checked against the item data when the game starts.

## Keys

- **Fire: left mouse button.** A `core::Bind`, so a key or another
  mouse button will do; on the Weapons page. The click that takes the
  pointer back into the game is not a press of the trigger.
- **Charging handle: T.** T is also the range lever, but that is live
  only in the driving seat. On the Weapons page.
- **View kick**, 0 to 100 %, default 100: on the Weapons page.

## The trigger

A press is refused on Safe, with a screen open, with the left hand off
the rifle, while the handle is worked and at a sprint. Aiming, it is
the shot. Not aiming, the low ready points at the ground, so the rifle
first comes up to a point-fire placement (`point_fire` in
`weapon_aim.ron`), level, its bore on the middle of the view 25 m out;
the press is kept until it is there (0.12 s), and it goes back 0.6 s
after the last shot. No hidden spread is added: the bullet leaves along
the bore.

The charging handle plays the `Cycle` take and tells the action at the
take's own events (`rear`, `bolt_forward`), so a round is thrown out or
chambered when the hand has the handle there.

## Recoil

A shot's impulse is the bullet's momentum and the powder gas's
(`powder_g` a load, at `gas_speed_ms`), times what the fitted parts
pass of it; over the weapon's weight as it is loaded that is the kick
speed. From the kick speed: back 9 mm for each m/s and home in 0.12 s,
up 0.55 degrees for each m/s, a quarter of that to one side. The build
and the hold multiply the rise (the handoff's factors). Of the rise 65 %
comes back within 0.25 s; the rest goes into the look. The first three
shots of a burst climb in full, then it settles to 45 %. The springs
are stepped in closed form, so a burst is the same at any frame rate,
and what is random comes from a sequence seeded by the weapon instance.

The camera has a kick of its own (30 % of the rise, and up to 0.4
degrees of roll), scaled by the View kick setting. It is laid on the
camera only, after the view the rifle is placed from has been taken, so
it turns no bullet.

## Sway, bob and lag

Laid on the placed rifle about its butt; the hands follow. Breath only
while aiming (it scales with the aim blend), up to three times as wide
as stamina empties. The step is driven by the distance walked, so it
stops when the body does. The lag is fed by the look's change less what
recoil put into it. All three run on the game's clock.

At a sprint the rifle goes to `sprint_offset.hold`, a placement from
the view, until handoff 12c has a `SprintHold` take.

## Effects

One pooled system and no new crate. A quad has a life, a velocity, a
size at each end of its life and frames on a sheet; a full pool gives
the place of the quad nearest its end to a new one. Each sheet is one
mesh, sized for its whole pool, filled on the CPU each frame it has
anything in it and turned to the camera there. The glow sheet is added
and unlit, the dust sheet blended and lit, the marks lie on their
surfaces with a depth bias.

- A flash of a held rifle is in the rifle's own space, so it stays on
  a muzzle that moves.
- The light is a point light without shadows from a pool of four.
- Smoke takes the wind always: nothing in the tree says whether a
  place is sheltered, so "if exposed" is not there.
- A bullet into water throws a splash where its way crosses the
  surface (`world::water::Water::at`), and the bed throws nothing.
- Holes are kept only on what has a static body or none. A vehicle
  keeps none: a mark is laid in the world and would be left in the air.

## Starting values that were changed, and added

- `point_fire.at`: the handoff's 8 cm right, 16 cm down, 22 cm ahead
  leaves the left hand up to 77 mm short of the handguard (17 mm on
  the default build, male, standing). Nearer, the right hand is short
  instead. The nearest placement both arms reach on every build, body
  and stance is **5 cm right, 28 cm down, 18 cm ahead**.
- `back_s` (the aim's way down): 0.2 s became 0.25 s, to be in the
  handoff's 0.25 to 0.3 s. The way up was already 0.25 s.
- The handoff's "about 5.4 N s and 1.5 m/s" is the bare-muzzle figure.
  The default build has the PWS FRC, which passes 0.90 of it.
- Added to the recoil data, not in the handoff: `rise_spread`,
  `turn_spread`, `turn_bias`, `climb_s`, `settle_shots`, `gap_s`,
  `roll_at_ms`, `view.return_s`.
- Added to the sway data: `period_s`, `stride_m`, `full_speed_ms`,
  `sprint` (how much more the step is at a sprint), `blend_s`.

## Flipbooks to make

The sheets were generated at startup (`effects::sheet`), 8 by 8 cells of
128 texels, and the real ones have taken their places (below). This was
the list:

1. Muzzle flash, open muzzle: 8 single frames.
2. Port jet: 8 single frames, root at the left of the cell.
3. Spark: 8 single frames.
4. Smoke wisp: 4 wisps of 4 frames (more frames would be better).
5. Dust puff: 8.
6. Thrown earth: 8.
7. Wood splinter: 8.
8. Masonry chip: 8.
9. Glass fragment: 8.
10. Water spray and drops (now the dust puff and the earth, tinted).
11. Bullet holes: 4 each for earth, wood, masonry, steel, glass.

## The real sheets (handoff W6b)

Cody's sheets (`WPN_FX_V1_01_Runtime.zip`) are loaded:
`WPN_FX_GLOW`, `WPN_FX_DUST`, `WPN_FX_MARK` and the marks' relief
`WPN_FX_MARK_NORMAL`, each 2048 by 2048 in 8 by 8 cells of 256, in the
cell order of `effects::sheet`. Nothing here was watched in play.

- **Import.** `tools/weapons/import_weapons.py` unpacks the archive
  under `assets/source/weapons/effects/` (local). Four jobs
  (`weapon_fx_*`) in `compress.ron` write tiered KTX2 with full mip
  chains to `assets/textures/weapons/effects/`, committed through LFS:
  BC7 sRGB for the three sheets, BC5 for the relief; 512 wide on Low,
  1024 on Medium, 2048 on High and Ultra. Every tier is a power of
  two, so no mip level mixes two cells before a cell is one texel.
- **Clear texels.** The dust sheet and the marks have straight alpha
  with black under every clear texel. Averaged as they are, that black
  darkens every soft edge. `compress_textures` has a new `spread` for
  such a source: the colour is averaged by its alpha and each clear
  texel takes the colour of what shows nearest to it.
- **The grid check** (`effects::grid`) is made on the images, before
  they are compressed, because the game cannot read the texels of a
  compressed sheet: square, eight whole cells a side, something in
  every cell `sheet::cells` names, nothing in any other, nothing
  within 2 texels of a cell's side (for the glow sheet, "something" is
  brighter than 8 of 255). It names the cell that fails. The tests run
  it on the delivered images where they are on the machine and on the
  stand-ins. All four delivered images pass.
- **Loading** (`effects::file`). Each sheet is its file's at the
  texture tier, or, if the file is missing, is not KTX2, is not
  square, is not eight whole cells or is not compressed as it should
  be, the stand-in, with one warning. The side of a cell is read from
  the file's header (`file::Loaded`), 64, 128 or 256 by the tier.
  Nothing in the tree had assumed 128 but the stand-ins themselves:
  `cell_uv` has no inset and there is no mip bias, and none was added,
  since every cell has a clear border.
- **Water** has a group of its own, `dust::SPRAY` (cells 56 to 63):
  one sheet of spray standing where the bullet went in
  (`Facing::Standing`), in place of the puff and the tinted clods. The
  stand-in has a spray too, on the weapons' own sheet only: the
  vehicles lay cells of theirs over that part of the shared grid.
- **Colour.** On a sheet from a file a cell that has its own colour
  (all of the glow sheet; splinters, glass and spray on the dust
  sheet) takes a quad's tint as brightness only (`draw::tint_of`), so
  the flash is not made orange twice and wood is not tinted tan
  twice. The grey cells take the tint as before.
- **Gains** (`sheets` in `weapon_effects.ron`, on a file's sheet only):
  glow 0.9, dust 1.75, marks 1. The figures they come from are printed
  by `effects::grid`'s tests.
- **The data is now set for the real sheets**: a jet is as wide as it
  is long (its cell is square and the flame in it slender), a spark is
  a 10 cm square at brightness 22 (a hair of a trace along its whole
  cell), the smoke's alpha is four times what it was (strands that
  cover a hundredth of their cell), a hole is 11 to 13 cm across (the
  sheet is drawn for 120 mm, the opening a twentieth of it), the
  chips' tints are a quarter brighter. The stand-ins only keep the
  game running without the files: with this data they are rougher
  than they were.
- **The marks' relief** is the marks' material's normal map, and the
  marks' mesh has tangents for it. No other machinery.
- **Heat** (`effects/heat.rs`). The smoke off a hot handguard and
  suppressor, and the thicker smoke of a hot barrel's shot, are wisps
  of `dust::SMOKE` (cells 0 to 15: one of the four wisps, its four
  frames over its life), as the muzzle's are. The glow is the parts'
  own material and uses no sheet.

Left as it was, for Cody to judge:

- The delivered flashes (cells 0 to 7) are seen from the side, root at
  the left. The engine draws that group as a ball facing the eye,
  turned at random. From behind the rifle that is a ball of fire with
  its root to one side; from the side it should lie along the bore.
- The delivered thrown earth (24 to 31) is a whole spray in each cell.
  The engine throws six small spinning quads of it.
- Puffs and wisps have an up in their cells and are turned at random;
  wood's grain runs up its cell and a hole is turned at random.

## For W6 and W7

- W6 (heat): `effects::muzzle::built_up` is where a burst thickens the
  smoke and `effects::Fired` what a weapon last did; a barrel's heat
  can scale the wisp's `thick` and the flash's brightness there.
  Accuracy has no place yet: the bullet leaves along the bore, so heat
  would be an added cone in `fire::run`, which this handoff did not
  add.
- W7 (sound): `ShotFired`, `CaseEjected`, `DryFire` and `BulletImpact`
  carry what a sound needs. The charging handle's two moments are
  `Ask::PullBack` and `Ask::LetGo`. Nothing is sent for the trigger's
  click or the selector beyond what W4 already sends.
