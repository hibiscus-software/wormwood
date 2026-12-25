# 0045 — Wear and failure (UAZ-469, handoff V7)

The jeep wears as it is driven and fails with a warning first. All of it
is one `wear` block in `assets/data/vehicles/uaz469.ron`, scaled by
`wear_scale`; a vehicle without the block does not wear. Nothing here
is filmed: every number below is printed and asserted by a test.

## How it is built

- `Parts` is still the truth and now carries `wear: Wear` (engine
  condition, seized, leaks, broken lamps, the seed and its generator).
  `PartsState` carries what the rest reads: `engine: Health` (whether it
  runs and starts, power, misfires, starter speed, idle shift), one
  `Tyre` per wheel (grip, tread cut, rolling drag, drop) and the lamps.
- `wear::step::tick` is a pure step fed a `Sample` (engine speed, load,
  temperature, each wheel's speed, slip, surface and knock). The game
  runs it in `FixedUpdate` before the powertrain's supplies; the debug
  panel's ageing and the numeric tests run the same step from a duty
  cycle (`wear::age`, a mixed-roads cycle of 12 minutes).
- A new part is exactly neutral (every factor 1.0 or 0.0), so the V6b
  numbers are bit-identical with fresh parts: the seven V6b handling
  tests and the whole course pass unchanged with wear running.
- Wear per step at 60 Hz is below what an `f32` condition can hold, so
  each rate collects in an `f64` and is paid out in grains (1e-4 of the
  engine, 0.01 of a part's 100, 1 ml of oil).
- Chance is a seeded generator on the vehicle (`seed: 469`): the same
  seed and the same driving give the same punctures.
- A tyre's puncture lives on the item (`Instance.puncture`), so a flat
  wheel taken off is still flat on the ground and when it is refitted.
  `src/inventory/instance.rs` gained that one field; another session
  has uncommitted work in the same file, so expect a small merge there.

## Rates (as shipped)

| What | Rate |
| --- | --- |
| Engine | 0.004 an hour; x4 at 4,000 rpm, x8 worked hard cold, x100 above 105 °C, x1500 boiling, x3 on low oil |
| Engine's effect | torque down to 0.6 at 0.2; dead below 0.1; starting up to x2.5 slower; idle wanders up to ±90 rpm |
| Oil | burns 0.012 L/h at 2,000 rpm, x10 worn out; pressure x0.5 worn out, thins 1.2 % per °C above 95 |
| No oil | seizes after 60 s under load, about 4 times that at idle |
| Plugs | 0.01 an hour; x150 on the choke; x4 behind a worn engine |
| Plugs' effect | misfire from 0.5, most at 0.15; below 0.2 it runs on three (0.75 torque, starts 4 times in 10) |
| Choke | wanted below 50 °C for the first minute; without it x3 to x4 to start, 0.7 torque, a quarter of the firings missed |
| Battery | holds down to 0.4 of its charge worn out; cranks at condition^0.3, 1.33 % less per °C below 5; clicks below 0.55 of full cranking speed |
| Radiator | leaks below 0.7, up to 0.1 L/s standing empty at 0.05 |
| Overheating | 105 °C: 0.85 power. 115 °C: 0.6 power, boils off 0.1 L/s. 125 °C: stops, will not start above 95 °C, seizes after 20 s of being turned |
| Tyres | 0.000025 a km (40,000 km); x30 sliding; tread matters from 0.6 down to 0.1, up to a quarter of the grip on wet and loose ground |
| Punctures | 0.0002 a km new, x40 bald, x1.5 to x2 off the road; slow ones take 2 to 5 minutes to go flat |
| A flat | sits 6 cm low, half the grip, 0.10 rolling drag; above walking pace it costs the tyre 1.0 a km |
| Knocks | a wheel hit harder than 10 (load x lean of the ground x speed) loses 0.01 a point and may burst, surely at 40 |
| Impacts | from 8 km/h: radiator 0.015 per km/h; lamps from 25, sure at 60; engine 0.01 per km/h above 50; the underside holes the sump or a tank one time in two |
| Leaks | sump 0.003 L/s, tank 0.02 L/s down to a fifth |
| Fuel | below 5 L on a slope over 8° it starves 9 s in 10 |
| Engine kit | 45 s, wrench set, +0.35 up to 0.8; two for a seized engine (comes back at 0.35); also mends a holed sump; engine stopped and under 60 °C |
| Patch kit | 30 s, lug wrench, wheel jacked; not below 0.2 |

## Measured

Two hours of mixed roads (80 km) on a healthy jeep: engine 0.992, plugs
0.980, tyres 0.997, oil 5.77 of 5.8 L, coolant 13.0 of 13 L, hottest
86.6 °C, no event. Everything still Good.

No coolant:

| | Idling from warm | On the road |
| --- | --- | --- |
| To 105 °C | 2.7 min | 1.0 min |
| 105 to 115 °C | 1.5 min | 0.5 min |
| 115 to 125 °C | 1.5 min | 0.6 min |
| Power at each | 0.85, 0.60, none | the same |
| Engine after | 0.84 | 0.94 |

It starts again (below 95 °C) after 8.2 min with the hood shut and 4.1
min with it open. Pushed on at 125 °C it seizes after 20.0 s.

No oil: the lamp at once (pressure 0), seized after 60 s under load,
227 s at idle.

| Engine | 0 to 60 km/h | Idle | Oil per 1000 km | Starts (warm) | Panel |
| --- | --- | --- | --- | --- | --- |
| 1.0 | 11.9 s | 700 rpm steady | 0.30 L | 0.8 s | Good |
| 0.5 | 18.0 s | 661 to 727 rpm | 1.99 L | 1.2 s | Worn |
| 0.2 | 28.1 s | 650 to 764 rpm | 3.00 L | 1.5 s | Poor |

Engine kit on a 0.3 engine: 0.65; a second reaches 0.8; a third is not
offered. Two kits on a seized engine: 0.35, "Poor", and it runs.

| Plugs | Misfires a minute (idle / 2,500 rpm) | Warm start | Panel |
| --- | --- | --- | --- |
| 1.0 | 0 / 0 | 0.8 s | Good |
| 0.4 | 17 / 96 | 1.0 s | Worn |
| 0.15 | 56 / 281, on three cylinders | 1.6 s when it catches (4 in 10) | Poor |

Cold start at 0 °C: 1.7 s with the choke, 6.2 s without. The choke left
out for ten minutes: plugs 1.0 to 0.76, idle 400 rpm high, half as much
fuel again, smoke 0.3.

| Battery | 8 °C | −10 °C |
| --- | --- | --- |
| 1.0 | 349 rpm, fires in 1.6 s | 278 rpm, fires in 1.8 s |
| 0.4 | 264 rpm, fires in 1.8 s | 211 rpm, does not fire |
| 0.1 | clicks | clicks |

Radiator at 0.3: 2 L a minute, overheating on the road after 5.3 min
with 2.5 L left, empty after 6.2 min. Topped up, it is under 105 °C
again in 16 s and carries on (and goes on leaking).

Tyres. Bald tyres on gravel for an hour (seed 469): one slow puncture
at 43 min, flat 2.2 min later; the same again with the same seed, not
with 470. A burst at 40 km/h on tarmac, a second of nothing, then the
brake key:

| Wheel | Stops in | Aside | Heading out by |
| --- | --- | --- | --- |
| Front left | 32.0 m | 0.1 m | 0.3° |
| Front right | 32.8 m | 0.0 m | 0.5° |
| Rear left | 21.8 m | 0.1 m | 0.3° |
| Rear right | 21.8 m | 0.0 m | 0.5° |

(The hands keep the line, so the pull is small; a flat front locks
early and the brake foot eases, so it stops 10 m longer.) 500 m on a
flat at 20 km/h leaves the tyre at 0.49; at 1 km it is gone and the
corner is on its drum. Patched: holds air, as worn as it was, kit used
up. Changed for the spare: the flat goes with the wheel.

Impacts, on the course:

| | Struck at | Radiator | Lamps | Engine |
| --- | --- | --- | --- | --- |
| Wall at 10 km/h | 8.7 km/h | 0.99 | whole | 1.00 |
| Wall at 30 km/h | 29.4 km/h | 0.68, leaking | whole | 1.00 |
| Wall at 60 km/h | 59.4 km/h | 0.23, leaking | both broken | 0.91 |

A 15 cm kerb at 30 km/h: knocks of 22, 22, 28 and 40; tyres at 0.88,
0.87, 0.82 and 0.70, two of them burst. Climbed at 5 km/h: nothing.
Dropped onto a rock: one blow to the underside (14 km/h) and nothing
to the front. Of 200 such blows 44 hole the sump and 46 a tank. A holed
tank is down to a fifth after 26 min, a holed sump empty after 32 min.

## Handling with wear

Fresh tyres: the seven V6b tests pass unchanged.

| Tyres | 40 m circle, tarmac | Key turn at 30 km/h: gravel | Dry grass | Wet grass |
| --- | --- | --- | --- | --- |
| Four at 0.2 | front first, 0.75 g | 3.2° | 2.9° | 4.1° |
| Rear at 0.2, front new | front first, 0.75 g | 5.0° | 6.3° | 7.8° |

With worn rears the key's steering limit follows the rear axle's grip,
which is why it stays under 10° there too. One flat at 40 km/h, keys
let go for 3 s, then a steering key held 3 s towards the flat:

| Flat | Ground | Pull in 3 s | Key held |
| --- | --- | --- | --- |
| Front left | tarmac | 0.4 m | 1.4° side-slip, no spin |
| Rear left | tarmac | 0.4 m | 2.7°, no spin |
| Front left | gravel | 0.7 m | 2.3°, no spin |
| Rear left | gravel | 0.8 m | 7.2°, no spin |

## How each warning shows

- Temperature: the gauge, then the lamp at 105 °C and "Overheating" on
  the condition panel; `SteamStarted` and `WearState.steam` from 115 °C;
  the engine pulls less at each stage before it stops.
- Oil: the pressure gauge falls with a worn or hot engine; the lamp at
  no pressure; "Leaking" beside the oil level.
- Engine: Good / Worn / Poor / Failed on the panel; slower to 60, a
  wandering idle, `WearState.smoke` and `roughness`.
- Plugs: `Misfire` messages and roughness from 0.5, a shudder on three
  cylinders, slower starts.
- Choke: a cold engine stumbles without it; left out it idles fast,
  smokes and fouls the plugs.
- Battery: `WearState.starter_speed` falls (the starter drags), then
  `StarterClick`.
- Radiator: "Leaking" on the panel, `LeakStarted`, the coolant level.
- Tyres: the word on the panel and in the item inspector;
  `TyrePunctured`, a growing pull, then `TyreFlat` and "Flat".
- Impacts: `ImpactTaken` with its zone and speed; `LampBroken`, and the
  headlamp is dark.
- Fuel: the gauge, and below 5 L the engine starves on slopes.
- Repairs refuse in words: "Stop the engine", "Engine is too hot", the
  tool, the kit; "Tyre is past patching", "Jack it up first".

The HUD feed and the item inspector use the same four words; a part
shows its word with the percent as the unit.

## Choices worth knowing

- 125 °C is read as: no power, the engine stops, and it is "cooked"
  until it is back under 95 °C. It seizes only if it is kept turning
  (dragged in gear) within 2 °C of 125 for 20 s.
- A seized engine is not locked against the wheels: in gear it can
  still be dragged round.
- The idle circuit opens further for an engine that gives less, so a
  worn engine idles rough at its speed and not at half of it.
- A tank's leak stops for good at a fifth (the hole is that high).
- A broken headlamp is dark; its lens still shows the switch's glow.
- The blow's zone is where the push comes from in the body's frame;
  contacts below the axle line that do not push down are the underside.
- The wheel knock is load over resting load, times the lean of the
  ground under the wheel, times road speed. Travel rate was tried first
  and burst tyres on ripples and landings.
- The cold-start check on the course (`Check::Idle`) now works the
  choke as a driver would.
- Stamina: nothing here touches it. A repair is ordinary `Work` on
  foot; a seated body spends none, failure or not (the existing
  `a_carried_body_is_at_rest`).
- Step 0 of the handoff (handbrake on dry tarmac) was not done; Cody
  has not asked for it.

## Debug (the Vehicle tab's Wear page)

The debug panel (F4, see 0046), Vehicle tab, Wear page: wear scale,
clock (x1, 10, 60, 600), seed with Reseed, "Age it an hour of mixed
roads"; a button for each failure (slow puncture or burst on a chosen
wheel, radiator, sump and tank leaks, overheat, seize, break the
headlamps, foul the plugs, tired battery, flat battery, mend
everything); a slider for the engine, the coolant temperature, every
fitted part and every fluid; and a log of what the wear said.

## What the next handoffs need

- V9 (sound): `Misfire`, `StarterClick`, `EngineSeized`, `SteamStarted`
  / `SteamStopped`, `TyrePunctured`, `TyreFlat`, `ImpactTaken` (zone,
  km/h), `LampBroken`, `LeakStarted` / `LeakStopped`, `RepairStarted` /
  `RepairEnded`; and from `WearState`: `roughness` for the idle,
  `starter_speed` for the starter's pitch.
- V10 (smoke and steam): `WearState.smoke` (0 to 1: a worn engine
  and a choke left out both add to it), `steam`, the three leak flags for drips.
- V11 (wrecks): a wreck is a `Parts` with its `wear` set (seized, leaks,
  broken lamps, flats by `Fit.puncture`); `wear::age::drive` ages one
  by hours of the duty cycle, seeded.

## To check in game

1. F4, Vehicle, Wear: "Age it an hour" a few times, then drive: the idle, the words
   on the condition panel, the gauges.
2. F4, Vehicle, Wear: "overheat": gauge, lamp, loss of power, it stops; open
   the hood and wait; it starts again.
3. F4, Vehicle, Wear: "radiator leak": top it up with water and carry on.
4. F4, Vehicle, Wear: "burst" on a front wheel at 40 km/h: the pull and the
   stop; jack, patch it; then change a flat for the spare.
5. Drain the oil and run it: the lamp, then it seizes; two engine kits.
6. Foul the plugs, flatten the battery: the starter and the click.
7. Drive into a wall at 30 and at 60 km/h; a kerb at 30.
8. Start it cold without the choke, then with it.
