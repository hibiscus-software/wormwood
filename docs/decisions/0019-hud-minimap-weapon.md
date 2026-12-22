# 0019 — HUD minimap and weapon block

Cody supplied a second HUD pack (`weapon_minimap_pack.zip`) during stage
09d: a round minimap, a weapon block, grenade icons, a player arrow, a view
cone, an example map sheet, a style guide and the Python tools. Same family
as 0007 and 0010 and merged the same way. He also asked for the status
block to move to the top left and for the minimap to work.

**Its own commit,** between the commit points of handoff 09d.

**Layout.** Status block top left, compass top centre, minimap top right,
weapon block bottom right, all 16 px from the edge. The debug overlay (F3)
had the top-left corner; it now sits under the status block.

**Merged into `ui`, not dropped over it.** As in 0010: the pack's own
`mod.rs` and `theme.rs` would have replaced the menus and the first HUD.
`theme.rs` gained the dim and warning levels, `level_color`,
`hud_shadow_faded` and four textures; `HudPlugin` adds the two elements;
both carry `HudRoot`, so they are shown in game only. The style guide's
sections are in `docs/ui/HUD_STYLE.md` (8 and 9).

**The shader is WESL.** The pack's `minimap.wgsl` copied Bevy's vertex
output struct by hand; the project's shaders are WESL and import it. It is
`assets/shaders/ui/minimap.wesl`, with the other shaders, not under
`assets/ui/`.

**One texture generator, again.** `tools/ui/gen_ui_textures.py` took the
pack's three functions and reproduces all 17 UI textures pixel for pixel.
The pack's mock-up tool is `tools/ui/preview_minimap_weapon.py`; its
pictures are the pack's own. `preview_hud.py` draws the status block on
the left.

**The map is drawn from the world** (`src/ui/hud/map_sheet.rs`). The pack's
example sheet is a made-up place. This world is generated, so the sheet is
drawn at start from what the world is made of: heightmap, ground map,
planted trees. Choices:

- 1 px per metre (512 px for the 512 m world), the scale the dial was
  designed against; with a mip chain, and the shader samples with it,
  because zoomed out the one-texel lines crawled as the map turned.
- Contours every 2 m (the hills span about 30 m), lighter than the pack's
  example: on real relief its strength drowned the ground.
- Woods are where crowns of 1.5 m and more stand, widened a quarter so a
  stand reads as one area.
- Wet hollows go 45 % towards the water colour and trodden paths 40 %
  towards the track colour: there is no lake or road to draw yet, and the
  map should not promise one.
- Drawn in `ui`, not `world`: it is a picture in the HUD's palette. `feed`
  remains the one place that reads the game.

**Grid reference.** The pack shows `X` and `Y` as four digits of the raw
position, which is negative over half of this world. They are metres east
of the sheet's west edge and north of its south edge (`HudMinimap::grid`),
so they are always positive and northings grow northwards as on a map.

**Zoom.** Hold `M` and scroll: a fifth per notch, 40 m to 320 m. `M` is a
fixed key (`KeyBindings::map`) and cannot be bound to movement; pressed on
its own it does nothing yet and is kept for the full map. The range is not
saved between runs. Heading-up only: nothing switches to north-up yet.

**Weapon block.** Shows the pack's placeholder AK-74. There are no weapons;
`HudWeapon` is there for the stage that adds them.

**Changes to the pack.** License headers rewritten to the exact
`CLAUDE.md` text; `#[allow(clippy::type_complexity)]` replaced by a type
alias; `#[expect(dead_code)]` on `MinimapMode::NorthUp`; doc and tool
paths moved under `docs/ui/` and `tools/ui/`.
