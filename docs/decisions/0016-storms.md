# 0016 — Thunderstorms

Stage 07. The handoff names this note `0007-storms.md`; 0007 was already
the UI pack, so it takes the next free number.

## Storm cells (`weather::storm::cells`)

The weather simulation gives one state for the whole country, with a
`storm_energy` that the thunderstorm regime raises (and the climate makes
rare in October). A storm is not that state: it is a cell, a thing with a
place, a size, a heading and a life, and what the player gets depends on
where they stand relative to it.

**Births.** The storms keep their own clock in real seconds, cut into
120 s slots. Each slot rolls a hash of (weather seed, slot) against
`0.19 × energy^1.5`: with the regime at full energy that is a cell about
every ten minutes, none below an energy of 0.1, at most six alive. Same
seed, same storms. At startup the slots of the last longest lifetime are
replayed, so thundery weather starts with its cells already in the sky.

**Why real seconds.** Clouds drift and rain falls in real time whatever
the clock speed (0009, 0015); a cell that moved in game time would cross
the sky at 30× the wind at the default day length. Only the energy the
cells are born from follows the game clock.

**A cell.** Radius 1.8 to 3.6 km (of the rain area), top 6.5 to 11 km,
life 25 to 50 minutes, intensity 0.45 to 1 (all from its seed). It moves
with 85% of the wind at 3 km, between 5 and 18 m/s. It is born upwind so
that its nearest point to the player falls between 42% and 72% of its
life: 40% of the cells pass within 1.5 km (the player gets the core), the
rest 3 to 16 km to the side (a storm on the horizon).

**Life** (`lifecycle.rs`) is a set of smooth curves of the phase 0 to 1,
so nothing steps: the tower grows over the first third (building), the
anvil spreads and rain, outflow and lightning activity come up between
22% and 42% (mature from 30%), and from 62% they fade while the anvil
stays to the end (decaying from 70%).

**What a cell brings** (`passage.rs`), in the order it arrives at a point
on its track:

1. The anvil, then the base: the sky closes and the light falls (below).
2. A lull of the wind as the cell draws the air in, out to 6 km ahead.
3. The gust front: the edge of the cold outflow, which runs 1.2 radii
   ahead of the cell's centre growing to 2.2 as the cell matures (less
   behind it). Across about 220 m the wind turns to blow out of the
   storm at 7 to 16 m/s, gustiness rises, and the temperature drops 4 to
   9 °C over the next 1.5 km.
4. Rain, from 1.15 radii in, to 20 to 65 mm/h under the core, shifted
   15% of a radius downwind of the centre.
5. Clearing: the same in reverse behind it, with the cold pool and the
   anvil the last to go.

Wind, gustiness, temperature and humidity are written into
`WeatherState` after the simulation and before the wind and the rain
read it (`WeatherSystems::Storm`), so everything that follows the state
(grass, wind and rain audio, drying) follows the storm with no change.
Fields forced in the weather panel are left alone. Rain is added in
`precipitation::derive_rain` and the sky through `StormLocal`.

**The regime.** The thunderstorm preset used to be the storm: 12 mm/h
everywhere, closed sky, a squall. It is now the unstable air the cells
grow in: towering cumulus at 0.62 cover with gaps (so a storm can be
seen coming), a fresh breeze and no rain of its own. The cell brings the
rest.

**Darkening.** A cumulonimbus 8 km deep passes far less light than the
overcast law of the ambient pass gives (Kasten & Czeplak: 25% of clear
sky). `SkyAmbient` gets the cover over the eye (closed by the cell) and
a `gloom` factor on that law: 0.6 under the anvil, down to 0.18 under
the core of the strongest cell, about 4% of clear-sky light, which is
what is measured under severe storms (1 to 5 klx at midday). The
exposure follows half of that in stops: a cell overhead leaves the scene
about two stops darker than the overcast before it, which is the "dark
as evening" of a storm, and the eye's adaptation takes the rest.

**Debug.** `F6` brings a cell in from 5.5 km upwind with its rain about
to start. The weather panel shows the nearest cell and what the storms
do at the player. `WORMWOOD_CAPTURE_STORM` places one cell for a
capture.

## Storm clouds (`shaders/clouds/storm.wesl`)

A cumulonimbus is three to five times as deep as the cloud layer, so it
is not a preset of the layer. Each cell is a shape the cloud march fills
with the same noise as the layer:

- **Tower**: a column over the core from the layer's base to the cell's
  top (which grows over the first third of its life), flared at the
  base, narrower at the waist, domed. The low Worley octave of the shape
  noise moves its side by a third of its radius, which gives turrets one
  to two kilometres across; the outer part is eroded as cumulus is.
- **Anvil**: from a quarter of the life on, a wedge of ice cloud under
  the top, an ellipse reaching 1.3 to 4 radii ahead of the cell along
  its heading. Ice has a fraction of the water cloud's extinction, no
  sharp surface and no detail erosion (the detail noise showed as a
  lattice in it).
- **Marching.** The layer's stretch of the ray is marched as before (the
  tower inside the layer is part of the density there). A second stretch
  covers the heights above the layer's top where the ray passes the
  circle round a tower or an anvil. The two are marched nearest first.
  Without cells nothing changes and nothing costs.
- **Light.** The light march runs up to the storm's top. An anvil far
  above is beyond its reach, so it is added as an analytic optical depth
  (in the cloud shadow map too: the ground under an anvil loses the
  sun). A storm sample sees the sky through the cloud between it and the
  tower's side, not through a layer's depth: the flanks are lit, the
  middle of the base is dark. The ground's light on the base is a
  quarter of that under the open deck.
- **Rain.** A curtain under each cell, drawn with the showers' shafts
  (extinction from the cell's rain rate, trailing with the wind shear).
  At the player the cell's rain goes to the fog instead (40% of its
  extinction: the fog shades itself and would make a cloudburst as dark
  as a fog of that visibility), which closes the view to 1.5 km under a
  strong core.

## Lightning scheduling (`weather::storm::lightning`)

- **Rate.** A mature cell flashes 1.5 to 9 times a minute by its
  intensity, scaled by the activity curve of its life (none while it
  builds, most between 42% and 62%, fading with the rain). Ordinary
  single cells are measured at a few flashes a minute, strong ones at ten
  and more.
- **Timing.** Each cell integrates its rate into a charge and flashes
  when the charge reaches a threshold drawn from an exponential
  distribution (seeded by the cell and the flash's number). That is a
  Poisson process whose rate can change under it: irregular gaps, pairs
  in quick succession, long pauses, and the same sequence for the same
  seed.
- **Kind.** 8% of the flashes reach the ground when a cell starts to
  flash, 28% at its most active (ratios of 3 to 4 in-cloud flashes per
  ground flash are the mid-latitude norm, higher early in a storm).
- **Place.** In-cloud flashes sit in the tower (35% to 80% of its depth)
  or, once the anvil is there, four times in ten out along it. Ground
  flashes strike within 1.25 radii of the middle of the rain; the channel
  leaves the cloud base up to half the base's height to the side.
- **A flash** (`flash.rs`) is a list of strokes with luminous energies,
  not a brightness curve: 3 to 4 return strokes on average (up to 9) 35
  to 110 ms apart for a ground flash, the first the strongest, a quarter
  of them followed by a continuing current; 4 to 11 weaker, slower pulses
  over 0.2 to 0.6 s for an in-cloud flash. The energy of a first stroke
  (2.9e6 cd·s) is from Guo & Krider's optical measurements. Everything
  that shows a flash asks for the energy that fell into its frame, so the
  light is the same at any frame rate.
- **Debug.** `F7` strikes 900 m in front of the camera. The weather
  panel shows the flash rate and the latest flash (kind, distance,
  bearing, strokes, lux at the player, time to its thunder).

## Bolts (`weather::storm::lightning::bolt`)

- **Shape** (`channel.rs`). A stepped leader walked from the cloud base
  to the strike point: steps of 28 to 75 m, each keeping some of the last
  step's direction, some chance, and a pull towards the strike point that
  grows as it nears the ground; each step broken into three pieces with a
  smaller zigzag. That gives a mean turn of about 16° between pieces,
  which is what photographs of channels show at every scale (Hill 1968).
  One step in five of the main channel forks: a branch leaves at 17° to
  57°, wanders more than the channel, sinks, fades to its tip and stops
  in the air; branches fork again, less often. All from the flash's
  seed.
- **Light.** The frame's share of the flash's energy is spread along the
  main channel as cd per metre. Every return stroke lights the main
  channel; only the first lights the branches, because later strokes run
  down the one path that reached the ground. So the flicker of a flash
  and the brief show of its branches come from the stroke list, not from
  a curve.
- **Drawing.** Camera-facing quads, one per piece, in a pass after TAA
  and before bloom, added to the scene and depth-tested against it. The
  luminous sheath (0.3 m) is under a pixel at any distance, so a quad is
  at least 2.2 pixels wide and its luminance is the light per metre over
  the width drawn: a channel carries the same light at any distance or
  resolution. The fog's extinction (haze and rain) to the middle of the
  channel dims it, and its top fades into the cloud base.
- **Limits.** By day a channel a kilometre off is some tens of times
  over white. At night it is a million times over, and so is every
  branch; written as they are, bloom would fill the screen and the
  branches would be as bright as the channel. The value written is
  limited to 48 times white on the axis (bloom makes the glare from
  that), for a branch lower by its relative light to the power 0.6, and
  branches are drawn narrower. This is the one place the flash is not
  photometric, and it is on the display side.
- **Captures.** `WORMWOOD_CAPTURE_LIGHTNING=ground,<metres>[,<age>[,<seed>]]`
  holds a strike at an instant of its life.

## Flash lighting (`weather::storm::lightning::light`)

One resource, `FlashLighting`, is worked out each frame from the flashes
and read by everything they light.

- **The ground.** The flash that gives the most light at the player is a
  shadow-casting spot light where the flash is (40% of the way up a
  ground flash's channel; in the cloud for an in-cloud flash, with a
  quarter of its light), aimed at the player and wide enough for 320 m
  round them, its shadow map starting just short of that. Terrain, grass
  and props are lit by Bevy's own lighting, so wet ground and puddles
  catch it with their own roughness. A third directional light was
  ruled out: Bevy sorts directional lights by their shadow flag, and the
  sky, cloud and rain shaders index the sun and the moon by position;
  the atmosphere would also treat it as a sun. A point light would
  render six shadow faces of the whole field. The light is kept on for
  the first four frames of the game so its shadow pipeline is built
  before the first flash.
- **The clouds.** Each flash lit this frame (up to four) is a source in
  the cloud march. Inside cloud its light diffuses instead of being
  lost: the glow falls as 1/r from the flash's middle (the fluence of a
  point source in a scattering medium is 1/(4πDr), D taken as 60 m) and
  by e every 3 km for what leaks out. The same sources light the rain
  shafts and the shower round the eye as lights in clear air (1/r²).
  While a flash lights the clouds the temporal history is weighted 0.2
  instead of 0.9, or the flash would show at a tenth of its light and
  linger for ten frames.
- **The rain.** The rain pass gets the direction and illuminance of the
  flash light and adds the drops' forward-scattered glint and an even
  share, as for the sun. But lightning freezes rain: a streak is a
  drop's path over the eye's integration time, and a stroke's light
  lasts a small part of it, so the flash lights a twentieth of each
  streak, at a place of its own, and not the path. Lit whole, a close
  night strike in a downpour was a screen of white lines (the drops
  throw the light forwards, five times brighter than white paper, and
  the squall makes the streaks long). All the returned light belongs in
  the lit piece, twenty times brighter; it is drawn twice as bright, the
  rest being highlight there is no room for. Splashes are lit as before.
- **Exposure.** The exposure is scripted from the sun, the moon and the
  cover; it never meters the image, so a flash cannot move it (nothing to
  switch off). What needs handling is the range: a strike a kilometre off
  gives 180 lx, a thousand times what the night exposure is set for, and
  shown as it is every night flash is a white frame. Light at the player
  passes unchanged up to a quarter of the metered illuminance; above
  that each stop counts for less, 3.5 stops at most. A night strike
  lights the land to about a stop and a half over a normal exposure
  (bright, hard, readable); by day the same strike adds a few percent.
  The cloud glow is held the same way: if its middle would be over three
  times white the whole glow is scaled to that, keeping its shape.
- **Photosensitivity.** Graphics setting "Lightning flashes" (`Full`,
  `Reduced`, `Minimal`; `lightning_flashes` in the settings file).
  `Reduced` halves the light, lowers the ceiling to 2.2 stops and the
  cloud limit to 1.2, and averages each flash's light over a quarter of
  a second, which removes the flicker of the return strokes (the
  frame-to-frame swing falls by more than half): a flash becomes one
  soft swell. `Minimal`: a fifth of the light, 0.8 stops, 0.6 s. The
  bolt's channel is drawn from the same windowed light at these
  settings.
- **Captures.** `WORMWOOD_CAPTURE_LIGHTNING=cloud,<metres>` holds a
  flash inside the cloud.

## Thunder (`audio::weather::thunder`)

- **Inventory.** Nothing new was downloaded or generated. The thunder set
  is Cody's ElevenLabs takes already prepared for stage 7 (listed in
  `assets/audio/manifest.ron` and `CREDITS.md`, built locally, not
  committed; see 0013). 46 takes, 48 kHz / 24-bit:

  | ID | Takes | Length | Heard as | Used for |
  | --- | --- | --- | --- | --- |
  | T07 | 4 | 1.5 s | tearing sizzle | ground strike within 350 m |
  | T01 | 8 | 10 s | sharp crack, short decay | ground strike, to 300 m alone, gone by 2.5 km |
  | T02 | 6 | 20 s | long roll | with the crack, 0.35 s behind it |
  | T03 | 8 | 15 s | rolling boom | ground flash around 2.5 km; tails |
  | T04 | 8 | 18 s | distant rumble | around 7 to 8 km; tails |
  | T05 | 6 | 15 s | very distant, lows only | 14 km and beyond |
  | T06 | 6 | 12 s | in-cloud, overhead | in-cloud flash within 4 km |

  The Sonniss bundles were not searched: they are not on this machine,
  and the set above already covers every distance with six or more takes
  (T07 has four; it is the one short of the six-variation rule, and only
  plays inside 350 m).
- **Delay.** Each recording starts when its sound arrives: distance to
  the nearest part of the flash (the channel for a ground flash, the
  discharge's middle for one in the cloud) over 343 m/s, in the same real
  seconds the cells move in. The takes begin with 0.1 to 1.8 s of
  near-silence, which would put the count out by up to 600 m, so the bank
  now measures each take's onset (first 10 ms within 20 dB of its
  loudest) and the take is started that much early. A strike so close
  that the sound is due before the lead-in has played starts inside the
  take. Counting seconds from the flash and multiplying by 343 gives the
  distance the weather panel shows.
- **Layers, not filters.** Recordings made at each distance are
  crossfaded with equal power on the logarithm of the distance (rungs in
  the table). A close ground strike is sizzle, crack and roll together; a
  flash in the cloud has no crack, and overhead it is T06, which crosses
  the sky along the discharge while it plays.
- **Length and tail.** The far end of a discharge 1.5 km or longer is
  heard as a second, more distant rumble: 60 % of its length farther
  away, so later and duller, at 0.6 of the level. A long anvil crawler
  therefore rolls for many seconds more than a short flash. Takes never
  repeat back to back, and each peal plays up to 6 % faster or slower,
  which moves its pitch and length together.
- **Level.** Full within 300 m, then distance to the power −0.3 (−5.5 dB
  at 2.5 km, −10 dB at 14 km), fading to nothing by 25 km; the gains per
  ID in `audio_levels.ron` do the rest of the staging (see the mix
  below). Outdoors the fall is the distance itself, 40 dB over the
  audible range, which no playback system holds next to rain; this keeps
  the order and about half the range. A flash of one or two strokes is up
  to 3 dB quieter than one of three or more.
- **Tone.** On top of the recordings' own character, a low-pass at
  6 kHz·km over the distance (6 kHz at 1 km, 600 Hz at 10 km, floor
  250 Hz), which is the spatial node's own one-pole filter.
- **Direction.** The engine's spatial node attenuates from 1 m, right for
  a bush and wrong for a channel kilometres long, so its distance law is
  switched off for thunder: each recording is placed 100 m from the
  listener towards its source and follows as the listener turns. Close
  strikes pan firmly (0.6), far thunder arrives from a wide part of the
  sky (0.3), and the stereo takes keep their width.

## Storm mix

- **Rain and wind follow the cell by themselves.** The rain sound reads
  the rain rate at the player and the wind sound the wind field, and the
  cell's passage writes both (the core's rate; the lull, the gust front
  and the squall into the mean wind and its gustiness). A strong cell
  takes the rain ladder to its fourth and fifth rungs and the wind to its
  top one, with buffeting and howl; a test in `audio::weather` holds that.
  Nothing was added for it.
- **Thunder against the rest.** Measured on the prepared files (400 ms
  windows, both channels): under a strong core the rain and wind beds
  together run at −21 dB RMS and peak at −5 dBFS. The thunder takes are
  peak-normalised transients with 11 to 18 dB between their loudest
  400 ms and their peak, so at full scale a close crack is only 5 dB over
  that rain and thunder from 5 km is level with it. Turning thunder up
  clips; turning the storm down makes the storm small. So the room is
  made underneath: while a peal is loud everything but thunder is held
  down (`engine::Ducking`, two volume nodes the ambience and weather
  pools pass through; thunder has its own pool past them). 12 dB under a
  strike within 300 m, 8 dB at 6 km, nothing beyond 12 km, where thunder
  is one sound among others and a dip would be heard as pumping. It
  comes on in 0.12 s as the sound arrives (not when the take's lead-in
  starts) and lets go with a 4 s time constant, about a peal's own decay.
  It is also what the ear does after a crack.
- **Result**, simulated from the recordings with the game's weights and
  gains, twelve random take combinations each:

  | Thunder | Loudest 400 ms | Held down | Over the beds | Peak with beds |
  | --- | --- | --- | --- | --- |
  | ground strike, 150 m | −16 dB | 12 dB | +17 dB | −5 dBFS |
  | ground, 1 km | −18 dB | 12 dB | +15 dB | −5 dBFS |
  | ground, 2.5 km | −20 dB | 11 dB | +12 dB | −5 dBFS |
  | in-cloud, 5.5 km (overhead) | −21 dB | 8 dB | +8 dB | −7 dBFS |
  | in-cloud, 8 km | −22 dB | 6 dB | +5 dB | −7 dBFS |
  | ground, 10 km (fair weather here) | −25 dB | 2 dB | +11 dB | −11 dBFS |
  | ground, 20 km | −32 dB | 0 | +2 dB | −19 dBFS |

  The first five rows are against the core's beds; the last two against
  a moderate wind bed (−34 dB), which is what plays while a storm is
  still far off. The 5 dB left under full scale is for peals that
  overlap: a strong cell flashes every eight seconds and a peal lasts
  ten to twenty.
- **Not checked by ear.** These numbers come from the files and the
  code's arithmetic; nobody has listened to it yet. The dip's depth and
  release (`DUCK_DECIBELS`, `DUCK_RELEASE` in `audio::weather::thunder`)
  and the seven thunder gains are the things to tune by ear.

## Captures and what was checked

`docs/screenshots/07/`, all from `WORMWOOD_CAPTURE_STORM` (one strong
cell on a track over the camera, Thunderstorm preset), 14:00 and 23:00:

- `storm_pass_day.webp`, `storm_pass_night.webp`: time-lapses of a whole
  pass, 21 stills each: the cell from 14 km out to overhead looking
  towards it (north-west), then to 14 km gone looking after it. It grows
  as it comes (phase 0.2 to 0.8 of its life). In the night one every
  second still holds a flash (in the cloud, or a ground strike at
  1.1 km) and the others none: with no flash the frame is black.
- `day_1` to `day_7`: the tower and anvil on the horizon at 8 km, the
  shelf and rain curtain at 6 km, the gust front, the core, the back of
  the storm, clear air behind it, and a strike 1.3 km off in the rain.
- `night_1` to `night_7`: a flash in the cloud 14 km and 6 km off, the
  dark between flashes, a strike at 1.1 km in the downpour (land lit,
  rain frozen), a flash overhead in the core, a strike behind the rain,
  and the storm leaving.

**These are not video.** The handoff asks for video of a pass; the
capture tool writes stills and there is no encoder on this machine
(no ffmpeg), so the pass is shown as time-lapses of held frames, without
sound. Nothing in them shows the flicker of the strokes in motion or the
thunder. A real-time recording with sound is still to be made (F6 brings
a cell in, F7 strikes 900 m ahead; the weather panel shows the last
flash's distance and the seconds until its thunder).

Checked otherwise:

- Delay: tests hold that the first sound of every peal arrives at
  distance / 343 m/s to within a metre's worth, from 120 m to 12 km, and
  a run with a cell overhead logged each peal scheduled at that delay.
  The takes' lead-ins are measured and taken off (see Thunder).
- The thunder and the mix have not been listened to (see Storm mix).
- GPU time, 1280×720, High, from the same runs: 11.0 ms with the cell
  14 km off, 10.8 to 11.4 ms as it arrives and passes over (the cloud
  march is 1.3 ms before and 0.6 ms under the core, where the rays end
  early). A held ground flash adds 2.7 ms for the flash light's shadow
  view; in play that is paid only in the frames a flash lasts.
