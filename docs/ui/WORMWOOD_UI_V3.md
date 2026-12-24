# Wormwood HUD and UI style guide · V3

**Design reference for Rust and Bevy · 1920 × 1080 at 100% scale**

Keep navigation along the top edge. Show weather and local time on the left, the compass above the camera centre and a circular heading-up minimap on the right. Leave the centre clear for aiming and interaction. Show the weapon panel in the lower right when the player uses or checks a weapon.

![Default gameplay view with the three navigation groups visible](v3/img/idle.png)

## 1. Reference frames

| View | What to check |
|---|---|
| [Idle](v3/img/idle.png) | Circular minimap, clear sightline and no persistent weapon panel |
| [Weapon](v3/img/weapon.png) | Six rounds remaining, selected mode and reserve against foliage |
| [Interaction](v3/img/interaction.png) | A short prompt on wet bark and an empty magazine |
| [Weapon states](v3/img/weapon-states.png) | Normal, low and empty counts at the same scale |
| [Pause](v3/img/pause.png) | Initial focus and contrast against the frozen world |
| [Interface](v3/img/interface.png) | Four independent visibility controls and display defaults |
| [Graphics](v3/img/graphics.png) | Two-column settings layout with fixed footer |

The frames use [Wormwood gameplay captures](https://github.com/hibiscus-software/wormwood/tree/9c21ecf716527c978e8bd485cb48140673a6da9d/docs/screenshots/08) with proposed UI overlays. The map tile, weather, heading and weapon values are examples. To try the controls, open [the offline preview](v3/preview/index.html) from a local checkout. See [Preview controls](#8-preview-controls) for shortcuts.

## 2. Visibility and input

Each group supports **Always**, **Contextual** and **Off**. Configure them independently under **Settings → Interface**. Keep anchors fixed when another group disappears.

| HUD group | Default | When Contextual is selected |
|---|---|---|
| Weather and clock | Always | Show for about 5 seconds when the weather changes or on a time check. Do not trigger on each minute. |
| Compass | Always | Show while navigating or checking heading. Retain for 2.5 seconds after navigation input. |
| Minimap | Always | Show during navigation or an explicit map check. Return to hidden on release. |
| Weapon | Contextual | Show on draw, shot, reload, ammunition check or fire-mode change. Hold about 3 seconds after the last event. Keep an empty magazine visible while equipped. |

Apply these rules in order.

1. Hide the entire gameplay HUD during loading, pause or full-screen menus, and whenever **Show HUD** is unchecked. Preserve individual preferences.
2. Hide groups set to **Off** or without valid data. An empty magazine is valid data. An unequipped weapon has no panel.
3. Display **Always** groups. Display **Contextual** groups while their trigger, timer or manual check is active. A missing map sheet still provides heading and grid data. A check must never override Off.
4. Update values immediately. Fade out over 150–200 ms when a timer expires. Clear stale prompts immediately when their target becomes invalid.

### Check HUD

- Bind **Check HUD** to **F1** by default. Show enabled contextual groups and the exact compass bearing on press. If released in under 300 ms, keep the check visible for three seconds after release. Otherwise end the check on release. Preserve independent event timers.
- Ignore key repeat. Clear held input on focus loss, pause and level transition. Keep **C** for crouch.
- The [reviewed input code](https://github.com/hibiscus-software/wormwood/blob/9c21ecf716527c978e8bd485cb48140673a6da9d/src/input/actions.rs) assigns F1 to free-fly. Move that developer action to **Shift+F1** in development builds and handle the chord before F1. A HUD check must leave the camera unchanged. Keep **F3** for debug data. Update binding help, saved bindings, conflict checks and tests together.

## 3. Visual language

### Colour

Use the existing palette in [theme.rs](https://github.com/hibiscus-software/wormwood/blob/9c21ecf716527c978e8bd485cb48140673a6da9d/src/ui/theme.rs). Alpha and text size can change by context.

| Token | sRGB | Role |
|---|---|---|
| VOID | `#08090A` | Backdrop, dark shadow, deepest surface |
| GUNMETAL_900 | `#15181A` | Resting control |
| GUNMETAL_800 | `#1E2224` | Menu title strips and key bindings |
| GUNMETAL_700 | `#2B3033` | Hover and current group |
| GUNMETAL_600 | `#3D4447` | Panel edge and divider |
| GUNMETAL_500 | `#586064` | Keycap edge |
| STEEL | `#8E9699` | Secondary copy on dark surfaces |
| BONE | `#D4D2C8` | Default text and controls |
| HOT | `#F2F0E8` | Focused text, important HUD labels |
| AMBER | `#C9A24A` | Current selection, compass index, minimap north, caution |
| RED | `#B5523C` | Critical condition or destructive confirmation |

Keep one primary focus accent per menu. Use lighter warning tints over dark ground. Low ammunition uses `#E0B860` and an empty magazine uses `#E4785B`. Keep the count legible in greyscale.

### Typography and spacing

Use the shipped Roboto Condensed Regular and SemiBold files. Draw text in the engine. Keep labels short. Use uppercase for navigation, short controls and headings. Use sentence case for actions, help, descriptions and warnings. Prefer tabular numerals for shifting values.

| Element | Logical size at 1080p | Weight |
|---|---:|---|
| Pause wordmark | 48 px | SemiBold |
| Pause action / panel heading | 18–19 px | SemiBold |
| Standard menu action / interaction | 16 px | SemiBold |
| Option, value, tab | 15 px | SemiBold label, Regular value |
| Section heading, secondary copy | 13–15 px | SemiBold heading, Regular copy |
| Keycap / short label | 12–13 px | SemiBold |
| Compass | 15 px cardinal, 12 px intermediate and numeric | SemiBold directions, Regular numbers |

Use 4 px spacing increments where possible, 1 physical pixel for a hairline and a 2 px selected tab underline. Align strokes and glyph origins to the final pixel grid. HUD text and marks get a small dark shadow, about 1 px offset at 75–85% opacity. Menu text sits on a dark fill and needs no glow.

The existing height-only scaling can turn 11 logical pixels into roughly 7.3 pixels at 720p. Start with the 1080-line canvas, then enforce floors of 12 physical pixels for secondary text and 14 for ordinary controls at default scale. Test actual glyphs with OS scaling. Reduce padding, switch columns or scroll the page before shrinking type further. HUD scale and menu readability are separate settings. At ultrawide ratios, centre the compass over the camera and keep status groups inside an adjustable safe area.

### Surface treatment

Use flat fills and square edges for panels and controls. Reserve the circular outline for the minimap. Build lines and focus states in code. Keep 2× neutral alpha glyphs tintable. Use subtle grain or sheen only if needed, typically 0–3% on broad menu surfaces. Leave the gameplay background alone. Avoid ornamental brackets, hazard stripes, dummy serials or coordinates, neon, shiny bevels, pill switches, thick outlines, lens flares, grunge layers and decorative microtext. Keep UI motion brief and functional.

## 4. HUD construction

### Top left · Weather and clock

Place the 203 × 69 px group 26 px from the left and 25 px from the top. Use a 39% dark fill, fine perimeter and one row divider. Show a 25 px local clock and short day/month above the weather glyph, condition and season. Use the existing `HudStatus` resource and live climate feed. Keep the player-facing conditions concise. Leave detailed atmospheric telemetry on F3.

### Top centre · Compass

Centre a 380 px open tape at y = 25. Use 4 px per degree, 5° ticks, 30° numbers and 45° directions. Directions replace coincident numbers. Use a 4 px minor tick, 8 px labelled tick and 10 px cardinal tick. Fade the outer 53 px. The amber caret remains fixed. Reveal the exact three-digit heading during F1 or when Exact bearing is checked. Check the 359° to 000° transition and preserve the last valid heading when looking straight up.

### Top right · Circular minimap

Use the [existing Wormwood dial](https://github.com/hibiscus-software/wormwood/blob/main/src/ui/hud/minimap.rs). The 176 px circle sits 16 px from the top and right at 100% scale. Scale the dial and readouts together around the top-right anchor. Keep the corners transparent. The dial is the only round HUD panel.

![Wormwood minimap reference on light and dark backgrounds, showing heading-up, north-up and missing map data](v3/img/minimap-states.png)

**Heading-up is the default.** Keep the player arrow pointing up. Turn the map, ticks and north marker opposite the camera heading. Counter-rotate the amber N so it stays upright. At 090°, north belongs on the left. The repo also defines north-up, where the terrain stays fixed and the arrow and cone turn together. Visibility remains independent of orientation.

| Element | At 100% scale |
|---|---|
| Face | Clip the map to an 88 px radius. Draw it at 86% over a 38% VOID base and darken the outer 28% of the radius. |
| Rings | Use a 1 px BONE rim at 75%, a 1 px offset shadow and a subtle STEEL ring at half range. |
| Direction | Use a 16 px HOT arrow and 66° cone at 9% opacity. Use 7 px cardinal ticks, a 3 px north tick and a 12 px amber N. |
| Range | Place the centre-to-rim distance at lower right in 10 px Regular. Start at 150 m. Hold **M** and scroll to zoom by a factor of 1.2 per step within 40–320 m. Keep zoom session-only. |
| Grid reference | Centre X and Y below the dial with a 6 px gap. Use 10 px labels and 13 px values. Round metres to integers and pad to at least four digits. X runs east from the west edge and Y runs north from the south edge. |
| Missing sheet | Retain the dial and heading. Use a 20% VOID face, a faint STEEL grid and rim, and **NO MAP DATA**. Respect Off and the master visibility setting. |

Keep the circular mask in [minimap.wesl](https://github.com/hibiscus-software/wormwood/blob/main/assets/shaders/ui/minimap.wesl). Read the camera heading, player position, range and generated map sheet from `HudMinimap`. The offline preview uses the repository’s example map and sample coordinates. The reference above shows all three states from [the project HUD guide](https://github.com/hibiscus-software/wormwood/blob/main/docs/ui/HUD_STYLE.md#8-minimap). The interactive preview shows heading-up.

### Bottom right · Weapon

Anchor the 232 × 100 px panel 26 px from the right and 25 px above the bottom. Use the same translucent dark surface and two single-pixel horizontal dividers. Set the active magazine count in 29 px type, with a quieter capacity label. Keep the capacity and reserve aligned as digits change.

![Weapon panel showing 24 rounds on Auto, six on Semi and zero on Safe](v3/img/weapon-states.png)

| State | Magazine | Mode | Reserve | Throwable counts |
|---|---|---|---:|---|
| Normal | 24 / 30 in warm white | AUTO | 90 | 2 and 1 |
| Low | 6 / 30 in amber | SEMI | 30 | 1 and 0 |
| Empty | 0 / 30 in red | SAFE | 0 | 0 and 0 |

Show name and loaded / capacity on the first row, supported fire modes and reserve on the second, and two throwable counts plus cartridge on the third. Brighten the selected mode and dim inactive modes and zero counts. Use 20% of capacity as the initial low-ammo threshold. The three examples pair independent weapon states. Emptying a magazine must never change fire mode by itself. Show the actual equipped item, count compatible rounds outside the loaded magazine once and suppress the panel when unarmed.

### Interaction prompts

When a valid target is in reach, place a compact outlined keycap and a short verb beside the aim point. Start 17 px right and 14 px down. Leave the object visible. Examples include **[F] Take gauze**, **[F] Open**, **[F] Search** and **[F] Drink**. Resolve the real binding dynamically. Use the wheel to change actions only when there is a choice. Clear immediately on lost range or sight. The tree prompt illustrates placement only.

## 5. Pause

![Pause menu anchored to the left with Resume selected](v3/img/pause.png)

Position the list about 8% from the left edge and near the vertical centre. Leave the rest of the frozen game view visible. Apply a dark left-to-right gradient behind the type, strongest at the left and roughly 15–28% across most of the view. No enclosing window, title tab, redundant Esc footer or outlined button stack.

Order actions as **Resume**, **Settings**, **Main menu**, **Exit to desktop**. Hide Main menu until a real destination exists. Use approximately 43 px row height and add 18 px before exit. Start focus on Resume. Use a slim amber stroke and a subtle row tint for selection. Keep exit neutral until targeted. Confirm destructive navigation with a clear consequence and default focus on Cancel. Issue `AppExit` only after confirmation.

Esc resumes from pause and steps back from settings. During rebinding, Esc cancels capture first. A confirmation consumes Esc before the parent screen. Keyboard, mouse and controller focus must be visible and must not fight a stationary pointer.

## 6. Settings

![Interface settings with default visibility and scale](v3/img/interface.png)

Use a centred graphite panel around 900 × 535 px at 1080p with a thin edge, approximately 24 px side padding, two 406 px columns and a 38 px gutter. Use 40–41 px rows, 192 px controls, a single aligned value edge and a stable footer. Give the world a moderate dim layer. Keep an active tab underline, two section captions and one short help line that updates on hover or focus.

| Tab | Controls |
|---|---|
| Video | Display mode and resolution dropdowns, VSync checkbox, FOV slider with degrees |
| Graphics | Quality preset and tier steppers for textures, shadows, grass, fog and sky, clouds and rain. Checkboxes for temporal AA, bloom, film grain, vignette and lightning flashes. Sliders for render scale and brightness. |
| Audio | Master, ambience, weather and effects sliders with percentages |
| Controls | Click-to-bind rows, mouse sensitivity slider with a numeric entry option, invert Y checkbox |
| Interface | Visibility for each group, Show HUD, scale, opacity, exact bearing, interaction prompts, crosshair and high contrast icons |

Start with the defaults in section 2. Enable Show HUD and interaction prompts. Set scale and opacity to 100%. Leave exact bearing and high contrast icons off. The crosshair starts as a dot and is contextual: it is drawn only while something usable is under the aim point and within reach, never as a permanent mark (styles: off, dot, cross, dot and cross). Start with 80–130% scale and 50–100% opacity. Store preferences independently of the master toggle.

Reserve arrows for short lists. Use a checkbox for a binary choice, a dropdown for many choices and a direct slider for a range. Preserve the game's supported limits and increments. Allow arrow fine adjustment and pointer dragging. Prevent resolution edits in borderless mode and explain why. A single quality override should update the preset to Custom when levels differ.

- **Back** returns to pause. If there are pending changes, offer to discard them or continue editing.
- **Reset tab** stages defaults only on the visible page.
- **Revert** restores the last applied settings across pages. **Apply** commits pending changes. Disable both when unchanged.
- For a new video mode, allow 15 seconds to confirm. Restore the previous working mode on timeout or cancellation. Persist only a confirmed mode. Show a readable error if a save fails.
- Indicate reserved keys and explain swaps. Never consume Esc twice. Keep the remaining values and page selection intact when rebinding.

## 7. Bevy integration and review

| Area | Integration point | Responsibility |
|---|---|---|
| Palette and controls | `src/ui/theme.rs`, `src/ui/widgets/` | Share text styles, colours, keycaps, sliders and focus states. |
| HUD | `src/ui/hud/mod.rs`, `feed.rs`, `status.rs`, `compass.rs`, `minimap.rs`, `map_sheet.rs` | Read the simulation once, reuse the same heading for compass and map, and apply visibility from `AppState` and `PauseState`. |
| Input | `src/input/actions.rs` | Resolve actions and their bindings before drawing prompts. Dispatch one action per key or chord. |
| Menus | `src/ui/menus/pause.rs`, `src/ui/menus/settings/` | Give the topmost screen input priority. Keep staged and committed settings separate. |

### Acceptance checks

- [ ] At 720p, 1080p, 1440p, 4K and ultrawide, check text floors, safe margins, long labels, focus order and scale endpoints. Compare identical views over sky, foliage, rain and a dark interior.
- [ ] Exercise all four groups in all three modes. With the map Off and compass Contextual, tap F1. Only the compass should appear out of those two. Disable Show HUD and repeat. Confirm settings survive restart.
- [ ] Hold F1, pause, release and resume. Check that the manual reveal clears. Verify C crouches and Shift+F1 only controls the development camera.
- [ ] Turn through 359° to 000°. Confirm the arrow stays up and N stays upright. Check both zoom limits, coordinates, sheet edges and the missing-sheet state.
- [ ] Fire down to 20%, empty the magazine, reload and unequip. Check the active mode, reserve count and timer. Verify that an empty magazine respects Off.
- [ ] Lose sight of an interaction target while the prompt is visible. Confirm it clears. Pause and verify that Esc dismisses only one layer at a time.
- [ ] Test Reset tab, Revert, Apply, a failed save, key conflicts and the 15-second display rollback. Compare new in-engine captures with the reference frames before changing the guide.

## 8. Preview controls

Open `docs/ui/v3/preview/index.html` locally with its adjacent files intact. No build or server is required. On GitHub, the HTML link opens the source. The preview starts at idle. Press **Esc → Settings → Interface** to change the defaults, select **Apply** and press **Esc** twice to resume.

| Input | Preview action |
|---|---|
| F1 or H | Tap to reveal for three seconds or hold until release. H is a browser fallback. |
| 1 / 2 / 3 | Switch between normal, low and empty weapon examples. |
| R | Trigger the weapon panel timer. |
| Left / Right | Turn the heading. The map rotates beneath the fixed arrow. |
| Hold M and scroll | Zoom the minimap. Scroll up to get closer and down to widen the view. |
| Hold N | Simulate navigation for the contextual compass and map. |
| B | Cycle through three backgrounds and trigger the weather panel timer. |
| F on scene 3 | Inspect the tree when prompts are enabled. |
| Esc or click the scene | Open pause. Use Up, Down and Enter or the pointer to select a pause action. |

The preview simulates visibility, input and settings on still images. It does not connect to Bevy. Graphics and audio changes are illustrative. Changes last until reload. Main menu and Exit return to the opening view after confirmation.

Keep the `v3/` directory beside this file when moving the guide. The preview includes Roboto Condensed Regular and SemiBold with their [font licence](v3/preview/data/OFL.txt). The minimap reference, example map, player arrow and view cone come from Wormwood under the [project licence](v3/preview/data/LICENSE.txt).
