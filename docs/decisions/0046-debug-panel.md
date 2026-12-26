# 0046 — One debug panel, in Dear ImGui

Cody, 2026-12-25: "F10 debug panel is too long ... move all of our debug
panels to be using IMGUI and have them all under one key and each type
of debug panel in tabs that I can scroll through", with the imgui Rust
library. Key: F4 (agreed).

## What it is

- One window, opened and shut with F4 or its cross. A tab bar across the
  top: Weather, Character, Items, Vitals, Vehicle, Weapon. More tabs
  than fit scroll, and a list button names them all. The window reopens
  on the tab it was shut on.
- The crates: `imgui` 0.12.0 (imgui-rs, with `tables-api`) drawn by
  `bevy_mod_imgui` 0.11.0, which is the release for Bevy 0.20 and
  wgpu 30, the wgpu Bevy already uses. Both MIT or Apache-2.0. No
  `imgui.ini` is written.
- `src/debug/panel.rs` is the shell: the window, the tabs, and
  `input::OpenPanel`, which is now the tab that shows (`None` while
  shut). Each category still draws its own panel from its own `debug`
  module, in one system in `PanelSystems::Tabs` that calls
  `panel::tab(..)`. A system that begins the window again in the same
  frame adds to it, which is how six modules share one window without
  knowing of each other.
- Something else may ask for a tab by setting `OpenPanel` (the runs
  that start with a panel open by an environment variable, the film
  tool's `vitals` and `vehicles`): the shell turns to it.

## Keys and pointer

- F5, F8, F9, F10 and F11 are free again. The arrow keys, Enter, Delete
  and Backspace are no longer panel keys, and the number keys are no
  longer weather presets: all of that is widgets now. F6 (storm cell)
  and F7 (lightning) stay, and the Weather tab has buttons for both.
- The panel is worked with the mouse, so while it is open the pointer
  is free (`input::cursor`): the view does not turn and the mouse does
  not move the gear lever. The keys still drive and walk. The Vehicle
  tab's debug drive stays on with the window shut.
- A text field that is being typed in takes the keyboard
  (`input::KeysTaken`): no key is an action meanwhile, F4 included;
  click outside the field first.

## The tabs

- **Weather**: regime buttons (all nine) and back to the simulation,
  the seed; a row for each forced value (tick to force, untick to hand
  back, a slider and step buttons); storm cell and lightning with
  their distances; the readouts.
- **Character**: which character, garments, hair, level of detail;
  the rifle review (take, play, step, speed, finger pose, camera); the
  upper body's layers, solvers and hand target; skin and eye colours;
  measurements; movement clips.
- **Items**: a filter and the list; a click lays one on the ground.
- **Vitals**: make whole; the zones (click to choose, damage, bleed,
  fracture); the needs; the load; the effects at work.
- **Vehicle**: ten pages. Vehicles (spawn, remove, detail level,
  upright, shove), Drive (debug drive, automatic clutch, dashboard,
  lights), Doors and seats, Pose (parts, steer, wheel spin, clips),
  Parts (complete or bare, tools, kit, fluids, what is fitted), Wear
  (see 0045), Sound (the loops playing, solo and mute, a button for
  each one-shot; see 0050), Checks (the course and its checks), Tune (the chassis
  numbers, written to file), Readouts.
- **Weapon**: the weapon's readout, its moving parts (a radio button
  for each state's values, a button for each cycle, "Cycle all" and
  "Stop"), the contact points.

## What changed in behaviour

- Numbers are sliders or drag fields over the old limits, not steps of
  a fixed size (the weather rows keep their step buttons as well).
- The weather presets reach all nine regimes; the number keys reached
  five.
- The vehicle panel's messages are a log of the last 200 lines, not
  the last five for eight seconds.
- The film tool lost `panel <key>`: there are no panel keys to press.
  `vitals` and `vehicles` open the panel at that tab.
- The character tab lists every clip and always shows the
  measurements.

## Not done

- It has not been seen running: it compiles, lints clean and the tests
  pass (723), and one test builds the vehicle tab's system to catch
  clashing access, but nobody has looked at the window. First run:
  check that it draws over the game at all, at 1080p, and that the HUD
  and the pause menu are not disturbed.
- Looking round or changing gear with the window open (say, with the
  right mouse button held) is not there.
- The README's sections on each panel still speak of "rows" in places.
- Record numbers: `main` already has a second 0045 (shallow water);
  this 0046 and 0045-wear-failure may need renumbering at the merge.
