# Handoff 05 — Weather core, dynamic wind and audio foundation

Requires stages 01 to 04 (including 02b). Read `CLAUDE.md` and
`docs/art-direction.md` first; the standing rules (git identity and
subject-only commits, license header, categorized layout, CC0 high-res
textures, verify APIs against Bevy 0.20 before writing) apply here unchanged.

Goal: one weather simulation that owns the state of the air and drives clouds,
fog, wind and (in later stages) rain, storms and snow. Wind becomes dynamic and
visibly changes how grass moves. Sound arrives in the project, starting with
wind.

## New standing rule: audio (add to `CLAUDE.md`)

- Use existing professional recordings. Do not synthesize a sound when a real
  recording or a convincing generated one exists. Three allowed sources, in this order:
  1. **Sonniss GDC Game Audio Bundles** (free, royalty-free, commercial use,
     no attribution). Professional field recordings; first choice for wind,
     rain, thunder, foliage and ambience. Read the license file shipped with
     each bundle before using it and follow it. In particular: the raw sounds
     may not be redistributed on their own, and they may not be used to train
     AI models. So Sonniss files, raw or processed, are never committed to
     git. They live under gitignored paths and are listed in a manifest
     (bundle year, file name, what it is used for) so the set can be rebuilt.
  2. **Freesound, filtered to Creative Commons 0**, or other clearly CC0
     libraries, for anything the bundles lack. These may be committed through
     Git LFS.
  3. **Sounds Cody generates with ElevenLabs** on a paid plan. He supplies
     them as 48 kHz WAV files named by ID and take (`R03_02.wav`) under
     `assets/source/audio/elevenlabs/`, following his sound list. Use them
     where they beat the recordings above or fill a gap. They arrive as
     30-second non-looping takes: build `tools/make_loop` to stitch several
     takes of one ID into a long seamless loop with equal-power crossfades.
     Record in `CREDITS.md` that they are AI-generated. They are 16-bit, which
     is accepted for this source only. Prepare them as set out under
     "Preparing ElevenLabs takes" below before any of them is stitched or
     played.
- Nothing else. No sounds ripped from games or films, no "free" sounds with
  unclear, attribution-required or non-commercial terms.
- Start each audio task with an inventory: search the bundles' file lists for
  suitable recordings, shortlist the best, record the picks in
  `docs/decisions/`. Cody downloads the bundles (they are tens of GB) and
  points `tools/fetch_audio` at them.
- Highest quality offered: 48 kHz / 24-bit WAV or FLAC minimum, 96 kHz where
  available. Untouched sources under `assets/source/audio/`.
- Loops must be seamless and long (60 s or more) so repetition is not audible.
  One-shots need at least 6 variations each.
- Every sound is listed in `assets/audio/CREDITS.md`: name, author or
  library, source, license, format. `tools/fetch_audio` rebuilds the set from
  the manifest; Cody runs it.
- Mix in real-world terms: distance attenuation, air absorption (high
  frequencies fall off with distance), no clicks, no audible loop points, no
  sudden level jumps.

### Preparing ElevenLabs takes

A review of the first delivery (239 files, all 57 IDs) measured the problems
below. The raw takes cannot be used as they are. Build `tools/prep_audio` to
fix them, run it before `tools/make_loop`, and keep the untouched files under
`assets/source/audio/elevenlabs/`. The tool writes prepared files to a
separate folder and prints a per-file report (loudness, true peak, stereo
correlation, share of energy below 80 Hz, start and end level).

1. **Names.** The takes may arrive with ElevenLabs default names in folders
   named by ID (`Rain/R03/Field_recording_of_m_#2-….wav`). Rename them to
   `R03_02.wav`, numbering takes in file-name order.
2. **Loudness does not follow intensity.** As delivered, strong wind (W04,
   about -13 LUFS) is louder than the gale (W05, -15), heavy rain (R04, -11)
   is louder than the downpour (R05, -14), and both ladders jump more than
   20 dB in one step (W03 is -33, R03 is -36). Takes of one ID differ by up
   to 7 dB. So:
   - Measure integrated loudness (ITU-R BS.1770) and normalise every loop
     take to one reference, -28 LUFS, with a ceiling of -1 dBTP. Lower the
     gain of a take that would exceed the ceiling; never limit or clip.
   - Normalise one-shots as a group per ID: one gain for all takes of the ID,
     set so the loudest take peaks at -1 dBTP. This keeps the natural
     variation between takes.
   - Playback level comes from data, not from the file. Put a gain per ID in
     `assets/data/audio_levels.ron` and tune it so each ladder (W01 to W05,
     R01 to R05) rises steadily with intensity.
3. **Clipping.** Report any take with samples at full scale (W04, W05, R04
   and F09 each have one). List them in `docs/decisions/` for Cody to check
   by ear; do not repair them.
4. **Stereo width.** Measure the correlation between left and right. Above
   0.97 the take is mono: W03, W09, A04, T01, T03, T05, T06 and F04 are mono
   in every take. Load mono takes as mono sources and place them with the
   spatial engine. Never crossfade a mono take with a wide take of the same
   ID in `make_loop` (W06 and W07 mix both); stitch each width separately
   and use the larger set.
5. **Rumble.** High-pass at 70 Hz, 12 dB per octave, any take with more than
   a third of its energy below 80 Hz, except wind W03 to W06 and all thunder,
   where the low end is wanted. A01, R01 and F03 are known cases.
6. **Cut-off tails.** Some one-shots end before they have died away (T01,
   T06, all of T07). Give every one-shot a 5 ms fade-in, and a fade-out
   of 0.3 to 1 s when its last 100 ms is above -60 dBFS.
7. **Loop ends.** The loop takes have no fades and their first and last two
   seconds match within a few dB, so crossfades of 2 to 4 s work. Skip any
   take whose start and end levels differ by more than 6 dB.
8. **Bandwidth.** About a dozen IDs have nothing above 14 to 16 kHz. Leave
   them as they are; do not add synthetic highs.

Six IDs were regenerated in a second delivery (`REDO.zip`). Use them as
follows:

- **A07, F05, R06:** use only the second-delivery takes.
- **F02:** use second-delivery takes 2 and 3 with first-delivery take 1.
  Second-delivery take 1 swells too much to stitch with the others.
- **R13:** use only takes that hold a single drip. `prep_audio` counts
  onsets in every one-shot (peaks more than 12 dB above the level between
  them) and sets aside any take with more than one. That leaves three takes
  from the first delivery and five from the second.
- **T06:** both deliveries are mono. Use the second and move the source
  across the sky in the engine over the length of the sound.

## Read first

- What Bevy 0.20's built-in audio can and cannot do (buses, filters, spatial
  audio, smooth parameter changes). Compare with the maintained audio crates
  that support 0.20. Pick one, pin it, record why in
  `docs/decisions/0005-audio-engine.md`. Required: spatial audio, per-voice
  low-pass and volume automation, buses, sample-accurate looping.
- How stage 04 exposed weather presets and `FogState`, and how stage 03 reads
  `world::wind`.

## Layout

```
src/weather/
  state/            # WeatherState: the single source of truth
  climate/          # monthly normals, season from date
  simulation/       # regime changes, fronts, diurnal cycle
  wind/             # speed, gusts, direction; feeds world::wind
  debug/            # weather panel, force/override controls
src/audio/
  engine/           # backend setup, buses, listener
  ambience/         # time-of-day and season bed
  weather/wind/     # wind layers
assets/data/climate.ron
assets/audio/
```

## Work

1. **WeatherState.** Continuous values, no enums in the hot path: cloud
   coverage and type, fog density and height, wind direction, mean speed and
   gustiness, precipitation intensity and type, air temperature, humidity,
   surface wetness, storm energy. Clouds, fog, grass and audio read only this.
   Stage 04 presets become targets the simulation blends toward.
   Commit: `add weather state`
2. **Climate.** `assets/data/climate.ron`: monthly normals for the Polesia
   region near 51 N (mean and range of temperature, cloudiness, fog frequency,
   precipitation frequency and amount, wind speed, thunderstorm days). Take
   them from a published climate-normals source for a nearby station and cite
   it in the file. Season is derived from `WorldClock` date. Nothing may be
   hard-coded to October.
   Commit: `add climate data`
3. **Simulation.** Seeded and deterministic. Weather regimes change over hours
   with smooth transitions, weighted by the month's climate. Diurnal cycle:
   temperature curve, dawn fog, afternoon wind peak, evening calm. Respects
   `WorldClock` time scale.
   Commit: `add weather simulation`
4. **Dynamic wind.** Mean speed on the Beaufort scale from calm to gale. Gusts
   as moving fronts in the wind field, direction that veers over time, lulls
   between gusts. Wind aloft is faster than at the surface and moves the
   clouds; surface wind moves grass.
   Commit: `add dynamic wind`
5. **Grass response.** Bend angle, sway frequency and flutter scale with local
   wind speed. Calm: nearly still, small independent motion. Breeze: visible
   waves. Strong wind: blades pressed flat in the wind direction with fast
   tip flutter, gust fronts clearly travelling across the field.
   Commit: `add grass wind response`
6. **Audio engine.** Listener on the player camera. Buses: master, ambience,
   weather, effects. Volume settings per bus. Smooth parameter changes only.
   Commit: `add audio engine`
7. **Wind audio.** Layered loops by wind speed (light air, breeze, strong,
   gale) crossfaded continuously, plus a grass-rustle layer scaled by local
   wind and grass density, and gust swells triggered when a gust front in the
   wind field actually reaches the listener. Direction is audible. Low rumble
   and howl only at high speeds.
   Commit: `add wind audio`
8. **Ambience bed.** Quiet rural bed that varies with time of day and
   weather. Kept sparse; stage 09 makes it seasonal.
   Commit: `add ambience bed`
9. **Debug panel.** `F4`: live weather values, force any value, jump to a
   regime, change the seed.
   Commit: `add weather debug panel`

## Acceptance

- Left running at a fast time scale, weather changes on its own, believably,
  with no pops in clouds, fog, light or sound.
- What you see and hear agree: a gust visibly crosses the grass and is heard
  as it arrives.
- Same seed and start date reproduce the same weather.
- Video or screenshot sets for calm, breeze and gale in `docs/screenshots/05/`.
- Frame time and audio CPU cost reported.
- fmt, clippy and build clean; headers present; commits subject-only.
