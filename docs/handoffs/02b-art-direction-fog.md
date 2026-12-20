# Handoff 02b — Art direction, atmosphere retune and fog

Runs after stage 02 and before stage 03. Read `CLAUDE.md` first; its standing
rules (git identity and subject-only commits, license header, categorized
layout, CC0 high-res textures, verify APIs against Bevy 0.20 before writing)
apply here unchanged.

Goal: lock the look of the project and retune the stage 02 sky to match it,
then add fog. Stages 03 and 04 follow the art direction written here.

## Art direction

Write this section to `docs/art-direction.md` and add a short "Art direction"
section to `CLAUDE.md` that points to it.

Photorealistic, grounded, late-Soviet northern Ukraine. The mood of the
exclusion-zone games (S.T.A.L.K.E.R., Escape from Tarkov) without their
content.

- **Place and season.** Polesia lowlands, about 51 degrees north. Default date
  mid-October. Flat to gently rolling, damp, neglected land.
- **Light.** Mostly overcast or broken cloud. Soft, low-contrast daylight, low
  sun angle, long twilight. Direct sun is an occasional break, not the norm.
- **Colour.** Muted and slightly cool. Olive, ochre, straw and grey-brown, not
  saturated green. Neutral-grey skies. No teal-and-orange grading, no fantasy
  colour.
- **Air.** Always some haze. Ground mist at dawn and dusk, thinning by midday.
  Distant terrain fades into grey.
- **Ground.** Short, unkempt, partly dead grass over damp soil, with bare and
  muddy patches. Nothing lush, nothing manicured.
- **Realism first.** The mood comes from weather, light and materials, not
  from heavy filters. Physically plausible values everywhere. Post-processing
  stays subtle.
- **Reference only.** Use those games as mood reference. Never use or imitate
  their assets, textures, logos, maps or names.

## Layout

```
docs/art-direction.md
src/core/time/            # default date and latitude
src/sky/atmosphere/       # retuned parameters
src/sky/fog/              # new: height fog, volumetric fog, time-of-day drive
src/render/grading/       # new: colour grading and final-image settings
```

## Read first

- Bevy 0.20: distance fog, volumetric fog and fog volumes, and how they
  interact with the procedural atmosphere. Check whether an exponential height
  fog exists in-engine; if not, evaluate a small custom pass. Do not add a
  third-party fog crate without recording why in `docs/decisions/0002b-fog.md`.
- Bevy 0.20 colour grading and tonemapping options.

## Work

1. **Art direction docs.** Write `docs/art-direction.md` from the section
   above and link it from `CLAUDE.md`.
   Commit: `add art direction`
2. **Defaults.** `WorldClock` default latitude 51 N, default date 15 October,
   default start time 09:00. Keep them configurable.
   Commit: `set default date and latitude`
3. **Atmosphere retune.** Raise haze (aerosol density) to a damp autumn day
   while staying physically plausible. Horizon should be pale and soft, zenith
   a washed-out blue when clear. Keep the clear-sky case correct; stage 04
   adds the overcast.
   Commit: `retune atmosphere`
4. **Fog.** Height-based fog with density falling off with altitude, plus
   volumetric fog near the camera so sun and moon shafts appear when the light
   is low. Fog colour and brightness come from sky and sun lighting, not a
   fixed colour. Density is driven by time of day (thickest around dawn, light
   haze at midday, building again at dusk) and exposed as a `FogState`
   resource so stage 04 weather presets can drive it. No banding, no visible
   fog "wall", no flicker when the camera moves.
   Commit: `add fog`
5. **Grading.** Filmic tonemapper, slightly lowered saturation, neutral-cool
   white balance, gentle contrast. Very light film grain and vignette, each
   with an off switch. Values in settings, not hard-coded.
   Commit: `add colour grading`
6. **Night.** Nights are dark but readable under moonlight; fog picks up
   moonlight. No blue-tinted "movie night".
   Commit: `tune night look`

## Acceptance

- At 07:00 the terrain sits in mist with visible depth layering; by 13:00 it
  is a hazy, soft day; dusk brings the mist back.
- The image reads as a real overcast-capable autumn landscape, not a stylized
  one, and matches `docs/art-direction.md`.
- Screenshots at 07:00, 13:00, 17:30 and 23:00 in `docs/screenshots/02b/`.
- Fog and grading frame time reported per quality tier.
- fmt, clippy and build clean; headers present; commits subject-only.
