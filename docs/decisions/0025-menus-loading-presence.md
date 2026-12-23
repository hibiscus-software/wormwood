# 0025 — Logos, loading screens, the pause logo and Discord presence

Cody's request: the new logos; a loading screen that is really used
before play, with a bar that tells the truth; the logo on the pause
screen; the main menu kept in the repository but not shown; Discord Rich
Presence. The design is the menus package's guide,
`docs/ui/menus/WORMWOOD_MENUS.md` (with its four pictures beside it),
over `docs/ui/WORMWOOD_UI_V3.md`. Where the two disagree on these screens
the guide wins; the differences from the guide itself are listed at the
end.

## What came in

- **Logo kit** (Cody's, MIT with the project): `title_2048.png`,
  `badge_256.png`, `badge_32.png` and `wormwood.ico` under
  `assets/ui/textures/logo/`. Unchanged but for their names.
- **Menus package** (Cody's, MIT with the project): `loading.png`,
  `garage.png`, `pause_shade.png`, `menu_shade.png` and `focus.png` under
  `assets/ui/textures/menus/`; the guide and its pictures under
  `docs/ui/menus/`. Its two fonts are byte for byte the ones already in
  `assets/ui/fonts/`, so nothing was added there. Its browser preview
  (HTML, JS, WebP stills) was not brought in.
- The package's `wormwood_menus.rs` became `src/ui/menus/layout.rs`
  (rectangles, rows, texture paths) and `src/ui/menus/loader.rs` (the
  loading gate), with its six tests. Added to it: the rectangles the
  guide's table has and the module had not (status line, hint, boot
  label), the type sizes and focus-stroke measures, `Rect::scale`, and
  `Menu::Pause { main_menu }`.
- All of it goes through Git LFS (`*.ico` and `*.webp` were added to
  `.gitattributes`) and is credited in `assets/ui/CREDITS.md`.

## Logos

- The window's icon is set at run time (`src/app/icon.rs`): Bevy 0.20 has
  no window setting for it, so the two badge PNGs are loaded as ordinary
  images and handed to the winit window (`winit` is pinned to the version
  Bevy builds against). On Windows the 32 px drawing is the title bar's
  icon and the 256 px one the taskbar's; elsewhere there is one icon, the
  256 px one.
- The executable's icon is `wormwood.ico`, put in by `build.rs` with
  `winresource`, which also names the program "Wormwood" for Task
  Manager. A checkout without LFS still builds (a warning, no icon).
- The window's title is now "Wormwood". The pause list's text wordmark is
  gone (below). The game showed no other logo.

## State flow

```text
launch
  AppState::Loading                  boot field    Request::Boot
    (Startup: terrain, grass, sky, sound are generated or asked for;
     then the player's body files load and the body is measured)
  AppState::InGame
    PauseState::Entering             world screen  Request::NewGame
      (OnEnter: plants, player, camera, props are spawned; files load,
       pipelines compile, the world is drawn under the screen)
    PauseState::Running              play
    PauseState::Paused               pause list, settings
```

- `PauseState` gained `Entering`, its default. Play runs in `Running`
  only. In the other two `Time<Virtual>` stands still (so physics, the
  player's fixed step and the weather do), the world clock does not
  advance, `Actions` are empty, the HUD is hidden and the cursor is free.
  `Time<Virtual>` is paused from `Startup`, so nothing moves in
  `AppState::Loading` either. `app::Play` (a system parameter) and the run
  conditions `not_paused` and `play_begun` answer "is the game being
  played" and "has play begun" in one place.
- Sound: the world's loops start at `Startup` as before, but the master
  bus is shut until play has begun and then opens over its usual 0.3 s,
  so nothing is heard behind the screen and nothing clicks in.
- The boot and the world screen are two requests of one `Loader`. The
  boot ends when the screens' own pictures and fonts have loaded or
  failed; there are no saves, so its "save index" is ready at once and
  the next request is always `NewGame`. The two phases are not tied to
  `AppState`: whichever of the body files and the screen's picture is
  slower, the checks below still decide.
- The screen is drawn by a camera of its own (order 10, over the main
  camera and the render-scale presenter), because before `InGame` there
  is no other camera and the first frame must not wait for one. Both are
  despawned as play begins.
- The window is created hidden and shown on the third frame, as Bevy's
  `window_settings` example does, so the first thing seen is the boot
  field and not an empty window.
- As the screen lifts the cursor is grabbed (as on leaving the pause
  menu) if the window has the focus. An unattended run
  (`input::Unattended`, set by the capture and calibration tools) never
  grabs it.

## The five checks

`src/ui/menus/loading/checks.rs`, read fresh every frame:

| Check | Label | What it really tests |
| --- | --- | --- |
| World data | READING WORLD DATA | The `Heightmap` resource exists, the player's body has been measured (`PlayerMeasured`), and `AppState::InGame` has been entered (so the stand is planned and spawned, and the player and camera exist). |
| Terrain and collision | LOADING TERRAIN | Every terrain chunk's mesh is in `Assets<Mesh>`, the heightfield collider entity has its `Collider`, and every required file under `textures/ground` and `textures/grass` has loaded. |
| Scene objects | LOADING OBJECTS | Every required file has loaded, failed or been dropped: plant models and their maps, impostors, the body's files and maps, the clip file, item models in the world, the sky's maps, every sound. Files asked for late are included. |
| Player and camera | PREPARING PLAYER | One `Player` exists with its feet not under the heightmap; every `Character` that is its child is `Assembled`; a `MainCamera` is active. (The camera may have been taken off the body by a debug tool; a debug run may have removed the body; a body whose files failed is not waited for.) |
| First frame | PREPARING WORLD | With the four above passed, the renderer has drawn three more frames in which no pipeline was queued or compiling (`render::RenderProgress`, read from the render world's `PipelineCache` at extraction). |

The last one is a count of frames, not of time. It is three because the
renderer's news reaches the main world a frame late and a pipeline is only
asked for by the frame that first draws something with it.

## What the bar counts

The percentage is **bytes of required files loaded, over bytes of required
files** (`core::loading`).

- A load site marks a file as required by passing its handle through
  `core::loading::required`: `tiered_textures::load_tier` (every tiered
  KTX2: ground, grass, plants, impostors, bodies, items, moon, stars),
  the sound bank's loops and takes, the plant models, the body's files,
  the clip file and the item models.
- A file's weight is its size on disk, known when it is asked for.
  Several assets of one file (the labelled primitives of a `.glb`) are one
  file, done when all of them are.
- The total is fixed ("sealed") on the frame after `InGame` is entered,
  when everything the world asks for at `Startup` and on entering has been
  counted. Until then there is no number, only the moving segment.
  After it the denominator does not change.
- What is asked for after the seal is **not on the bar**, though the
  objects check still waits for it. Today that is the body's skin and
  cloth maps (asked for once its parts are spawned, a frame or two after
  the seal) and item models spawned into the world. They are small beside
  the rest (the ground, the plants and the sound are several gigabytes).
- A file that fails counts as done (and is logged); the game has always
  run without a missing file.
- The loader caps the number at 99 until the last check passes, and never
  lets it go back.

Not counted, and why:

- **Pipeline compilation.** How many pipelines there will be is not known
  until each material has been drawn once, so there is no honest
  denominator. It is a check (the last), not part of the percentage: the
  bar can stand at 99% with PREPARING WORLD for the half second or so the
  last pipelines take.
- **Startup generation** (the heightmap and its 64 chunk meshes, about
  1.5 s; the cloud weather map, the gust field, blue noise). These run on
  the main thread inside `Startup`, before the first frame can be drawn,
  so no screen can show them. The window is hidden for that time.
- **Planning and spawning the stand** (about 0.1 s, one frame on entering
  the game) and uploads of large textures to the GPU: both stall the frame
  they happen in, the screen with it. Splitting them is the load work of
  `0018-performance.md` and was not done here.
- Pipelines for things not in view at the spawn point (rain, a lightning
  bolt) still compile on first sight; the warm-up scene of 0018 is not
  built.

No timer and no artificial delay anywhere: the screen lifts on the frame
the last check passes.

## Failures

The guide has a failure dialog (Main menu, Retry). It is not built: there
is no main menu to return to, the world cannot yet be unloaded and loaded
again, and nothing the game loads is fatal when missing. `Loader::update`
is always told `failed = false`; `Loader::cancel` and `Request::Continue`
are kept and tested for when saves and the menu arrive.

## Main menu

Kept, compiled and tested, shown nowhere: `Menu::Title` with its rows,
the title rectangle, `GARAGE` and `TITLE_SHADE` in `layout.rs`, the two
textures in the repository (a test checks every named texture is there).
The unused items carry `#[cfg_attr(not(test), expect(dead_code, ..))]`.

## Pause

`src/ui/menus/pause.rs`: the title texture at 154, 372 (384 by 72) in
place of the text wordmark; `pause_shade.png` stretched over the view in
place of the gradient; rows of 306 by 43 from 154, 496 in 19 px SemiBold;
the focused row has `focus.png` behind the text and a 3 px stroke 18 px
left of the label, 3 px clear of the row's top and bottom, in the logo's
gold (`#FBCA41`), red (`#B5523C`) on Exit. Settings, the confirmation and
the focus rules are as they were.

## Discord Rich Presence

`src/app/presence/`, with `discord-rich-presence` 1.2.0 (MIT; it speaks
Discord's local IPC pipe and nothing else).

- **Off unless set up.** `assets/data/discord.ron` holds the application
  ID; while it is empty no thread is started. It is also off in
  unattended runs (capture, film, calibration), and the Interface tab has
  **Discord status** (`interface.discord_presence`, default on).
- **Never on the game's thread.** A worker thread owns the pipe. The game
  only leaves word of what to show (a channel send). Connecting, the
  handshake and every write and read happen on the worker.
- **Discord not running:** the worker looks for it every 15 s and does
  nothing else. If it appears later it is found then. A Discord that was
  restarted is noticed at the next send (what is shown is sent again
  every 60 s even when unchanged) and reconnected to.
- **At most one update every 15 s**, and only when the two lines changed
  or the 60 s refresh is due.
- **On exit** (and when the setting is turned off) the activity is cleared
  and the pipe closed. At exit the game waits at most 200 ms for that;
  Discord drops the activity by itself when the process goes.
- **What is shown.** The name is the Discord application's. Large image
  key `wormwood`, hover text "Wormwood". The time played counts from the
  launch. Behind a loading screen: `Loading`. In play: `14:30 · Overcast`
  (the world's clock and the weather, the HUD's own words) over
  `Health 92% · Carrying 12.4 kg`, or `Paused`.
- **Privacy.** Only those lines, the image key and the start time are
  sent, plus the process ID that Discord's protocol requires with every
  activity. No user name, path, machine name or anything read from the
  system.

To turn it on: create a Discord application named Wormwood, upload the
badge (`assets/ui/textures/logo/badge_256.png`, or the kit's 1024 px one)
as a Rich Presence art asset with the key `wormwood`, and paste the
application ID into `assets/data/discord.ron`.

## Capture, film and the other debug runs

Their frames are frames of play. `run_capture` still sets the run up on
the very first frame (clock, held weather, overlay) but counts its frames
(warm-up, measurement, and through them a film's start) only once play
has begun; the gear script, the key script, the laid-out items, the
character switch and the calibration run wait the same way. The loading
screen lifts by itself, so the runs reach play unattended.

## Where this differs from the guide

- **No "Main menu" row in pause**, no main menu on launch, no failure
  dialog (above).
- **Texture and module paths** follow the repository
  (`assets/ui/textures/logo/`, `assets/ui/textures/menus/`,
  `src/ui/menus/`), not the package's `assets/ui/menus/` and
  `wormwood_menus.rs`.
- **Reduced motion.** The guide stops the moving segment under a reduced
  motion preference. The game has no such setting yet, so it always
  moves.
- **Taller displays.** The guide's browser lets the loading badge follow
  29.5% of the viewport's height and keeps the status group 108 px from
  the bottom on taller displays. Here every part is placed by `Rect::fit`
  in the centred 16:9 area, as the Rust module has it; backgrounds cover
  the window.
- **Type under a narrow window** is not scaled below 12 px.
- **Pause row colours**: active `#F2F0E8`, inactive `#D4D2C8` at full
  strength (V3 drew inactive rows at 86%), and Exit's label stays neutral
  when focused: only its stroke is red (V3 turned the label red).
- **The boot label** "STARTING WORMWOOD" is in the guide's picture but not
  in its table; it is centred in 750, 633 (420 by 27) at 19 px, read off
  the picture.
- **The percentage** is hidden, not zero, until the total is fixed.

## Seen on screen (after the merge)

- The loading screen was written without the game being run. Run, it
  panicked at start: its main system took the list of required files
  both to write (sealing it) and, through the checks, to read. Sealing is
  now a system of its own, just before it.
- `WORMWOOD_CAPTURE_LOADING=<folder>` (`src/debug/loading.rs`) saves a
  picture every four frames until play begins; a capture run never sees
  these screens because it waits for play.
- A start on this machine with the files already in the system's cache
  (High, 1080p), from `WORMWOOD_PROFILE`:

  | Seconds | What |
  | ------- | ---- |
  | 0.0 to 3.5 | start-up systems; the terrain is 2.2 s of it and the clouds' weather map 0.4 s. The window is hidden: nothing is seen |
  | 3.5 to 4.6 | boot field |
  | 4.6 to 5.7 | world loading screen, READING WORLD DATA, moving segment |
  | 5.7 to 6.5 | the world is entered and spawned |
  | 6.5 to 10.4 | 94 %, then 99 % on PREPARING WORLD while 118 pipelines compile |

- So the number is true but tells little on a warm start: 400 files and
  2,584 MiB are counted, and most are in before the total can be sealed.
  What the wait is then made of is work on the main thread and pipeline
  compilation, neither of which can be counted. On a cold start the
  reading of 2.5 GB is most of the wait and the bar follows it.
- Not done, and what would make the bar move through the whole wait:
  generate the terrain and the cloud map after the first frame is up (the
  grass set-up in `PostStartup` needs the heightmap, so it moves with
  them), in steps or on a task, and spawn the stand in steps. That is
  work on the world's start-up, not on the screen.

## After Cody set up the Discord application

- The application ID is in `assets/data/discord.ron`. It is public (every
  client sends it), not a secret, so it is committed.
- Both loading screens show the full logo (`title_2048.png`, 640 x 120 in
  the 1920 x 1080 drawing) where the guide had the badge alone; Cody asked
  for it. The badge is still the window's icon.
- The worker logs once when it connects, once for the first status shown,
  and once when Discord cannot be reached or drops the pipe. The crate's
  `connect` already reads the handshake answer; reading a second one waits
  for ever. Seen against the running client: "connected", then "showing
  Loading".
