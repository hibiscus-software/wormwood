# Handoff 06 — Rain and wetness

Requires stages 01 to 05. Read `CLAUDE.md` and `docs/art-direction.md` first;
the standing rules (git identity and subject-only commits, license header,
categorized layout, CC0 high-res textures, licensed field-recorded audio per `CLAUDE.md`, verify
APIs against Bevy 0.20 before writing) apply here unchanged.

Goal: rain from drizzle to downpour, driven by `WeatherState`, that changes the
air, the ground and the sound of the world. Wetness is half of this stage:
rain that leaves surfaces dry looks fake.

## Read first

- Bevy 0.20 options for GPU particles and custom instanced rendering. Record
  the choice in `docs/decisions/0006-rain.md`.
- How the terrain and grass materials from stage 03 can take extra inputs
  (wetness, puddle depth) without forking them.

## Layout

```
src/weather/precipitation/
  rain/             # streak rendering, splashes, distant rain shafts
  occlusion/        # top-down depth so rain stops under cover
src/weather/wetness/  # wetness and puddle maps, drying
src/audio/weather/rain/
assets/shaders/weather/
assets/audio/weather/rain/
```

## Work

1. **Intensity model.** Precipitation intensity is continuous, in mm per hour:
   drizzle (under 1), light (1 to 2.5), moderate (2.5 to 10), heavy (10 to
   50), violent (over 50). Drop size, fall speed, density and streak length
   all follow intensity. Driven only by `WeatherState`.
   Commit: `add rain intensity model`
2. **Rain rendering.** Lit streaks in a volume around the camera, slanted by
   the wind field and lit by the scene (dark against sky, catching light
   against dark ground). Never visible as a flat overlay. Top-down occlusion
   so rain does not fall under cover (stage 08 trees, later buildings).
   Commit: `add rain rendering`
3. **Distance.** Rain reduces visibility in step with intensity through
   `FogState`, and falling rain is visible as grey shafts under distant cloud.
   Commit: `add rain visibility`
4. **Splashes and ripples.** Impact splashes on ground, ripple rings on
   standing water, density tied to intensity.
   Commit: `add rain splashes`
5. **Wetness.** A wetness map that rises with rain and falls with drying, where
   drying speed depends on temperature, wind and sun. Wet surfaces get darker
   albedo and lower roughness according to porosity. Grass blades pick up a
   wet sheen and droop slightly when soaked.
   Commit: `add surface wetness`
6. **Puddles.** Water collects in terrain low points from a puddle map, with
   depth that grows and recedes over time. Puddles reflect the sky and are
   disturbed by rain and wind. Soil around them turns to mud.
   Commit: `add puddles`
7. **Rain audio.** Layered by intensity and crossfaded continuously: sparse
   individual drops, steady rain, heavy rain, downpour roar. Separate
   surface layers for rain on grass, bare soil and standing water, mixed by
   what is actually around the listener. Close detail layer plus distant wash.
   A sheltered state (duller, more distant) with a hook for later roofs.
   After rain: dripping that fades out as surfaces dry.
   Commit: `add rain audio`
8. **Budgets.** Particle counts and map resolutions per quality tier. Target
   at High: heavy rain within 1.5 ms at 1440p.
   Commit: `tune rain budgets`

## Acceptance

- Drizzle, steady rain and downpour each look and sound distinct and blend
  smoothly as intensity changes.
- Ground darkens, puddles form in hollows, and everything dries over a
  believable time after rain stops.
- Rain direction, grass motion and wind sound agree.
- Screenshot or video sets for each intensity, plus a wet-to-dry sequence, in
  `docs/screenshots/06/`.
- fmt, clippy and build clean; headers present; commits subject-only.
