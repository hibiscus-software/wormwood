# 0011 — Weather simulation

Stage 05, `src/weather/simulation/`.

## A pure function of seed and clock

The weather is computed from `(seed, WorldClock)` each frame instead of
being stepped from the last frame. It follows any time scale, scrubbing
and day jumps with no extra work, and "same seed and date give the same
weather" holds by construction (tested by walking one simulation to a date
and asking another directly).

## Regimes: a Markov chain over 2-hour slots

- Slots are counted from 2000-01-01 00:00 UT. The chain is extended lazily
  and cached (about 115 k slots up to 2026, a few milliseconds once).
- A regime persists for a slot with chance `1 − 2 h / mean duration`
  (clear and overcast 40 h, broken 28 h, rain 12 h, fog 8 h, storms 3 h).
  Fog burns off faster around midday.
- Otherwise the next regime is drawn with odds of
  `climate share / duration × how naturally it follows × time of day`.
  Dividing the share by the duration makes the long-run share of time match
  the month's climate (clear and overcast days, fog, wet and thunder days).
  Fog prefers night, showers and storms the afternoon.
- Over 25 years the monthly mean cover comes within about 0.1 of the
  station's total cloud (slightly cloudier, in line with the art direction).
  Regimes last about 21 h on average.
- The value at a moment is a quadratic B-spline through the previous,
  current and next slots' regimes. Values and their rates are continuous, and
  no regime changes faster than over one slot.

## From regime values to weather

Regimes hold the sky and *anomalies*: temperature relative to the month's
mean, and wind for a month with a 2.5 m/s mean. `compose` then adds:

- the climate's mean temperature, humidity and wind;
- the daily cycle (`diurnal.rs`): temperature lowest at sunrise and highest
  at 14:30 solar time, with a range from the climate widened under clear sky
  and damped by cloud; humidity highest at dawn; the surface wind's
  afternoon peak and evening calm;
- radiation mist only in damp, still air, with standing fog cleared by wind
  (dawn fog follows from the two);
- seeded smooth noise for cover, cloud base, speed and the wind direction,
  which veers and backs about the prevailing westerly by up to ±100°;
- showers gated on and off within their regime;
- snow below about 1 °C;
- wetness from the rain of the last three days in fixed half-hour bins,
  drying faster when warm, plus dew in near-saturated air.

## Forcing

Keys `1` to `5`, the debug panel and captures force a regime. A forced blend
runs on real seconds and works on the regime values before `compose`, so
forcing and releasing (`0`) never jump: temperature stays tied to the
climate and the daily cycle throughout. Per-field overrides replace values
last.

## Dynamic wind

- Speeds: the state's wind is at 2 m. The Beaufort scale and the station
  record are at 10 m, related by a log profile over grass (z0 = 3 cm,
  × 1.38).
- Windy spells (a 40 h noise) strengthen any regime by up to 2×, so a
  storm on a windy afternoon reaches a gale. Calm comes from fog, still
  nights and the evening calm.
- Gusts have three layers in one texture: fronts (about 12 m), gust groups
  (the same texture at 8× scale, about 100 m) giving bursts and lulls, and
  flutter. The shaping's mean over the field is removed (`gust_bias`), so
  the local speed averages to the mean wind at any gustiness (tested).
- `GustField` keeps the texture bytes on the CPU and `Wind::speed_at`
  repeats the shader's bilinear read and shaping. Sound uses it, so a gust
  is heard where and when the grass shows it.
- The direction veers and backs over hours (simulation) and wanders up to
  ±12° over tens of seconds in gusty wind (`world::wind`).
- Aloft the wind is the gradient wind, veered 25° and growing slowly with
  height. It carries the clouds faster than the surface wind.
