# 0012 — Audio engine

Stage 05 asked for this note as `0005-audio-engine.md`; 0005 was already
taken by the sky.

## Needed

Spatial audio, per-voice low-pass and volume automation, buses, and
sample-accurate looping. Every parameter change must be smooth.

## Compared (all support Bevy 0.20)

- **Bevy's `bevy_audio`** (rodio). Plays, loops and pans with a simple
  spatial listener (ear positions and a distance gain). There are no buses
  apart from a global volume, no filters, no per-voice effects, and volume
  changes land at the next buffer unsmoothed. Fades would have to be done by
  hand each frame. Not enough for the wind ladder or air absorption.
- **bevy_kira_audio 0.27.1** (Kira). Channels act as buses and volume and
  panning are tweened. Spatial audio covers panning and volume by distance.
  Per-instance filters and effects are limited through the Bevy wrapper.
- **bevy_seedling 0.9.0** (Firewheel 0.15). An audio graph: buses are
  nodes, sampler pools route to them, and every sample can carry its own
  effect chain. That includes a volume node and a spatial node with
  inverse-distance attenuation, a distance low-pass for air absorption and
  panning. Every node parameter is smoothed in the audio thread, and
  samples loop and are scheduled sample-accurately. It reports audio-thread
  CPU as a Bevy diagnostic.

## Choice

**bevy_seedling =0.9.0**, default features. It is the only option with
every requirement built in, and the graph leaves room for later stages
(rain on surfaces, thunder rolling across the sky, reverb).

Bevy is now built with `default-features = false` and `2d`, `3d`, `ui`
listed explicitly, so its own `audio` feature (bevy_audio, rodio) is out of
the build. Two audio stacks would compete for the output device.

## How it is used

`src/audio/engine/`:

- Buses `AmbienceBus`, `WeatherBus` and `EffectsBus` feed the `MainBus`
  (master). Each follows its volume setting (perceptual) over 0.3 s.
- Pools: beds (a volume node per sample) and spatial sounds (volume and
  spatial nodes) for ambience and weather, plus spatial effects.
- The `SpatialListener3D` sits on the main camera.
- Distance: inverse law from 1 m. Air absorption low-passes to 2 kHz by
  1 km.
- The audio set and its gains are covered in
  [0013](0013-audio-set.md).
