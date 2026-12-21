# Handoff 07 — Thunderstorms and lightning

Requires stages 01 to 06. Read `CLAUDE.md` and `docs/art-direction.md` first;
the standing rules (git identity and subject-only commits, license header,
categorized layout, CC0 high-res textures, licensed field-recorded audio per `CLAUDE.md`, verify
APIs against Bevy 0.20 before writing) apply here unchanged.

Goal: storms that build, arrive, pass and clear, with lightning that lights the
sky and ground correctly and thunder that behaves like real thunder.

## Read first

- The stage 04 cloud raymarch: how to add a tall storm cloud type and
  short-lived light sources inside the volume.
- The stage 02 exposure system: flashes must not make exposure pump.

Record the design in `docs/decisions/0007-storms.md`.

## Layout

```
src/weather/storm/
  cells/            # storm cell lifecycle and movement
  lightning/        # strike scheduling, bolt geometry, flash lighting
src/audio/weather/thunder/
assets/shaders/weather/lightning/
assets/audio/weather/thunder/
```

## Work

1. **Storm cells.** Storms are objects with a position, size, heading and
   lifecycle (building, mature, decaying), spawned by the simulation from
   `WeatherState` storm energy. Frequency follows the climate data, so most
   storms fall between May and August. A cell passing overhead brings, in
   order: darkening sky, a gust front with a temperature drop, heavy rain,
   then clearing.
   Commit: `add storm cells`
2. **Storm clouds.** Tall cumulonimbus type in the cloud system: dark heavy
   bases, vertical development, visible from far away as it approaches.
   Commit: `add storm clouds`
3. **Lightning scheduling.** Strike rate follows the cell's intensity. Most
   flashes are inside the cloud; a smaller share are cloud-to-ground. Each
   strike has a world position, so distance and direction are real.
   Commit: `add lightning scheduling`
4. **Bolts.** Procedural branching channels for cloud-to-ground strikes with a
   bright main channel, fainter branches and several return strokes that
   flicker over a few hundred milliseconds. No two alike.
   Commit: `add lightning bolts`
5. **Flash lighting.** In-cloud flashes light the cloud volume from within.
   Ground strikes briefly light terrain, grass and rain with hard shadows from
   the strike position. Rain streaks and wet surfaces catch the flash.
   Exposure does not adapt to a flash. A settings option reduces flash
   intensity for photosensitive players.
   Commit: `add lightning lighting`
6. **Thunder.** Delay from distance at the speed of sound (about 343 m/s).
   Character changes with distance: close strikes are a sharp crack followed
   by a long roll; mid-distance is a rolling boom; far is low rumble only,
   with high frequencies removed. Direction is audible. Duration and tail
   vary. Use a large pool of recordings so repeats are not noticeable, and
   layer close, mid and far recordings instead of filtering one sample.
   Commit: `add thunder audio`
7. **Storm mix.** During a storm the rain and wind layers from stages 05 and
   06 intensify with the cell. Overall mix stays controlled: thunder is loud
   relative to everything else without clipping.
   Commit: `tune storm mix`

## Acceptance

- A storm can be watched approaching from the horizon, passing overhead and
  leaving, with flashes and thunder delays that match its distance.
- Counting seconds between flash and thunder gives the right distance.
- Night storms look correct: the landscape appears only in the flashes.
- Video of a full storm pass, day and night, referenced from
  `docs/screenshots/07/`.
- fmt, clippy and build clean; headers present; commits subject-only.
