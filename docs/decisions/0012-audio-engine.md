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

## Cost (stage 05, Ultra, 1600 x 900)

Measured with capture runs (`docs/screenshots/05/`), each averaging 1200
frames:

| Wind | Frame time (eye / grass / 8 m up) | Audio thread |
| --- | --- | --- |
| calm 0.2 m/s | 16.9 / 16.7 / 19.5 ms | 0.48–0.50 % |
| breeze 4 m/s | 17.3 / 16.7 / 19.7 ms | 0.50–0.52 % |
| gale 14 m/s | 17.0 / 16.8 / 19.7 ms | 0.57–0.58 % |

The audio share is Firewheel's own measure: the time spent rendering
audio as a share of real time on the audio thread. It covers 13 looping
voices (wind ladder, howl, buffeting, grass, three ambience beds) plus
swells. No frame-time cost from the audio engine was measurable. Earlier
unfocused-window captures in this stage ran 22.8 to 23.2 ms before it and
23.2 ms after it, within run-to-run noise. Those runs used other times of
day and views, so this is not a controlled comparison.
