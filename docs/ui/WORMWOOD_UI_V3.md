# Wormwood HUD and UI style guide · V3

**Design reference for Rust and Bevy · 1920 × 1080 at 100% scale**

[Gameplay and settings](v3/preview/index.html) · [Screenshot comparison](v3/interaction/Wormwood_HUD_Review.html) · [Gear B Modding](gear/modding/Wormwood_Gear_Modding.html) · [Handoff and verification](v3/HANDOFF.md)

The current interaction default is **Below**. Press **3** in the gameplay preview to see it, or **5** to try a scrollable list. Open **Settings → Interface** to change placement. The measurements below describe the intended UI. The included browser studies illustrate the design independently of Bevy.

Keep navigation along the top edge. Show weather and local time on the left, the compass above the camera centre and a circular heading-up minimap on the right. Leave the centre clear for aiming and interaction. Show the weapon panel in the lower right when the player uses or checks a weapon.

![Default gameplay view with the three navigation groups visible](v3/img/idle.png)

## 1. Reference frames

| View | What to check |
|---|---|
| [Idle](v3/img/idle.png) | Circular minimap, clear sightline and no persistent weapon panel |
| [Weapon](v3/img/weapon.png) | Six rounds remaining, selected mode and reserve against foliage |
| [Interaction](v3/img/interaction.png) | A short prompt on wet bark and an empty magazine |
| [Door](v3/img/door-actions.png) | Centred group, reserved key column and active row |
| [Item use](v3/img/item-use.png) | Single progress owner below aim |
| [Vehicle condition](v3/img/vehicle-condition.png) | Compact engine, fluids and wheel check |
| [Driving](v3/img/drive.png) | Fixed fields in external view |
| [Shifting](v3/img/shift.png) and [refusal](v3/img/shift-refused.png) | Actual and requested gears stay distinct |
| [Floating slots](gear/modding/previews/1920x1080/03-three-quarter.png) | Each cell follows the projected model point |
| [Weapon states](v3/img/weapon-states.png) | Normal, low and empty counts at the same scale |
| [Pause](v3/img/pause.png) | Initial focus and contrast against the frozen world |
| [Interface](v3/img/interface.png) | Four independent visibility controls and display defaults |
| [Graphics](v3/img/graphics.png) | Two-column settings layout with fixed footer |

The original V3 gameplay frames use [Wormwood gameplay captures](https://github.com/hibiscus-software/wormwood/tree/9c21ecf716527c978e8bd485cb48140673a6da9d/docs/screenshots/08) with proposed UI overlays. The door and hood studies use supplied game images with existing prompts cleaned away. Driving and shifting use a sample landscape. The map tile, weather, heading and weapon values are examples. To try the controls, open [the offline preview](v3/preview/index.html) from a local checkout. See [Preview controls](#8-preview-controls) for shortcuts.

## 2. Visibility and input

Each of the four navigation and weapon groups supports **Always**, **Contextual** and **Off**. Configure them independently under **Settings → Interface**. Keep anchors fixed when another group disappears.

| HUD group | Default | When Contextual is selected |
|---|---|---|
| Weather and clock | Always | Show for about 5 seconds when the weather changes or on a time check. Do not trigger on each minute. |
| Compass | Always | Show while navigating or checking heading. Retain for 2.5 seconds after navigation input. |
| Minimap | Always | Show during navigation or an explicit map check. Return to hidden on release. |
| Weapon | Contextual | Show on draw, shot, reload, ammunition check or fire-mode change. Hold about 3 seconds after the last event. Keep an empty magazine visible while equipped. |

Apply these rules in order.

1. Hide the entire gameplay HUD during loading, pause, Gear and other full-screen menus. In gameplay, turning **Show HUD** off clears every group by default. The only opt-in exception is **Shifter with HUD off**, which permits only the held driver control. Preserve all preferences.
2. Hide groups set to **Off** or without valid data. An empty magazine is valid data. An unequipped weapon has no panel.
3. Display **Always** groups. Display **Contextual** groups while their trigger, timer or manual check is active. A missing map sheet still provides heading and grid data. A check must never override Off.
4. Update values immediately. Fade out over 150–200 ms when a timer expires. Clear stale prompts immediately when their target becomes invalid.

### Check HUD

- Bind **Check HUD** to **F1** by default. Show enabled contextual groups and the exact compass bearing on press. If released in under 300 ms, keep the check visible for three seconds after release. Otherwise end the check on release. Preserve independent event timers.
- Ignore key repeat. Clear held input on focus loss, pause and level transition. Keep **C** for crouch.
- Preserve the [existing input chord](https://github.com/hibiscus-software/wormwood/blob/cff3c65797c69ad2ae241711d49cec6fb1435141/src/input/actions.rs). Handle Shift+F1 for the development camera before F1. A HUD check leaves the camera unchanged. Keep F3 for debug data. Respect remapping and conflict checks.
- While inspecting a vehicle, a check also expands the condition panel if enabled. A check cannot bring back an old use prompt or a hidden diagnostic panel.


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

### Contextual crosshair

Leave the centre empty until the player looks at something usable within reach. Anchor the mark at the centre of the active camera viewport. Respect split render areas, UI scale and any letterboxing. Changing a binding, scrolling the list or hiding the weapon readout must never move the mark.

| Style | Appearance |
|---|---|
| Off | No aim mark. Actions may still appear. |
| **Dot** | Default. A 2 px HOT square with a 1 px dark edge. |
| Cross | Four 6 px ticks with a 4 px gap from the centre. |
| Dot and cross | Draw both at the same centre. |

Determine visibility from a **live, actionable target**. A delayed result, refusal or old prompt string cannot create a mark. Clear the offer and mark as soon as sight, range or permission is lost. Hide the mark during a timed job. Allow the mark to work with Interaction prompts disabled.

### Interaction placement

**Default to Below.** Centre the entire group, including the keycap, label, padding and any list border. Keep the aim point clear. Use the same anchor for a door, a ground item, a vehicle part and a container. Width comes from the measured group. A longer key name must expand the group evenly about its centre.

![The Close hood key and text sit below the dot. The vehicle check lines up with weather.](v3/img/vehicle-condition.png)

In **Settings → Interface → Interaction placement**, expose three choices in this order. Store the choice in the player profile. Use Below for new profiles, missing fields and Reset tab. Respect an explicit saved value. Changing crosshair style, Show HUD or prompt visibility preserves the placement.

| Choice | Anchor at 100% | At 1920 × 1080 |
|---|---|---|
| **Below** | Centre X. Top edge 24 px below centre Y. Lists grow down. | Top centre (960, 564) |
| Above | Centre X. Bottom edge 24 px above centre Y. Lists grow up. | Bottom centre (960, 516) |
| Offset | Legacy single action at (+17, +14), multiple actions at (+30, +24). Keep progress and results centred below. | Top left (977, 554) or (990, 564) |

Measure in logical pixels, then apply UI and HUD scaling once each. Recalculate on viewport, localisation or binding changes. Snap to the physical pixel grid at the end. Use a full-width centred parent in Bevy and align the group in the first layout pass. Never auto-flip as actions come and go. For unusually long labels, wrap at the safe area before reducing text size. Preserve row order in both vertical placements.

### Single offer and action selector

| Part | Construction |
|---|---|
| One action | Outlined 22 px high keycap, at least 22 px wide, 8 px gap, 16 px SemiBold verb. No surrounding panel. |
| Two or more | One panel at least 132 px wide. Use a 1 px STEEL hairline, 66% VOID fill, 4 px vertical padding and 26 px rows. Keep up to five rows visible. |
| Active row | Move the keycap with the wheel selection. Use HOT and a 2 px AMBER stroke on the left. |
| Other usable rows | Use BONE and reserve the same key column. In high contrast use HOT over a darker fill. Keep unavailable choices distinct and supply a reason if the game offers one. |
| Text | Resolve the actual binding. Use short sentence-case phrases such as **Open**, **Get in**, **Take gauze** and **Close hood**. Keep proper names intact. |

Keep rows left-aligned inside the centred panel. Measure the widest binding and action in the offer set so wheel input cannot shift the panel. Give the wheel to the selector only while multiple usable choices are present. Retain explicit map zoom while its modifier is held. The selected row owns the action. Do not show a second key or navigation arrows.

[Door actions](v3/img/door-actions.png) · [Try Below, Above and Offset against the supplied captures](v3/interaction/Wormwood_HUD_Review.html)

### Item use, progress and results

Give the interaction area one owner per frame. Keep **Interaction prompts** independent from progress so a player who hides offers still knows a job has started. The master visibility rules apply to all three states.

1. **Work in progress.** Replace the prompt and mark with the existing 24-segment ring and one action label. Draw 2 × 2 px marks on an 11 px radius. For Below, place the ring centre 36 px below aim, then start the label 56 px below aim. Mirror the group for Above so the ring stays nearest the aim point. Read real job progress, including vehicle work. Release selector wheel capture.
2. **Refused action.** Display a short, relevant reason in sentence case without a keycap. A refusal must not extend the lifetime of the previous offer. Clear it on a new target or valid action.
3. **Live offer.** Display either a single action or the list. A new offer takes priority over an old result.
4. **Completion or interruption.** If the area is free, display a short result for at most two seconds. A new job, a relevant target change or dismissal clears it immediately. Avoid stale rings after pause, interruption or lost focus.

[Use progress reference](v3/img/item-use.png)

### Vehicle condition

Show this check only while the player is inspecting a relevant vehicle. Align it with the left edge of weather. Reserve the weather anchor even if that group is hidden. Start 48 px below its normal lower edge and allow a minimum of 16 px in a constrained layout. Keep the panel clear of the target and out of routine driving. At 100% the reference inset is 26 px and the nominal top is 142 px.

Use a 254 px starting width, a 1 px STEEL hairline, a 72% VOID fill, 10 px side padding, 12 px uppercase headings, 14 px labels and 22 px rows. Align values on the right using tabular digits. Separate groups with fine rules. Use **Missing** in `#E4785B` and **Fitted** in HOT. A zero level must remain visibly distinct from a missing component.

| Group | Compact example | Full check |
|---|---|---|
| Engine | Missing battery, radiator and spark plugs | All fitted and missing engine components |
| Fluids | Oil 0.0 / 5.8 L, left tank 0.0 / 39 L and right tank 0.0 / 39 L | All levels and individual capacities |
| Wheels | Front left and rear right missing | Four road positions plus the spare, each with its own status |

**Contextual** shows faults and fluid levels. Hide empty fault groups. F1 expands to the full check while inspecting, following the tap and hold timing in section 2. **Full** shows all supported entries throughout inspection. **Off** suppresses the check, including F1. Derive components and capacities from the vehicle. A fitted spare cannot satisfy an empty road-wheel position. The eleven rows describe the supplied UAZ example.

### Driving readout

Use the strip for the driver in the external camera with **Driving readout** enabled. In the cockpit, keep the instrument panel primary. Hide the strip for passengers, on foot and whenever the shift gate is visible. Centre it 64 px above the bottom edge. Keep its baseline and total width stable.

Use a 38 px high strip, 12 px horizontal inset and 14 px main gaps. Set speed and engaged gear in 22 px type. Reserve 40 px for three speed digits, 24 px for gear and 12 px type for the unit. Give LIGHTS / MAIN, HANDBRAKE, 4WD and LOW fixed fields of 50, 72, 32 and 38 px in the English example. Increase these widths for longer localisations. Use 13 px indicators. Brighten active functions and keep inactive ones readable. HANDBRAKE tracks the parking brake, independently of the brake pedal.

[Driving readout](v3/img/drive.png)

### Shifter and refused shifts

Show the held shift control for the driver while its binding is down. The default binding is Left Alt. Position the lower-right panel 16 px left of the **reserved** weapon rectangle, with their bottom edges aligned. Its position must remain fixed when that panel fades. At 100%, the example panel is 326 × 168 px, right inset 274 px and bottom inset 25 px.

| Part | Construction |
|---|---|
| Gate | Use vehicle data for each position, the channel and neutral. Reference drawing 120 × 96 px with 20 px padding. Use a 9 px square knob. |
| UAZ example | Reverse at upper left, 1 above 2 in the centre and 3 above 4 on the right. |
| Engine speed | 8 × 120 px vertical bar and a short limit tick. Read the actual engine state. |
| Engaged gear | Always show the actual gear in 34 px HOT, including N and R. |
| Pending or rejected gear | While the two differ, show a 13 px amber request such as **REQ 3** beside the engaged gear. A refused change from neutral leaves **N** large and bright. |
| Feedback | Place a brief 15 px sentence above the gate with an 8 px gap. Show a specific reason only when the drivetrain supplies it. Clear the request on release or engagement. |
| Auxiliary controls | Resolve the real front-axle and range bindings, G and T by default. Use the same outlined keycaps as interaction prompts. |

[Engaged shift](v3/img/shift.png) · [Refused shift](v3/img/shift-refused.png)

### Gear B · floating Modding slots

Right-click a weapon and select **Modding**, or use the same action from Inspect. Retain the Gear B title bar, left readouts and footer. Give the right side one continuous **978 × 652 px** model view. Float square 62 px cells around the projected attachment points. Keep the labels horizontal and close to their own cells. Use one thin leader per slot. Highlight only the line for the hovered, focused or open slot.

![Floating Gear B slots following a three-quarter view of the BRN-180](gear/modding/previews/1280x720/03-three-quarter.png)

- Project the model's live attachment positions through the preview camera after rotation, zoom, part changes and pose changes. Reposition the cells around the silhouette. Separate overlapping targets and keep them within the window.
- Pin the open list and slot positions while the player compares parts. Reproject leaders for the proposed assembly. Do not move the click target under the pointer. Restore the current assembly on dismissal.
- Keep each 5 px square endpoint attached to the visible projection. Dim far-side lines. If a point is offscreen at high zoom, use a dashed line to the edge and omit the endpoint. Keep the cell clickable.
- Preserve selection and keyboard traversal by slot identity, independently of its screen coordinates. Hide children of empty parents. Required empty cells use an amber edge and **Required**. Optional cells remain empty.
- In the static fallback, keep the parts editable in the side view. Omit live projection. Use the full [Gear B Modding specification](gear/modding/README.md) for geometry, interactions, item ownership, captures and checks.

[Open the standalone prototype](gear/modding/Wormwood_Gear_Modding.html) · [End-on](gear/modding/previews/1920x1080/20-end-on.png) · [Opposite side](gear/modding/previews/1920x1080/21-reverse.png) · [Steep angle](gear/modding/previews/1920x1080/22-steep.png)

## 5. Pause

![Pause menu anchored to the left with Resume selected](v3/img/pause.png)

Position the list about 8% from the left edge and near the vertical centre. Leave the rest of the frozen game view visible. Apply a dark left-to-right gradient behind the type, strongest at the left and roughly 15–28% across most of the view. No enclosing window, title tab, redundant Esc footer or outlined button stack.

Order actions as **Resume**, **Settings**, **Main menu**, **Exit to desktop**. Hide Main menu until a real destination exists. Use approximately 43 px row height and add 18 px before exit. Start focus on Resume. Use a slim amber stroke and a subtle row tint for selection. Keep exit neutral until targeted. Confirm destructive navigation with a clear consequence and default focus on Cancel. Issue `AppExit` only after confirmation.

Esc resumes from pause and steps back from settings. During rebinding, Esc cancels capture first. A confirmation consumes Esc before the parent screen. Keyboard, mouse and controller focus must be visible and must not fight a stationary pointer.

## 6. Settings

![Interface settings with default visibility and scale](v3/img/interface.png)

Use a centred graphite panel around 900 × 535 px, expanding to 900 × 556 px on Interface when needed at 1080p with a thin edge, approximately 24 px side padding, two 406 px columns and a 38 px gutter. Use 40–41 px rows, 192 px controls, a single aligned value edge and a stable footer. Give the world a moderate dim layer. Keep an active tab underline, two section captions and one short help line that updates on hover or focus.

| Tab | Controls |
|---|---|
| Video | Display mode and resolution dropdowns, VSync checkbox, FOV slider with degrees |
| Graphics | Quality preset and tier steppers for textures, shadows, grass, fog and sky, clouds and rain. Checkboxes for temporal AA, bloom, film grain, vignette and lightning flashes. Sliders for render scale and brightness. |
| Audio | Master, ambience, weather and effects sliders with percentages |
| Controls | Click-to-bind rows, mouse sensitivity slider with a numeric entry option, invert Y checkbox |
| Interface | Visibility, HUD scale and opacity, interaction placement, crosshair, vehicle controls and accessibility as listed below |

### Interface defaults

Keep these settings independent. Disable irrelevant inputs temporarily while retaining their last values. The section 2 group preferences remain unchanged.

| Control | Default | Choices and behaviour |
|---|---|---|
| Show HUD | On | Master visibility. Preserve saved group and interaction preferences. |
| Interaction prompts | On | Show current offers and the action selector. Respect the mark and work states independently. |
| Interaction placement | **Below** | Below, Above, Offset. Commit with Apply. Never switch on target change. |
| Crosshair | Dot | Off, Dot, Cross, Dot and cross. Contextual on usable targets. |
| Vehicle condition | Contextual | Contextual, Full, Off. Active while inspecting a vehicle. |
| Driving readout | On | Driver in external view. Suppressed while shifting. |
| Shifter with HUD off | Off | Permit only the held shift control when the master is off. Never bypass a menu. |
| HUD scale / HUD opacity | 100% / 100% | 80–130% scale and 50–100% opacity. Apply each once to the group. |
| Exact bearing / High contrast icons | Off / Off | Preserve manual bearing checks. Raise contrast on icons and available actions. |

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
| Aim and prompts | `src/ui/hud/aim.rs`, `selector.rs`, `body.rs`, `visibility.rs` | Share the viewport anchor and choose one active message before layout. Keep target validity separate from transient text. |
| Vehicle | `src/ui/hud/drive.rs`, `feed.rs`, `assets/data/vehicles/uaz469.ron` | Keep gear, request and reason separate. Build the gate from vehicle data. Drive the check from actual components. |
| Preferences | `src/core/settings.rs` and `src/ui/menus/settings/` | Add defaulted placement and condition enums and the shifter exception. Preserve existing driving and crosshair settings on migration. |
| Gear | [Prototype source](gear/modding/src/) and [handoff](gear/modding/README.md) | Project after world transforms are current. Only the inventory can commit an assembly change. |
| Input | `src/input/actions.rs` | Resolve actions and their bindings before drawing prompts. Dispatch one action per key or chord. |
| Menus | `src/ui/menus/pause.rs`, `src/ui/menus/settings/` | Give the topmost screen input priority. Keep staged and committed settings separate. |

The [source review](v3/interaction/Wormwood_HUD_Review.md) records findings against the pinned revision, including the unconfirmed source path for the hood checklist. Use this guide for the target behaviour.

### Acceptance checks

- [ ] At 720p, 1080p, 1440p, 4K and ultrawide, check text floors, safe margins, long labels, focus order and scale endpoints. Compare identical views over sky, foliage, rain and a dark interior.
- [ ] Exercise all four groups in all three modes. With the map Off and compass Contextual, tap F1. Only the compass should appear out of those two. Disable Show HUD and repeat. Confirm settings survive restart.
- [ ] Hold F1, pause, release and resume. Check that the manual reveal clears. Verify C crouches and Shift+F1 only controls the development camera.
- [ ] Turn through 359° to 000°. Confirm the arrow stays up and N stays upright. Check both zoom limits, coordinates, sheet edges and the missing-sheet state.
- [ ] Fire down to 20%, empty the magazine, reload and unequip. Check the active mode, reserve count and timer. Verify that an empty magazine respects Off.
- [ ] Lose sight of an interaction target while the prompt is visible. Confirm it clears. Pause and verify that Esc dismisses only one layer at a time.
- [ ] Start from an existing profile without a placement value. Verify Below, then Apply Above and restart. Check legacy Offset, Revert and Reset tab with a long rebound interaction key.
- [ ] Cycle one, two and six actions. Check the five-row limit, key alignment, readable alternatives, lost target and a refusal. Start, complete and interrupt work. No stacked key, dot and ring.
- [ ] Inspect the UAZ with missing parts, empty fluids and a fitted spare. Exercise compact and full checks, F1 tap and hold, Off and loss of focus. Verify the strip does not move at 99 to 100 km/h or when switching lights.
- [ ] In both vehicle cameras, engage and refuse third from neutral. Test passengers and both master-off states. Verify the shifter position when the weapon panel disappears.
- [ ] Rotate the rifle through side, end, reverse and steep views at 0.5×, 1× and 3×. Verify cell access, projected endpoints, focus and stable previews. Confirm an interrupted edit leaves ownership unchanged.
- [ ] Test Reset tab, Revert, Apply, a failed save, key conflicts and the 15-second display rollback. Compare new in-engine captures with the reference frames before changing the guide.

## 8. Preview controls

Open `docs/ui/v3/preview/index.html` locally with its adjacent files intact. No build or server is required. On GitHub, the HTML link opens the source. The preview starts at idle. Press **Esc → Settings → Interface** to change the defaults, select **Apply** and press **Esc** twice to resume.

| Input | Preview action |
|---|---|
| F1 or H | Tap to reveal for three seconds or hold until release. H is a browser fallback. |
| 1 / 2 / 3 | Switch between normal, low and empty weapon examples. |
| 4 | Compact vehicle condition and Close hood. Check with F1. F returns to idle. |
| 5 | Door selector. Use the wheel to change options and F to act. Get in changes to the driving example. |
| 6 | Item use. F plays progress and its result again. |
| 7 / 8 / 9 | External driving strip, held gate and refused shift examples. These keys select preview states only. |
| R | Trigger the weapon panel timer. |
| Left / Right | Turn the heading. The map rotates beneath the fixed arrow. |
| Hold M and scroll | Zoom the minimap. Scroll up to get closer and down to widen the view. |
| Hold N | Simulate navigation for the contextual compass and map. |
| B | Cycle through three backgrounds and trigger the weather panel timer. |
| F on scene 3 | Inspect the tree when prompts are enabled. |
| Esc or click the scene | Open pause. Use Up, Down and Enter or the pointer to select a pause action. |

The [screenshot comparison](v3/interaction/Wormwood_HUD_Review.html) uses the actual door and engine bay backgrounds. Select Original, Below, Above or Offset. Test the wheel in Door, F1 in Hood and F in Item use. Its local comparison controls are separate from the main settings preview. The [Modding prototype](gear/modding/Wormwood_Gear_Modding.html) starts in Gear. Right-click the rifle on Ground and choose Modding.

The preview simulates visibility, input and settings on still images. It does not connect to Bevy. Graphics and audio changes are illustrative. Changes last until reload. Main menu and Exit return to the opening view after confirmation.

Keep the `v3/` directory beside this file when moving the guide. The preview includes Roboto Condensed Regular and SemiBold with their [font licence](v3/preview/data/OFL.txt). The minimap reference, example map, player arrow and view cone come from Wormwood under the [project licence](v3/preview/data/LICENSE.txt).
