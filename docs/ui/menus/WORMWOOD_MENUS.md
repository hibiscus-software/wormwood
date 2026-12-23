# Wormwood · Main menu, loading and pause

> In this repository: the guide as supplied with the menus package, with
> its links and one module path pointed at where the files now live
> (`src/ui/menus/`, `assets/ui/textures/menus/`, `assets/ui/textures/logo/`).
> What was built from it, and where the game differs, is in
> `docs/decisions/0025-menus-loading-presence.md`. The package's browser
> preview was not brought in.

This addendum replaces the text-only pause heading in the V3 design. Keep V3 gameplay, the circular minimap, contextual visibility settings and the existing Settings tabs. Hide gameplay UI while a menu or loading screen owns input.

## Main menu

![Garage main menu](Main.webp)

Use the dark wall of the garage for the title and actions. Keep the opening on the right clear so the apartment building, pylon and vehicle remain visible. The title is a texture. All controls are live text.

| Row | Behaviour |
|---|---|
| Continue | Show only after a valid save is available. Select it first when present. |
| New game | Select first on a clean profile. Create a new world without silently replacing an existing save. If the game has only one save, confirm replacement first. |
| Settings | Open the shared panel over the garage. Back restores focus to Settings. |
| Exit to desktop | Leave a larger gap before this row. Confirm with Cancel focused. |

Use the menu as the landing screen. A separate key press to get past the title adds no useful choice here. Keep the mouse and keyboard on one focus index. Mouse movement changes the row, while a resting pointer leaves keyboard focus alone. Use the topmost dialog for Enter and Esc. Consume an activation once so it cannot trigger another action when the view changes.

## Pause

![Pause over Wormwood gameplay](Pause.webp)

On Esc, capture the current view or keep rendering the frozen scene, suppress gameplay actions, hide the HUD, clear held checks and show the pointer. In a single-player session pause the simulation. If the game later supports a shared world, make the pause behaviour explicit to players.

Order the actions **Resume**, **Settings**, **Main menu**, **Exit to desktop**. Resume starts selected. Another Esc or Resume restores the current view, pointer mode and input context. Allow the existing Settings panel to open over the frozen scene. On Back, return to the Settings row. Preserve the staged changes, Apply, Revert and discard confirmation rules from V3.

For Main menu or Exit, explain the actual consequence, focus Cancel and keep the scene intact until confirmation. If saving is required, wait for its success before unloading the scene. Keep Quit neutral until focused. No repeated logo in Settings, persistent footer or second title behind a dialog.

## Loading

![Startup](Boot.webp)

Start with a near-black field, a small badge and an indeterminate line. Load the badge and font first, or use only a plain line until they are ready. The first frame must not depend on the garage or the world. The title can open when menu assets and the local save index have resolved. An empty profile is a valid result.

![Loading terrain](Loading.webp)

For a world transition, use the graded treeline behind the pylon badge. Keep one changing stage, a thin line and one short hint. Resolve the HUD check key from the active binding. Reserve the hint's space when it is hidden. The HTML uses the V3 default F1. Avoid unrelated lore, fake coordinates and a second progress indicator.

| Readiness check | Text while waiting |
|---|---|
| Initial world data available | READING WORLD DATA |
| Spawn terrain and collision usable | LOADING TERRAIN |
| Required scene objects available | LOADING OBJECTS |
| Player placed safely and camera attached | PREPARING PLAYER |
| First valid frame rendered behind the overlay | PREPARING WORLD |

The next unresolved check supplies the label. Work may complete out of order. Report a percentage only when the denominator describes the same required work across frames. With unknown work, use the moving segment and omit the number. Stop motion under reduced motion preferences. Progress is independent of the transition decision. All five world checks must pass, even after every counted asset has loaded.

Keep the loading UI updating on the main thread while expensive scene work runs in background jobs or bounded steps. Render the world underneath the overlay so waiting for its first frame cannot deadlock. Enter gameplay only after that frame is ready. Skip artificial delays. The browser demo stretches its example transition to about five seconds for review.

On a required failure, freeze progress, show a short reason and offer Main menu and Retry. Use the safe action as the default. Retire the failed request, remove its partial scene and use a new ticket on retry. An optional background failure can fall back to the plain boot field. A failed load must leave the previous save intact.

## Drawing reference

Use a 1920 × 1080 design space. The numbers below are left and top coordinates in logical pixels. Fit a centred 16:9 area inside the viewport and keep backgrounds full bleed. Preserve both artwork aspect ratios. In the browser the loading badge follows 29.5% of viewport height and the status group stays 108 logical pixels from the bottom on taller displays.

| Element | Position | Dimensions | Details |
|---|---|---|---|
| Main title | 154, 176 | 688 × 129 | Clean transparent PNG, white tint |
| Main actions | 154, 454 | 354 × 58 each | 26 px SemiBold, 24 px extra before Exit |
| Pause title | 154, 372 | 384 × 72 | Same 16:3 texture |
| Pause actions | 154, 496 | 306 × 43 each | 19 px SemiBold, 18 px extra before Exit |
| Boot badge | 892, 440 | 136 × 136 | Centre over the short line |
| Boot track | 750, 674 | 420 × 3 | Move a 17% segment back and forth |
| World badge | 892, 251 | 136 × 136 | Keep clear of the treetops |
| Stage and percent | 154, 876 | 1612 × 27 | 23 px and 21 px SemiBold, opposite edges |
| World track | 154, 919 | 1612 × 4 | Anchor fill to the left |
| Hint | 154, 946 | 26 high | 18 px Regular and 15 px keycap |

Use Roboto Condensed. Keep the main title at least a quarter badge diameter from nearby UI. Adjust menu text to remain readable at 720p. Preserve square edges. Avoid glowing outlines and panel frames around menu lists.

| Colour | Use |
|---|---|
| `#FBCA41` | Untinted title and badge, selected row stroke, load progress |
| `#F2F0E8` | Active text |
| `#D4D2C8` | Inactive menu actions |
| `#585C54` | Empty progress track |
| `#B5523C` | Focused exit stroke or destructive confirmation |
| `#08090A` | Dark base |

Draw the selected row's fade behind the text. Main menu focus begins 22 px to the left of the label with a 4 px stroke and 4 px vertical inset. Pause uses 18 px, 3 px and 3 px respectively. Keep the text baseline fixed on hover.

## Bevy integration

The package supplies textures, layout values and standalone Rust logic. The game's Bevy systems still need to own the UI entities, actual loading jobs, saves, input dispatch and state transitions. Merge these files selectively with the current project. Reuse installed fonts if identical.

| Source | Use |
|---|---|
| [layout.rs](../../../src/ui/menus/layout.rs) and [loader.rs](../../../src/ui/menus/loader.rs) | Expose from the existing UI module. Use `Menu::rows`, `Menu::row` and `Menu::logo` to build live controls. Pass logical viewport dimensions to `Rect::fit` once. |
| [Title](../../../assets/ui/textures/logo/title_2048.png) and [badge](../../../assets/ui/textures/logo/badge_256.png) | Import as sRGB RGBA with normal alpha and white tint. |
| [Garage](../../../assets/ui/textures/menus/garage.png) | Full-bleed cover. Apply [MenuShade](../../../assets/ui/textures/menus/menu_shade.png) over the image. |
| [Loading](../../../assets/ui/textures/menus/loading.png) | Full-bleed cover. The dark grade is included. Draw the badge, text and track separately. |
| [PauseShade](../../../assets/ui/textures/menus/pause_shade.png) and [Focus](../../../assets/ui/textures/menus/focus.png) | Stretch the single-pixel-height RGBA strips over the viewport or the active row. Clamp at the edges. Add the solid focus stroke separately. |

The Rust constants are relative to the asset root. The preview's WebP images are for the browser only. The engine uses the PNG assets.

1. Keep a single `Loader` in an app-lifetime resource. Call `begin(Request::Boot)`, `begin(Request::Continue)` or `begin(Request::NewGame)` once when entering the corresponding loading state. Store the returned ticket with the jobs.
2. Collect the active request's current readiness on the main thread. Ignore stale job results before they can mutate the scene. Reset the frame-ready flag at each new request. Use `None` for the count if total work is uncertain.
3. Call `update(ticket, ready, count, required_failure)` once per frame. Use `Event::Draw` to change the label and progress. Leave the current UI alone for `Ignore`. Handle `Failed` by offering recovery. On `Complete`, change to the destination exactly once, restoring input only after the overlay closes.
4. On cancellation, call `cancel(ticket)` and cancel or discard queued work and spawned entities. Only the host can clean up game objects. Gate the HUD against the gameplay and pause states as in V3.

This example illustrates the 63% frame from the preview. Supply current job counts and readiness at runtime.

~~~rust
use crate::ui::menus::loader::{Count, Event, Loader, Ready, Request};

let mut loader = Loader::default();
let ticket = loader.begin(Request::Continue);
let ready = Ready { world_data: true, ..Ready::default() };
let jobs = Some(Count { done: 63, total: 100 });
assert_eq!(
    loader.update(ticket, ready, jobs, false),
    Event::Draw { stage: "LOADING TERRAIN", percent: Some(63) }
);
~~~

## Source notes

The title and badge are unchanged exports from the supplied Wormwood logo kit. The garage is an edited version of the project's rainy courtyard menu artwork with the previous text and emblem removed. The loading landscape and pause backdrop come from the Wormwood V3 captures `distance_1_treeline_300m.png` and `distance_2_copse.png`. The preview also includes `weather_2_wet.png`. The gameplay view uses a sample HUD and map. These are rendered UI previews, with no claim of an integrated game build.

See the original [Wormwood capture directory](https://github.com/hibiscus-software/wormwood/tree/9c21ecf716527c978e8bd485cb48140673a6da9d/docs/screenshots/08), the bundled [project notice](../../../LICENSE) and [font license](../../../assets/ui/fonts/OFL.txt).
