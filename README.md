# wormwood

An open, walkable outdoor world built with [Bevy](https://bevy.org) 0.20 and
[Avian](https://github.com/avianphysics/avian) 0.8 physics.

## Running

```sh
cargo run --features dev     # fast iteration build (dynamic linking)
cargo run --release          # optimized build
```

Requires Rust 1.97.1 or newer. Textures are not in the repository; build them
locally with the two commands under "Texture pipeline" (the game runs
without them, using procedural stand-ins).

The game runs on the first slice of the map, the 2 km square round
Pervomaisk (`assets/maps/slice01/`). `map: Test512` in the settings file,
or `WORMWOOD_MAP=test512` for one run, gives the 512 m of generated hills
the character and vehicle test scenes, the films and the unit tests use.
The ground map of a map is kept in the user cache folder between runs;
`WORMWOOD_GROUND_CACHE=0` makes it afresh every time. See
`docs/decisions/0040-slice-terrain.md`.

`WORMWOOD_WORLD_OFFSET=5000,5000` (a debug switch) loads the map that many
metres from the origin, to see what distance does to precision. See
`docs/decisions/0049-big-map-groundwork.md`.

Beyond the slice the land runs on to the horizon from two coarse rasters
(`far_height.png`, `far_colour.png`). They are a placeholder, made by
`python tools/map/gen_far_placeholder.py` (numpy and Pillow), until the big
map exists.

Its roads, tracks and footpaths are on the ground, with a plain slab
standing in for the Tysna bridge until the real one is built. See
`docs/decisions/0041-roads.md`.

## Controls

| Input             | Action                              |
| ----------------- | ----------------------------------- |
| Left click        | Capture the mouse (it is captured by itself as the loading screen lifts) |
| Esc               | Pause menu (again: resume)          |
| Mouse             | Look                                |
| W A S D           | Move                                |
| Shift             | Sprint, standing and forward only (or fly faster) |
| Space             | Jump; stands a crouched body up, raises a prone one to the crouch (free-fly: up) |
| C                 | Crouch or stand (to the last crouch height used) |
| C held + wheel    | Set the crouch height, a step a notch |
| X                 | Prone, and back to the stance before |
| Caps Lock         | Slow walk on / off                  |
| Q / E             | Lean left or right while held (Settings, Controls, Mouse and lean, Lean toggle makes it a toggle); a sprint ends it |
| Left Alt + A / D  | Smooth lean: moves while held and stays where it is left; Q or E clears it. A and D do not strafe while Left Alt is held |
| Ctrl              | Free-fly: down                      |
| M held + wheel    | Zoom the minimap (40 to 320 m)      |
| F                 | Use what you are looking at: pick it up or carry it in both hands (a pack is put on if none is worn), open or close a vehicle's door, hood, tailgate, spare wheel or fuel cap, get in a seat, fit or remove a part at its place, work the jack, pour or siphon (held). With something carried and nothing under the crosshair: put it down. In a seat: a tap uses what is looked at (another seat, a door), a hold of 0.4 s gets out |
| Wheel             | With more than one thing F could do: move the highlight in the small panel by the crosshair. In the view round a vehicle: the camera's distance (3 to 9 m) |
| V                 | In a seat: the view from the eyes, or round the vehicle (the mouse turns the camera about it). Nothing on foot |
| 2 / 3             | Bring up the weapon on the sling / on the back, or put it away if it is the one in the hands (Settings, Controls, Weapons rebinds them). Carrying something, picking up, using an item, working on a vehicle and sitting in a seat sling it; it comes up again afterwards |
| Right mouse       | Aim the weapon in the hands: held, or a toggle (Settings, Controls, Mouse and lean). Settings, Controls, Weapons rebinds it to a key or another mouse button. Sprinting and being off the ground lower it |
| Left mouse        | The trigger of the weapon in the hands (rebindable on the same page). Aiming or not: not aiming, the rifle comes up to a point-fire hold for the shot. Not while a screen is open, the left hand is off the rifle, the handle is being worked or at a sprint |
| T                 | Work the charging handle of the weapon in the hands (rebindable) |
| R                 | Reload the weapon in the hands: the fullest magazine carried goes in, the old one is put away. On a double feed that is known, clears it (rebindable) |
| Y                 | Fast reload: the old magazine is let fall |
| U / I             | Check the magazine / look into the chamber (on the Checked readout, the look names a stoppage) |
| B                 | Fire selector of the weapon in the hands: Safe, Semi, Auto and round again |
| J / K             | Fold or unfold the stock / draw it out or push it in |
| Tab               | Open or close the Gear screen; Esc also closes it. The world keeps running |
| F1                | Check HUD: a tap shows the hidden HUD groups and the bearing for 3 s, a hold while held |
| Shift + F1        | Toggle free-fly camera              |
| F2                | Toggle physics debug rendering      |
| F3                | Toggle debug overlay                |
| F12               | Screenshot to Pictures/Wormwood     |
| [ / ]             | Scrub time backward / forward       |
| P                 | Pause or resume the world clock     |
| - / =             | Halve / double the time scale       |
| PageDown / PageUp | Previous / next day                 |

### The debug panel

F4 opens one window (Dear ImGui) with a tab for each debug panel:
Weather, Character, Items, Vitals, Vehicle and Weapon. The tabs scroll
when they do not fit, and the Vehicle tab has pages of its own. It is
worked with the mouse: while it is open the pointer is the window's, so
the view does not turn and the gear lever does not move; shut it (F4 or
its cross) to have them back. A text field that is being typed in has
the keyboard. The sections below say what each tab does.

### Weather (temporary debug controls)

| Input             | Action                                                   |
| ----------------- | -------------------------------------------------------- |
| F4                | The debug panel; this is its Weather tab                 |
| F6                | Bring a storm cell in from upwind                        |
| F7                | Strike lightning in front of the camera                  |

The panel's first row steps through every regime, including fog, rain,
showers and thunderstorm. The rows below force single values: rain is
`precipitation` (mm/h), and there are rows for wind speed and direction,
gustiness, cloud, fog, temperature, humidity, ground wetness and storm
energy. A forced value is marked with `*`. A regime blends in over about
20 seconds.

### Items (temporary debug controls)

| Input             | Action                                                   |
| ----------------- | -------------------------------------------------------- |
| F4                | The debug panel; this is its Items tab                   |

The builds (`assets/data/weapon_builds.ron`) are whole weapons put
together from their parts: "BRN-180 default" and "BRN-180 full" (with the
foregrip and the suppressor).

### Weapons (temporary debug controls)

| Input             | Action                                                   |
| ----------------- | -------------------------------------------------------- |
| F4                | The debug panel; this is its Weapon tab                  |

The panel is on the weapon in your hands, or the nearest one within
reach (`docs/decisions/0033-weapon-parts.md`).

Until the trigger and the reloads have their keys, a weapon is fired
from the tab's Firing section, with the weapon up in the hands (2 or 3):
Fire one, Fire burst, Charge, Bolt release, and Check magazine and
chamber. The selector is among the moving parts above it. Flight paths
draws each shot's path and what it struck for ten seconds; the marks
stand at 25, 50, 100, 200 and 300 m the way you were looking when they
were set; the last twenty shots are listed. The Items tab's "Range kit"
gives a rifle, four loaded magazines and a carton
(`docs/decisions/0048-ammunition.md`).

Parts go on and come off in the Modding window
(`docs/decisions/0034-modding-screen.md`): in the Gear screen, right-click
a weapon (or a loose part that takes parts) and choose Modding, or use
Modding in its inspector.

| In the Modding window | Action                                              |
|-----------------------|-----------------------------------------------------|
| Drag in the view      | Turn the weapon on two axes                         |
| Wheel in the view     | Zoom, 0.5x to 3x                                    |
| Double-click / 0      | The side view again (muzzle to the left)            |
| Click a cell          | List the parts within reach that fit its slot       |
| Hover a row           | Try it on the weapon and the readouts               |
| Click a row           | Fit it (or remove what is there)                    |
| Right-click a cell    | Inspect or remove the part on it                    |
| Tab / Shift+Tab       | From slot to slot                                   |
| Enter                 | Open the list of the slot the keys are on           |
| Up / Down             | Through the list, rows that cannot be chosen too    |
| Enter / Space         | Choose the row                                      |
| Esc                   | The list, then the window, then the Gear screen     |

Changing the barrel wants the wrench set carried. Fold and extend are
the buttons under the tree. The folding sights stand by themselves on a
weapon with no optic fitted, and lie down with one.

### Vitals (temporary debug controls)

| Input             | Action                                                   |
| ----------------- | -------------------------------------------------------- |
| F4                | The debug panel; this is its Vitals tab                  |

### Driving

In the driver's seat (and, with the Vehicle tab's debug drive on, for the
nearest vehicle with nobody in its driving seat). The defaults, in the
settings file under `controls.vehicle_keys`:

| Input             | Action                                                   |
| ----------------- | -------------------------------------------------------- |
| W                 | Throttle (full in 0.25 s)                                |
| S                 | Brake (never reverse)                                    |
| A / D             | Steer; let go, the wheel centres on the move             |
| Left Shift        | Clutch pedal: a foot on it takes the clutch from the helper |
| Left Alt held     | The shifter: drag the mouse roughly towards the gear wanted (about 4 cm of mouse for a full throw); the lever finds its own way through the gate and the clutch works itself. Let go and the gear stays |
| Space             | Handbrake on or off                                      |
| I                 | The key: a tap turns the ignition on or off; held with it on, the starter |
| H                 | Horn                                                     |
| L                 | Lights: off, dim, bright                                 |
| O                 | Wipers on or off                                         |
| Q / E             | Left or right indicator; it cancels as the wheel comes back |
| G                 | Front axle engaged or free                               |
| T                 | Low or high range (low needs the front axle and under 5 km/h) |
| V                 | The view: from the eyes, or round the vehicle            |
| F                 | A tap works the dashboard control looked at (ignition, lights, wipers, hazards, fuel tap, choke, hand throttle); a hold gets out |

The speed, the gear and the lamps for lights, handbrake, front axle and
low range show at the foot of the screen from the driver's eyes and from
the view round the vehicle. Settings, Controls, Assists has the automatic
clutch, an automatic gearbox (off by default: with the lever let alone it
takes first when the throttle is pressed, changes up early on a light
throttle and near 3,700 rpm with it held down, changes down before the
engine lugs and when the throttle is floored in too high a gear; S held
at a standstill takes reverse, where S is the throttle and W the brake,
and W held at a standstill takes first again; the engine cannot be
stalled) and the shifter's sensitivity. A held brake key
presses the pedal only as far as the front wheels still turn, so the
vehicle can be steered while it brakes. Steering help, in the same
place and on by default, turns the wheel a little against a slide while
a steering key is held into the turn (`docs/decisions/0044-handling.md`).

### Parts and carrying

Heavy things (a wheel, a radiator, a full jerrycan) are carried in both
hands: look at one, choose Carry with the wheel and press F. Carrying,
there is no sprint, no jump and no lying down, and the walk slows with
the weight; everything carried counts toward the load (free to 20 kg, no
sprint past 40 kg, no moving at 60 kg). On the Gear screen what is carried
shows under HANDS; drag it into a pack to stow it if it fits, and
right-click a stowed thing for Carry.

The jeep's battery, radiator, spark plugs and wheels are fitted and taken
off by hand with F at their place, with the tool in the pockets, the pack,
the hands or lying within 2 m: the wrench set under the hood, the wheel
wrench and the jack for a wheel (handbrake on or in gear; place the jack,
change the wheel, lower the jack). Water goes in at the radiator, oil at
the engine's filler, petrol at either fuel cap from a jerrycan, with F
held; the siphon hose takes petrol back out. With the hood up the vehicle
condition panel, under the weather block, says what is missing and how
much of each fluid is in; F1 (tapped or held) makes it the whole list.

What F would do is written centred under the aim point; with more than
one thing to do it is a list, and the wheel moves the key down it. While
something is being done a ring is there instead, then for a moment what
came of it or why it could not be done
(`docs/decisions/0042-interaction-vehicle-hud.md`).

### Vehicles (temporary debug controls)

| Input             | Action                                                   |
| ----------------- | -------------------------------------------------------- |
| F4                | The debug panel; this is its Vehicle tab                 |

The panel works on the vehicle nearest the camera. `WORMWOOD_VEHICLES`
(see `src/vehicle/debug/place.rs`) parks vehicles at the start of play, handbrake on.
The debug drive gives the driving keys above to the nearest vehicle that
has nobody in its driving seat: it works while its row is on and the
camera is not free-fly, from on foot (the player stands still meanwhile)
or from any other seat. A vehicle with a driver is the driver's.

Its Effects page shows what each vehicle effect is doing (exhaust,
steam, drips, what the wheels throw, lamp glow, beams, rain on the
glass): a switch, the strength now and the live quads for each, and
"Hold a state" to hold a cold engine, smoke, steam, a leak, a ground
under the wheels or rain on the glass without having to bring it about.
See `docs/decisions/0056-vehicle-effects.md`.
The panel also lists every door, lid and cap with its state and how far
open it is, who sits where and what they weigh, and what the player is
looking at with what F offers there; with the panel open the things F
can be pointed at are drawn (`docs/decisions/0029-interaction-seats.md`). It drives through the engine and the gears:
start with I held, take first with E, and pull away on the throttle (the
automatic clutch is off until U turns it on; without it, Left Shift is the
pedal and the engine can be stalled). The panel shows the engine's speed
against its torque curve, the gear, the clutch, the torque at each stage
and each wheel, fuel, temperature and battery. For the parts it has a
preset to make the jeep (`complete`, `bare`), each slot to fit or empty,
the litres of each fluid, whether tools are needed, and a row that puts
a kit on the ground to the vehicle's right (tools, cans, a battery, a
radiator, plugs and two wheels); `WORMWOOD_VEHICLES` takes the preset as
a fifth field (`uaz469:weathered:6,-6,0:-:bare`). The checks of the
suspension and tyres and of the engine and gears run on the test course
(`docs/decisions/0027-suspension-tyres.md`,
`docs/decisions/0028-engine-gears.md`).

### Character (temporary debug controls)

| Input             | Action                                                   |
| ----------------- | -------------------------------------------------------- |
| F4                | The debug panel; this is its Character tab               |

The panel looks at the player's body. Its rows switch the character
(every entry of `assets/data/characters.ron`), take the garment off and
put it on, hold a level of detail or leave it to the distance, draw the
head for the first-person camera too, draw the skeleton and its sockets,
and set the skin tint and the eye colour. Below them it lists what was
measured from the body: height, eyes, shoulder joints, hips and knees.
The capsule's radius and the step height are the same for every body
(`assets/data/movement.ron`).

The last rows are the rifle review. `rifle take` puts one of the nine
rifle takes (`assets/data/player_motion.ron`) on the body with the rifle
in its hands: the four holds stay, a handling take plays over its hold.
`rifle playing` stops and starts it, `rifle step` moves it one frame
either way, `rifle loop` has a handling take start again at its end,
`rifle speed` slows it down to a tenth or doubles it, `finger pose`
holds one of the ten finger poses (`assets/data/hand_poses.ron`) on the
hands it is of, and `review camera` changes between the eyes and the
free camera (as Shift+F1 does; going to the eyes also levels the view,
which is where the sights are). While the review is on, the body's
measurements make room for where the take is, what each hand is on, how
far the left wrist is from the take's grip, and the take's events as they
are passed. Walk, crouch and turn as usual: the take is laid over it.

The rows after those are the upper body (handoff 12). `layer: lean`,
`layer: aim` and `layer: breathing` switch each procedural layer off and
on, `solver: feet` and `solver: hands` the foot placement and the arm
solver. `upper body lines` draws, for each foot, the ray to the ground
under it with the ground's normal (green; a red stub where there is no
ground in reach) and where its ankle is to be (amber, red where the leg
cannot reach), the hips' offset at the point under the body, and each
hand's target (green, red where it is not reached). `hand target` gives
the left hand, the right or both a target in front of the chest, and
the three rows under it move it 2 cm a press, to try the arm solver on
either body; it is for a body without a rifle, whose hands are the
rifle's. Below the rows the panel says what the upper body is asked to
do, the aim's shares, how far the layers moved the eyes, what each foot
stands on and how far it and the hips were moved, how near each hand
came to its target, and the last grip a rifle hand could not reach.

## Settings

The in-game settings menu (Esc, Settings) has five tabs and writes them to
`assets/settings.ron`: Video (display mode, resolution, vsync, field of
view, head motion), Graphics (the quality preset or the tier of each
feature; TAA, bloom, film grain, vignette, lightning flashes, render scale
and brightness), Audio (volumes), Controls (key bindings, mouse sensitivity,
invert Y) and Interface (when each HUD group shows, the vehicle condition panel, the
driving readout, the shifter with the HUD off, HUD scale and opacity,
exact bearing, interaction prompts and where they stand (below the aim
point, above it, or beside it as they used to), crosshair, high contrast,
Discord status). A new
display mode is asked about for 15 seconds and taken back if not kept. The
menus work with the mouse or with the arrows, Enter, Q / E (tabs) and Esc.

The weapon panel has nothing to show yet (no weapons).
`WORMWOOD_HUD_EXAMPLE=weapon,offers=6,always` puts examples on the HUD
for a run, and can put interface settings on for it
(`scale=1.3,contrast,placement=above`); see `src/debug/hud.rs` for the
rest. The same file also holds development tuning that is not in the
menu: the world clock (day length, latitude, longitude, start date), sky
multipliers (moonlight, stars, drawn sun and moon size), the fog (dawn and
dusk mist, all-day haze, or off), the colour grading and the starting wind.
`assets/settings.example.ron` lists every field with its default.
The world starts at 09:00 on 15 October in Polesia (51° N); a game day lasts
8 real hours by default.

## Loading and Discord

The game opens on a boot screen, then a loading screen that stays until the
world is ready to play: the bar counts the bytes of the files the world
needs, and the screen lifts once the terrain, the objects, the player and a
first frame are there. Nothing moves or sounds before it lifts. The main
menu of `docs/ui/menus/WORMWOOD_MENUS.md` is in the code but not shown yet.

Discord Rich Presence (the logo, the world's clock and weather, health, the
weight carried, the time played) is off until `assets/data/discord.ron`
holds the ID of a Discord application named Wormwood that has an art asset
with the key `wormwood`. Interface, "Discord status" turns it off for a
player. Nothing about the person or the machine is sent. See
`docs/decisions/0025-menus-loading-presence.md`.

## Textures

Material textures are CC0 only (Poly Haven, ambientCG). The sky's moon and
Milky Way maps are NASA public-domain imagery, the only exception; the star
map also bakes in the Yale Bright Star Catalogue (public data, NASA HEASARC).

### Texture pipeline

Two commands, run from the repo root:

```sh
cargo run -p fetch_textures --release      # download the sources in assets/textures/manifest.ron
cargo run -p compress_textures --release   # build the KTX2 tiers in assets/textures/compress.ron
```

`fetch_textures` stores untouched sources under `assets/source/` and skips
files already present (the NASA sky set is about 7.6 GB). `compress_textures`
writes BC7/BC6H/BC5 KTX2 files with full mip chains, one per quality tier, and
skips outputs that exist; add `-- --job moon` to run one job or `-- --force`
to rebuild. Jobs whose source is missing are skipped with a message.

See `assets/textures/CREDITS.md` for attribution.

### Plants

The trees are generated and their far views baked, after the textures:

```sh
cargo run -p gen_trees --release                               # grow the plant models (assets/models/vegetation/)
cargo run -p bake_impostors --release                          # draw each plant's far views
cargo run -p compress_textures --release -- --job "impostor_*" # compress those views
```

Without the last two steps far plants keep their meshes. See
`docs/decisions/0017-vegetation.md`.

## Films

`python tools/film/film.py <out folder>` films the player doing what the
scripts in `tools/film/scripts/` say, in first person and from a free
camera, and encodes each as an MP4 (needs Blender: `--blender`, `BLENDER`
or `blender` on the path). The clock is stepped a frame at a time, so the
films come out the same on any machine. The films of stage 11 are in
`docs/screenshots/11/`. `tools/vehicles/drive_films.py` and
`tools/vehicles/parts_films.py` write and run the films of the driving
and of the parts work (`docs/screenshots/30/`, `docs/screenshots/31/`);
`tools/ui/u1_films.py` those of the interaction prompt and the vehicle HUD
(`docs/screenshots/32/`).

## Layout

`src/` is organized by category, one Bevy plugin each: `app`, `core`, `input`,
`physics`, `player`, `world`, `sky`, `weather`, `audio`, `render`, `ui`,
`debug`. Design notes live
in `docs/decisions/`, stage handoffs in `docs/handoffs/`, the UI guide in
`docs/ui/WORMWOOD_UI_V3.md` and `docs/ui/menus/WORMWOOD_MENUS.md`.

## License

MIT, see `LICENSE`.

The character models and textures under `assets/models/character/` and
`assets/textures/character/` are made from MetaHuman characters: they are
Epic Games content under the Unreal Engine EULA and are not covered by the
project's MIT licence.
