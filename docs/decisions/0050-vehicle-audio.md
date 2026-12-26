# 0050 — Vehicle audio: the UAZ-469 (handoff V9)

The jeep's sound: the engine by speed and load, the starter by the
battery, the tyres by the ground, and a sound for every door, lever,
switch, repair and failure the vehicle tells of. Everything is driven by
one `audio` block in the vehicle's data file; a vehicle without it is
silent.

**Not heard.** All of this was checked by tests on the numbers the mix
asks for (33 new tests, the 807 that were there pass unchanged). Nobody
has listened to it and the game was not started with it: the worktree it
was built in has no textures. Every gain is a first value set by the
figures. What only an ear can judge is the list at the end.

## The sounds as prepared

Cody's ElevenLabs set: 100 files, 48 kHz 16-bit stereo, converted from
MP3 (nothing above about 16 kHz). `tools/fetch_audio --takes <folder>`
copies a flat folder of `<ID>_<NN>.wav` into
`assets/source/audio/elevenlabs/first/<ID>/`; `tools/prep_audio --stage
109` and `tools/make_loop --stage 109` build them into
`assets/audio/vehicle/uaz469/` (65 MB, not committed, like the rest).

Three things were added to the tools for this set:

- **`own_length` loops.** A loop of 3 to 15 seconds cannot be stitched
  from takes to 60 s. `make_loop` closes each on itself: it trims up to
  0.25 s off the end to where the end is most like the start, and
  crossfades the end into the start with equal power (0.5 s, or shorter
  where a shorter one fits the two ends better: the horn's is 80 ms).
  It then measures the join: the step in level and in colour (four
  bands) across it, in 100 ms windows, against the 95th percentile of
  the same steps everywhere else in the loop, and prints `CHECK` where
  the join's is the larger and above 1.5 dB (level) or 3 dB (colour).
- **`cut`.** One-shots cut out of a longer take by time windows: three
  relay ticks from V36's primary take, four wiper sweeps from V38's.
- **`--onsets`** on `prep_audio` prints where the events in a take are,
  which is how the windows were found.

The manifest's Primary takes are the ones used for loops. The alternate
loop takes (V12, V19, V21, V22, V24, V25, V26, V35, V42, V43, V44, V45,
V46 have two) are in the source folder and not used.

### Loops

| ID | Sound | Length | Join |
| --- | --- | --- | --- |
| V01 | Starter | 4.35 s | clean |
| V02 | Starter, weak battery | 4.42 s | CHECK: level 3.4 dB (3.4 elsewhere) |
| V05 | Engine, idle | 9.35 s | CHECK: level 1.8 dB (1.3), colour 2.8 dB (2.1) |
| V06 | Engine, low | 9.27 s | clean |
| V07 | Engine, mid | 9.39 s | CHECK: level 1.8 dB (1.1), colour 1.5 dB (0.9) |
| V08 | Engine, high | 9.47 s | clean (level 1.4 dB against 0.8, under the 1.5 dB mark) |
| V09 | Engine, overrun | 9.44 s | clean |
| V12 | Steam | 9.26 s | clean |
| V19 | Brake squeal | 4.26 s | clean |
| V21 | Body rattle | 14.37 s | CHECK: level 8.3 dB (7.8) |
| V22 | Canvas | 14.47 s | clean |
| V23 | Tyres, tarmac | 9.44 s | clean |
| V24 | Tyres, gravel | 14.48 s | clean |
| V25 | Tyres, grass | 14.38 s | clean |
| V26 | Tyres, mud | 14.26 s | CHECK: level 4.0 dB (3.2), colour 5.4 dB (5.1) |
| V27 | Skid | 4.29 s | clean |
| V35 | Horn | 2.88 s | clean (80 ms crossfade) |
| V42 | Wrench | 9.27 s | CHECK: level 35.9 dB (35.8) |
| V43 | Wheel nuts | 9.41 s | clean |
| V44 | Jack | 4.49 s | CHECK: level 22.2 dB (24.3), colour 16.9 dB (16.1) |
| V45 | Fuel pour | 9.32 s | CHECK: level 6.9 dB (4.3) |
| V46 | Coolant pour | 9.35 s | CHECK: level 11.7 dB (7.9) |

Nine are flagged. Two of them are steady sounds where a step is most
likely to be heard as a repeat: **V05 (idle)** and **V07 (mid revs)**.
V02 and V26 are at the edge. V21, V42, V44, V45 and V46 are made of
separate events (knocks, ratchet clicks, glugs) with steps as large all
through them, so the join is one more event; what may be heard in those
is the rhythm repeating every 4 to 14 s, not the join.

### One-shots

One take: V04 (catch), V11 (stall). Two: V03, V10, V13, V15, V37, V39,
V40. Three: V14, V16, V17, V18, V20, V28 to V34, V36 (cut), V41, V47,
V48. Four: V38 (cut).

With so few takes each playing is varied (`audio.variation`): a take
other than the last one played, pitch within 4 %, gain within 1.5 dB.

**Would gain most from more takes**, in order: V20 (bump: heard every
few seconds off road), V14 (gear change: hundreds of times an hour),
V36 (relay: 3 ticks a second), V38 (wipers), V13 (backfire and misfire:
two takes, and a rough engine pops often), V29/V30 (doors), V37
(switch), V28 (impact), V04 (one catch for every start).

## The engine

Four loops under throttle and one for the overrun. Each stands for one
engine speed, its home, in data.

### Home speeds as measured

A four-cylinder four-stroke fires at rpm / 30 Hz. The strongest lines of
each loop between 12 and 320 Hz (`make_loop` prints them) and an
autocorrelation of its envelope gave:

| Loop | Found | Read as | Home |
| --- | --- | --- | --- |
| V05 idle | firing at 18.7 Hz; harmonics at 92.8, 149.8, 207.8 Hz | 560 rpm | 560 |
| V06 low | 43.7 Hz; strongest line its second harmonic, 87 Hz | 1,310 rpm | 1310 |
| V07 mid | lines at 95.8 and 242 Hz; envelope repeats at 48.2 Hz | 96.4 Hz firing, 2,890 rpm (or 48.2 Hz, 1,446 rpm) | 2890 |
| V08 high | line at 106 Hz; envelope repeats at 121.7 Hz | 121.7 Hz, 3,650 rpm (or 106 Hz, 3,180 rpm) | 3650 |
| V09 overrun | 41.7 Hz; strongest line 82.6 Hz | 83 Hz, 2,500 rpm | 2500 |

The handoff's starting figures were 700 / 1,500 / 2,500 / 3,600.

- **The idle loop is slower than the jeep's idle** (560 against 700
  rpm), so at idle it is played at the top of its range, +25 %. That is
  the largest stretch anywhere in the mix and is on the list to hear.
- **V07 and V08 are ambiguous**: generated sound has no true firing
  order, and each has two readings. The ones chosen keep the ladder
  rising and near the handoff's figures. If the note sags or jumps on
  the way up through 2,000 to 3,500 rpm, the other reading of V07
  (1,446) or V08 (3,180) is the first thing to try: one number each in
  `uaz469.ron`.
- A 50 Hz line (and 100, 150, 200) is in several unrelated takes (V12,
  V43, V46, the horn): hum from the generator, not engine.

### The mix (`audio::vehicle::engine`)

- **Ladder.** The two loops around the engine's speed are heard, with
  equal power between them on a logarithmic scale of rpm; below the
  first home the first alone, above the last the last alone.
- **Pitch.** Each loop plays at rpm / home, held within `pitch_range`
  (0.75 to 1.25).
- **Overrun.** `o = (1 - smoothstep(throttle 0.03..0.25)) x
  smoothstep(rpm 1,000..1,500) x coupled`, where coupled is the clutch
  in a gear and nothing in neutral. The ladder is multiplied by
  cos(o pi/2) and the overrun loop by sin(o pi/2): constant power, and
  no overrun at idle, in neutral or with the clutch down.
- **Load.** `EngineState.load` moves the gain from -4 to +3 dB and the
  low-pass from 3 kHz to 14 kHz (logarithmic).
- **Roughness** (`WearState.roughness`) wobbles the idle layer only: up
  to 6 % of pitch and 35 % of gain, at about 3 Hz, two wanders that do
  not repeat together.
- **Misfire.** The loops fall to 0.35 for 0.04 s a missed turn, and V13
  pops quietly, at most every 0.25 s.
- **Start.** The starter loop while `cranking`; V04 on `EngineStarted`;
  the loops come in from 0.5 s after it over 1.2 s. **Stop.** V10 on
  `EngineStopped` and the loops go over 0.5 s; a stall or a seizure
  plays V11 and cuts them in 0.25 s.
- **Starter.** `WearState.starter_speed` 0.85 and above is V01 alone,
  0.6 and below V02 alone, equal power between; pitch from 1.0 at full
  speed to 0.8 at 0.55, below which it does not turn and `StarterClick`
  is all there is.
- 40 % of the engine's power comes from the exhaust at the tail and
  the rest from the engine bay: the same loops on two emitters.

Tested at idle, 1,500, 2,500, 3,600 rpm and the limiter, on and off the
throttle, in and out of gear: the shares' power is 1 everywhere, every
pitch is in range, and over a sweep of 300 to 4,700 rpm no share moves
more than 0.006 and no pitch more than 0.003 for 1 rpm.

**Smoothing.** Throttle and load are followed over 0.08 s before they
reach the mix. Each voice's gain and low-pass are smoothed by its volume
and filter nodes in the audio thread; the pitch is sent as a ramp over
the frame (`PlaybackSettings::speed_to`), because the sampler does not
smooth its speed.

## The road (`audio::vehicle::rolling`)

- Each axle plays the loop of each kind of ground one of its wheels is
  on. Gain: `((speed - 0.3) / 16.4)^0.7` (m/s), times the square root
  of the wheel's load over its load at rest. Pitch 0.8 at a standstill
  to 1.25 at 100 km/h. Silent when stopped and with the wheel in the
  air. Sand borrows gravel (-4 dB), snow grass (-3 dB), water mud.
- **Skid** (V27): on hard ground, from the tyre's peak slip to 2.5
  times it, and only while the tread slides faster than 0.5 m/s. On
  loose ground there is no skid: the ground's own loop is up to 80 %
  louder, and a locked wheel still plays it.
- **Flat tyre**: its loop at 0.8 of the pitch and 1.5 of the gain.
- **Brake squeal** (V19): between 1 and 15 km/h with the pedal down.
- **Rattle** (V21): by how fast the wheels move up and down, and by the
  roughness of the ground at speed.
- **Canvas** (V22): from 40 km/h of air over it (road speed plus 0.7 of
  the wind), full at 90.
- **Bump** (V20): when a wheel's load crosses 2.2 times its load at
  rest, loudest at 4.5, at most every 0.3 s a wheel.

## Inside and outside (`audio::vehicle::cabin`)

A listener inside the cab's box (data, in the vehicle's frame) is
inside; the amount moves over 0.3 s. How open the cab is adds up from
its panels (a front door 0.5, a rear door 0.4, the windshield 0.6, the
tailgate 0.3) and the top (0.9 without it).

- Engine, tyres, body, work and horn, heard from inside a shut cab:
  -4 dB through a 2.2 kHz low-pass. Open, as outside.
- The cab's own sounds (switches, levers, key, seat, relay, wipers):
  +4 dB to a listener inside; from outside a shut cab -14 dB through
  1.8 kHz.

**The soft top** has no fitted state in the vehicle: its nodes are
always drawn. `audio.soft_top: true` stands for it until it can be
taken off.

**Rain shelter.** Found: `audio/weather/rain/shelter.rs` casts its rays
against `GameLayer::Terrain` only, so the jeep was never cover and rain
in the cab sounded like rain in the open. Now `CabCover` (written here:
how far the listener is inside a cab with its top on) is taken with the
rays' cover, whichever is more. Rain *on* the canvas is a sound the set
does not have.

## Playing it (`audio::vehicle::voices`)

A pool of its own (`VehicleVoices`, up to 96 voices, to the effects
bus): each voice has a volume, a low-pass and a spatial node. A loop
gets a voice only while it is heard; it starts silent, fades in, and is
given back a quarter of a second after it has faded out.

**Cut-off** by class, in data: engine 400 m, tyres 150 m, body 120 m,
cab 25 m, work 60 m, horn 800 m. A class fades over the last tenth of
its distance and nothing is asked for beyond it. A vehicle further than
its furthest class is not looked at.

**Voices**, counted in the test: one jeep driving on gravel with its
horn on asks for 9 loops (two engine layers at the engine and at the
exhaust, two axles, rattle, canvas, horn); five side by side ask for
45. Idle and standing, a jeep is 4. Working out the mix for five takes
under 0.1 ms a frame. **The audio thread's cost was not measured**:
that needs the game running with a device.

Missing files: the loader says once, at startup, which sounds are not
built; those are never asked of the audio engine.

## What plays what

As the handoff's table, with these choices:

- `GearChanged` is also sent for the transfer case; V14 plays only when
  the gear itself changed, and `TransferShifted` plays V16.
- Panels' messages are sent when a panel arrives. Their sounds are
  played from what is seen instead: V29 (latch) as a door begins to
  open; V30 so that its loudest moment meets the end of the closing.
  The hood's close (V32) is timed the same way, which starts it 0.8 s
  early. The spare carrier and the windshield have no sounds and borrow
  the tailgate's and the hood's, quieter.
- Wipers: V38's take sweeps unevenly about every 0.8 s and the jeep's
  wipers take 0.67 s, so it cannot run as a loop in step with the
  arms. One of four cut sweeps is played as each sweep begins.
- Work: fitting or removing a wheel is the wheel nuts (V43); any other
  part and the two repairs are the wrench (V42); the jack V44; fuel
  V45; coolant, oil and the drain V46; the siphon V45 at -8 dB.
- `IgnitionTurned` clicks for every position.

## Wanted sounds

No sound in the set; what plays now in brackets.

- Tyre burst (`TyrePunctured`: V28 at -10 dB, pitched up).
- Flat tyre rolling: flapping rubber and rim (the surface loop, lower).
- Lamp glass breaking (`LampBroken`: nothing).
- A leak: dripping or hissing (`LeakStarted`: nothing).
- Rain on the canvas top, from inside.
- Wiper motor loop, for under the sweeps.
- Spare carrier swinging and latching; the windshield folding down.
- An idle recorded nearer 700 rpm.

## For the next audio pass

Reported by Cody in play during VT1 and left for the mix (handoff
VT1b); nothing was changed for either.

- **The jeep heard from inside its cab is too quiet.** What sets it:
  `audio.cabin.outside_heard_inside` in
  `assets/data/vehicles/uaz469.ron` (`gain_db: -4.0`,
  `cutoff_hz: 2200.0`), which the engine, tyres, body, work and horn
  go through for a listener in a shut cab; under it the engine's
  layers `V05` to `V08` and the overrun `V09` in
  `assets/data/audio_levels.ron` (-8, -5, -3, -1 and -7 dB) with
  `engine.load_gain_db` on top. The cab's own sounds are
  `audio.cabin.close_gain_db` (+4 dB) over `V36` to `V41`.
- **The starter is too quiet.** `V01` (strong) and `V02` (weak), both
  -4 dB, the solenoid's click `V03` (-14 dB) and the catch `V04`
  (-6 dB) in `assets/data/audio_levels.ron`. From inside the cab they
  also lose the 4 dB of `outside_heard_inside`, so the two may be one
  fault.

## For the trucks

The jeep's set is not pitched down for them. Each needs its own V01 to
V11 and V13, and its own heavier V20, V23 to V30, V35 and V14 to V18;
the small cab sounds (V36, V37, V39 to V41) and the work sounds can be
shared.

**Petrol V8 truck (GAZ-66):**

- Engine: idle, low, mid, high and overrun loops of a low-compression
  carburettor V8, with the cooling fan's roar in the high one.
- Starter (strong and weak), the catch, run-down, stall, backfire.
- Gearbox whine in the lower gears; the long lever's clunk; the
  transfer case and the front axle lever.
- Wide off-road tyres on tarmac (a loud hum), gravel, grass, mud; skid.
- Air: tyre inflation system hiss, if it is modelled.
- Tilt cab: the cab latch and the cab going over. Steel doors, heavier
  than the jeep's. Tailboard chains and drop. Canvas tilt flapping.
- Leaf springs and body: a heavier bump, a load bed's rattle.
- Horn (lower), drum brakes' squeal and their hydraulic-vacuum hiss.

**Diesel V6 truck (Ural, YaMZ-236):**

- Engine: idle (a slow, uneven clatter), low, mid, high, overrun, with
  the injection knock in all of them.
- Starter: a 24 V starter's slower, heavier churn; a long catch with
  smoke; a shudder on shut-down.
- Air brakes: compressor loop, governor cut-out spit, brake application
  hiss, release, the parking brake's dump.
- Gearbox: a slow, heavy change; double-declutch clunks; grind.
- Six big tyres on each surface; skid; the tandem's bump.
- Exhaust brake, if fitted. Engine fan. Turbo: none on the 236.
- Cab doors, hood sides (it opens in two halves), tailboard.
- Air horn.

## To check in game

By ear; every gain is one line in `assets/data/audio_levels.ron`, and
every other number one line in the `audio` block of
`assets/data/vehicles/uaz469.ron`. The Vehicle tab (F4) has a Sound
page: the loops playing with gain, pitch and low-pass, the inside
amount, solo and mute for each sound, a button for each one-shot, and
the voice count.

1. It starts at all: no error in the log about the vehicle voices, and
   no warning of sounds not built.
2. **Idle (V05)**: played 25 % fast. Does it sound like this engine at
   idle, and can the loop's repeat or join be heard (9.4 s)?
3. Rev slowly from idle to the limiter in neutral: one engine all the
   way, no sag, jump or doubling near 1,300, 2,900 and 3,650 rpm. V07's
   join.
4. Lift off in third at speed: the overrun comes in without a hole or
   a bump, and goes when the throttle comes back.
5. Under load up a hill against the same speed on the flat: louder and
   brighter, not just louder.
6. Start with a full battery, a tired one, a flat one: the drag, the
   pitch, then only the click. The catch (V04) over the loops coming
   in: no gap, no double start.
7. **V10** switching off, and a stall (V11): the loops go under them
   without a cut.
8. **V13**: a backfire on a sharp lift, and misfires on a rough engine
   (Wear page): loud enough, not too often.
9. A worn engine at idle: uneven, not seasick.
10. Each ground under the tyres, and the change from road to verge with
    two wheels on each. Stopped: silent.
11. **V27**: lock the wheels on tarmac, then on gravel and grass (no
    squeal there, the ground louder).
12. **V19**: the brakes at walking pace. Too much, or not heard?
13. A flat tyre (Wear page): lower and rougher; a burst.
14. Bumps (V20) off road and landing from a drop: not too many.
15. Rattle (V21) on rough ground and canvas (V22) above 40 km/h and in
    a wind. Do their loops repeat audibly?
16. Inside with the doors shut against outside: duller and a little
    quieter inside; open a door and it brightens; get out and in again
    with no step. From outside, the switches barely heard.
17. Doors: the latch as it opens, the slam landing as it shuts. The
    hood's slam meeting the hood. The tailgate both ways.
18. **V36**: the relay with the lamp, both on and off. **V38**: one
    sweep a sweep, in step with the arms.
19. Switches, key, handbrake, gear lever, transfer lever, the grind.
20. Horn: starts and stops clean, no click; heard from far off.
21. **V42 and V43**: fit a battery and change a wheel; the jack; fuel,
    coolant and oil; the siphon; the drain. The loops stop when the
    work stops or is let go.
22. Steam (V12) on an overheated engine.
23. Rain: sitting in the jeep it sounds as under a roof.
24. Five jeeps running near each other: nothing drops out (voice count
    on the Sound page), and no crackle.
25. Drive away from a running jeep left behind, and back: it fades with
    distance and is not cut off.
