# UI style guide

Gunmetal wireframe. The UI is a field instrument laid over a photoreal world:
flat dark fills, one-pixel lines, small condensed caps, almost no colour. It
should read as game UI at a glance and then get out of the way.

![Pause menu](img/pause_menu_detail.png)

Applies to every menu, HUD element and inventory screen. The pause menu
(`src/ui/menus/pause.rs`) and settings screen (`src/ui/menus/settings/`) are
the reference implementations.

![Settings](img/settings_menu_detail.png)

## 1. Principles

1. **Lines are code, textures are fills.** Every frame, divider and outline is
   a Bevy node border. A texture never contains a border, so lines stay exactly
   one pixel at any resolution and any widget can be any size.
2. **Flat first.** A widget is a translucent fill plus a hairline. Texture
   layers (grain, sheen) sit at 3–7 % opacity; if you can clearly see a
   texture, it is too strong.
3. **Small and dense.** Controls are 32 px tall on a 1080-line canvas. Prefer
   more rows over bigger rows.
4. **Colour is information.** Greys carry structure. Amber means "you are
   acting on this", red means "this destroys something". Nothing is coloured
   for decoration.
5. **Square and plain.** No rounded corners, drop shadows, glows, bevels,
   patterned fills or corner ornaments.

## 2. Canvas and density

| | |
|---|---|
| Logical canvas | 1920 × 1080; all sizes in this guide are logical px |
| Scaling | `UiScale = window_height / 1080` (`fit_ui_scale` in `src/ui/mod.rs`) |
| Texture density | 2× — a 16 px logical tile is a 32 px image |
| Tiling | `NodeImageMode::Tiled { stretch_value: 0.5 }` (`theme::TEXTURE_SCALE`) |

## 3. Palette

Cool, slightly green-blue greys. Text is warm bone, never pure white.

| Token | Hex | Use |
|---|---|---|
| `VOID` | `#08090A` | Panel fill (84 % alpha), full-screen dim |
| `GUNMETAL_900` | `#15181A` | Control fill, idle (86 %) |
| `GUNMETAL_800` | `#1E2224` | Title tabs; control fill, pressed (95 %) |
| `GUNMETAL_700` | `#2B3033` | Selected tab; control fill, hover (92 %); disabled lines |
| `GUNMETAL_600` | `#3D4447` | Hairlines: panel frames, idle borders, dividers |
| `GUNMETAL_500` | `#586064` | Keycap borders, disabled text |
| `STEEL` | `#8E9699` | Secondary text, hints |
| `BONE` | `#D4D2C8` | Primary text, hover border |
| `HOT` | `#F2F0E8` | Hover text; tint for all texture layers |
| `AMBER` | `#C9A24A` | Pressed / active / selected — the only accent |
| `RED` | `#B5523C` | Destructive action text, and its hover border |

Rules: at most one amber element on screen per interaction. Red is text and
hover-border only, never a fill. Add a new colour only for a new *meaning*
(e.g. a status green), and add it to this table and `theme.rs` together.

## 4. Type

Roboto Condensed (SIL OFL 1.1, Latin + Cyrillic), shipped as static instances
in `assets/ui/fonts/`.

| Role | Weight | Size | Colour |
|---|---|---|---|
| Panel tab title | SemiBold | 13 | `BONE` |
| Button label | SemiBold | 14 | `BONE` |
| Action button / tab label | SemiBold | 13 | `BONE` / `STEEL` |
| Option label / value | SemiBold | 13 | `BONE` (value disabled: `GUNMETAL_500`) |
| Section caption | Regular | 11 | `STEEL` |
| Hint / body | Regular | 11 | `STEEL` |
| Keycap | SemiBold | 10 | `STEEL` |

All labels are UPPERCASE, no letter-spacing, one line. Left-aligned in rows
and titles; centred only in fixed-width tabs and action buttons. Text is
always live text — never baked into a texture.

## 5. Texture rules

1. **White on transparent.** RGB is white (or neutral grey); the image carries
   only alpha/luminance. Colour and strength come from `ImageNode::color`, so
   one texture serves every state and theme.
2. **No lines, frames or text** in a texture (principle 1).
3. **Seamless** in both axes if it is a surface; the generator builds these
   from periodic noise so there is nothing to fix by hand.
4. **2× density**, power-of-two sizes for tiles, PNG RGBA 8-bit, straight alpha.
5. **Pixel-aligned decals.** Straight strokes sit on whole texture pixels;
   only diagonals are antialiased.
6. **Generated, not painted.** Every texture comes from
   `tools/ui/gen_ui_textures.py`, which keeps the set consistent and MIT-licensed
   with the project. Add a function there rather than committing a hand edit.

### Folders and names

```
assets/ui/
  fonts/                 RobotoCondensed-*.ttf, OFL.txt
  textures/
    surfaces/            seamless fills and gradients   <material>_<variant>.png
    decals/              small marks, tinted in code    <shape>_<direction>.png
    overlays/            full-screen layers             <name>.png
```

Icons, when they arrive, go in `textures/icons/` under the same rules as decals.

### Inventory

| File | Image | Logical | Mode | Tint and opacity |
|---|---|---|---|---|
| `surfaces/noise_fine.png` | 256² | 128² tile | Tiled | `HOT` 3 % on panels |
| `surfaces/sheen_v.png` | 4 × 64 | stretched | Stretch | `HOT` 3 % idle, 7 % hover, 4 % tabs |
| `decals/chevron_right.png` | 32² | 16² | Fixed | label colour |
| `overlays/vignette.png` | 640 × 360 | full screen | Stretch | none (pre-coloured) |
| `overlays/grain.png` | 256² | 128² tile | Tiled | none (pre-coloured) |

## 6. Components

Metrics: hairline 1, padding 12, gap 6, title tab 24, menu button 32, tab bar
32 (tabs 120 wide), action button 96 × 28, action footer 44.

**Panel** (`widgets/panel.rs`) — `VOID` 84 % fill, `GUNMETAL_600` hairline,
one fine-noise layer. A `GUNMETAL_800` title tab spans the top. An optional footer is separated by a
hairline and holds key hints.

**Button** (`widgets/button.rs`) — full width of its column, 32 tall, label
left with 12 px inset, chevron right. State is shown by fill, border and text
colour only; size and position never change.

![Button states](img/button_states.png)

| State | Fill | Border | Text | Chevron | Sheen |
|---|---|---|---|---|---|
| Idle | `GUNMETAL_900` 86 % | `GUNMETAL_600` | `BONE` | hidden | 3 % |
| Hover | `GUNMETAL_700` 92 % | `BONE` | `HOT` | shown | 7 % |
| Pressed | `GUNMETAL_800` 95 % | `AMBER` | `AMBER` | shown | 3 % |
| Disabled | `GUNMETAL_900` 50 % | `GUNMETAL_700` | `GUNMETAL_500` | hidden | 0 |
| Destructive | as idle / hover | hover: `RED` | `RED` | shown on hover | as idle / hover |

All state styling lives in one system, `style_menu_buttons`. Disable a button
by inserting `bevy::ui::InteractionDisabled`.

**Action button** (`action_button`) — 96 × 28, centred label, no chevron, same
states as above. The screen's primary action (Apply) has a `STEEL` idle border;
there is at most one primary per screen.

**Tab bar** (`widgets/tabs.rs`) — 32 tall strip (`GUNMETAL_900` 60 %) under the
title, hairline below. Tabs are 120 wide text buttons with no borders between
them.

| Tab state | Fill | Text | Underline |
|---|---|---|---|
| Idle | none | `STEEL` | none |
| Hover | `GUNMETAL_900` | `BONE` | none |
| Selected | `GUNMETAL_700` | `HOT` | 2 px `AMBER` |

The selected tab is always one step lighter than the title bar above it.

**Action footer** — 44 tall, hairline above. Navigation (Back) sits left,
followed by Defaults (resets the showing tab, pending until Apply);
decisions sit right, ordered Cancel then the primary action, 6 px apart.
Cancel and Apply are disabled while nothing is pending.

**Option page** (`widgets/selector.rs`) — two equal columns 24 apart, each a
section caption over 32-tall option rows 6 apart. A row is the label on the
left and a 200-wide control on the right.

**Selector** — `‹ value ›`: two 32 × 32 icon buttons (the chevron, flipped
for back) either side of a value box (control fill, hairline, centred
value). Arrows use the button states; the chevron is tinted like a label.
Enumerations wrap, numbers stop at their ends. An option that does not
apply disables its arrows and greys its value.

**Key binding** — a 200-wide value button showing the key. Clicking it arms
it: it holds the pressed look (`Armed`, amber) and reads `PRESS A KEY`
until a key arrives; Esc cancels.

**Key hint** — 16 px tall keycap with a `GUNMETAL_500` hairline, then the
action in `STEEL`.

**Menu backdrop** — vignette then grain over the frozen frame; panels sit on
top, centred.

## 7. Don't

- Bake a border, bevel, rivet, scratch or label into a texture.
- Round a corner, add a shadow or animate a size.
- Add hatching, stripes or corner brackets to a panel or control.
- Use amber or red as a fill, or two accents in one view.
- Scale a control up to "fill the space"; add whitespace instead.
- Raise a texture layer above ~8 % opacity.

## 8. Workflow

```
python3 tools/ui/gen_ui_textures.py assets/ui/textures   # rebuild every texture
python3 tools/ui/preview_menus.py assets/ui docs/ui/img # mock-ups, no game needed
```

Needs `numpy` and `Pillow`. The preview composes each menu the same way the
game does (fill → texture layers → hairline → text), so check a new texture
there first. Before committing a texture: it tiles without a seam, it is
white-on-transparent, it is listed in the inventory above, and its handle is
in `UiAssets`.

## 9. Code map

```
src/ui/
  mod.rs            GameUiPlugin, canvas scaling
  theme.rs          palette, metrics, UiAssets
  widgets/          layers.rs, panel.rs, button.rs, tabs.rs, selector.rs
  menus/            pause.rs, settings/ (mod.rs, options.rs, keys.rs)
```

Built against Bevy 0.20. `app::PauseState` (a sub-state of `InGame`) pauses
`Time<Virtual>`, the world clock and player input; its sub-state
`PauseScreen::{Main, Settings}` picks the panel. Esc pauses, steps back from
Settings, then resumes. Exit to Desktop quits. The settings screen edits
`PendingSettings`; `SettingsAction::{Apply, Cancel, Defaults}` commit it to
`core::Settings` (and `settings.ron`), discard it, or reset the showing tab.
Systems follow `Settings` from there. Add an option as a `Choice` in
`menus/settings/options.rs` (label, value, step) and list it in `fill_page`.
