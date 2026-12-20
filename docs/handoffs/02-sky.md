# Handoff 02 — Sky, sun, moon and time cycle

Stage 2 of 4. Requires stage 01. Read `CLAUDE.md` first; its standing rules
(git identity and subject-only commits, license header, categorized layout,
verify APIs against Bevy 0.20 before writing) apply here unchanged.

Goal: a physically based sky with a continuous 24 hour cycle, realistic sun and
moon, stars at night, and lighting that stays plausible at every hour.

## Read first

- Bevy 0.20 atmosphere module source and the `atmosphere` example.
- What 0.20 offers for atmosphere-generated environment lighting, sun disc
  rendering, auto exposure and volumetric fog. Use built-ins where they exist.
- Whether custom shaders in 0.20 should be WGSL or WESL. Follow what the
  engine's own shaders do.

Write findings to `docs/decisions/0002-sky.md` before coding.

## Layout

```
src/core/time/        # WorldClock, calendar, time controls
src/sky/
  atmosphere/         # camera atmosphere setup, settings per quality tier
  sun/                # solar position, directional light, shadows
  moon/               # lunar position and phase, light, disc
  stars/              # star field, sidereal rotation, fade
  exposure/           # exposure control across day and night
assets/shaders/sky/
assets/textures/sky/
```

## Work

1. **WorldClock.** Resource with time of day, day of year, latitude, time scale
   and pause. Default: one game day per 24 real minutes. Controls: `[` and `]`
   scrub time, `P` pauses, `-` and `=` change time scale. Show clock in the F3
   overlay. Deterministic: sky state is a pure function of the clock.
   Commit: `add world clock`
2. **Atmosphere.** Enable Bevy's procedural atmosphere on the main camera with
   Earth-like parameters. Use atmosphere-driven ambient and environment
   lighting if 0.20 provides it; otherwise document the gap and add the
   closest equivalent. Remove the stage 01 placeholder light.
   Commit: `add atmosphere`
3. **Sun.** Direction from real solar geometry (declination from day of year,
   hour angle, latitude). Directional light in physical units. Colour and
   intensity at low elevation must come from atmospheric transmittance, not a
   hand-painted gradient, unless the engine cannot provide it. Cascaded shadows
   tuned for a 512 m world: sharp near the player, stable (no swimming) as the
   sun moves. Visible sun disc with limb darkening.
   Commit: `add sun`
4. **Moon.** Simplified lunar orbit with a 29.53 day synodic period, so phase
   and rise/set times drift across days. Textured disc, phase shaded by the
   actual sun direction, correct angular size. Second directional light for
   moonlight with intensity scaled by phase and a single artistic multiplier in
   settings. Only one shadow-casting light at a time; crossfade at twilight.
   Texture: NASA SVS CGI Moon Kit colour map (public domain) at
   `assets/textures/sky/moon_albedo.*`. If missing, use a procedural fallback
   and log a warning. Do not block.
   Commit: `add moon`
5. **Stars.** Star field that rotates with sidereal time and fades with sun
   elevation and moon brightness. Prefer a public-domain star map (NASA Deep
   Star Maps) at `assets/textures/sky/stars.*`, with a procedural fallback.
   Commit: `add stars`
6. **Exposure.** Scene must be readable at noon and at night without blown
   highlights or crushed blacks. Use engine auto exposure if compatible with
   the atmosphere; otherwise drive exposure from sun and moon elevation.
   Commit: `add exposure control`
7. **Polish.** No pops or flicker through sunrise, sunset and moonrise at any
   time scale. Optional if cheap: volumetric fog for light shafts at low sun.
   Commit: `polish sky transitions`

## Acceptance

- Scrubbing a full 24 hours shows smooth, continuous lighting; shadows follow
  the sun; night is lit by the moon according to its phase.
- Changing latitude and day of year changes day length and sun path correctly.
- Screenshots at 06:00, 09:00, 12:00, 18:00, 21:00 and 00:00 saved to
  `docs/screenshots/02/`.
- Frame time cost of this stage reported per quality tier.
- fmt, clippy and build clean; headers present; commits subject-only.

## Textures

The `CLAUDE.md` texture rules apply. Moon and star maps are the one allowed
exception to "Poly Haven or ambientCG": use NASA public-domain data at the
highest resolution offered, and record it in `assets/textures/CREDITS.md`.
Any other texture this stage needs must be CC0 from those two sites.

## Manual steps for Cody

Run `tools/fetch_textures` (extended by this stage) or download the moon and
star maps into `assets/source/sky/`. Exact filenames and source URLs go in
`assets/textures/CREDITS.md`.
