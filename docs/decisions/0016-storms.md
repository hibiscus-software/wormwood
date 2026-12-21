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
grow in (cover 0.8, showers at 3 mm/h, a fresh breeze); the cell brings
the rest.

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
