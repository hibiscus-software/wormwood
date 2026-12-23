# Wormwood · Gear B · Drag and drop

Open [Wormwood_Gear_Drag_Drop.html](Wormwood_Gear_Drag_Drop.html) in a desktop browser. The file works offline. WebGL 2 enables the 3D inspector. Dragging and selection also work with the static model fallback.

![Four items selected on Ground, then previewed over a free space and over an occupied slot](Wormwood_Gear_Drag_Drop.png)

## Try it

1. Right-click the equipped olive **BB-102** and choose **Open**. Its contents appear on the left. Leave the window open while you use the other grids.
2. Start in an empty cell below the oil tin on the right of **Ground**. Hold the left mouse button and draw a box up over the tin, gauze, field dressing and spark plugs. Release. All four should have amber outlines.
3. Drag one of the selected items over the open pack. Green cells show where all four will land. Hover over the pack’s oil tin to see **Occupied** in red. Release there to cancel, or find green space and release to move the group.
4. Drag the tool roll and press **R**. Its three horizontal cells become a vertical strip. Press **Esc** before releasing to cancel. **R** rotates an entire selection the same way.
5. Open the coyote backpack on **Ground**. Move items directly between the two windows. Both the worn pack grid and its window show the same items.
6. Press **H** to enter the hideout. Drag an item from **Stash** onto the **Ground** tab, hold briefly, then place it in the grid. Reverse the process to store it. The field view only offers Ground.

## Controls

| Input | Result |
|---|---|
| Left-drag an item | Move it or its selected group |
| Left-drag from empty space | Draw a box to select every visible item it touches |
| Ctrl-click or Cmd-click | Toggle an individual item |
| Shift-click or Shift-drag | Add items to the current selection |
| Ctrl-drag from empty space | Toggle items inside the box |
| Click empty space | Clear selection |
| R during a drag | Rotate 90° clockwise around the grabbed cell |
| Hold at a scrollable edge or use the wheel | Scroll the grid under the item |
| Hover over Ground or Stash in the hideout | Switch grids after 350 ms while holding the item |
| Drag a carried dressing to Quick Use | Assign a free shortcut without moving the item |
| Drag a backpack to the backpack mount | Equip it or swap packs |
| Right-click an item | Show actions for its type, location and available storage |
| Double-click an item | Inspect its model, size, weight, condition and description |
| Drag model / wheel | Rotate on two axes / zoom from 0.5× to 3× |
| Double-click model, Reset view or 0 | Restore the original angle and zoom |
| Drag title bar | Move a window within the screen |
| Arrow keys | Rotate in Inspect or use Up and Down to navigate an open menu |
| Enter | Select the highlighted menu action |
| Esc | Cancel the drag or confirmation, dismiss the menu or inspector, clear selection, close the top backpack, then close Gear |
| Tab | Toggle Gear and the field HUD |
| H / F8 | Switch between field and hideout / restore demo state |
| Wheel over a grid | Scroll only that grid |
| Assign shortcut on a carried dressing | Assign an available number starting at 4. Press it in Gear to inspect the dressing. |

## Selection and placement

- Use a pale blue marquee while selecting and amber outlines after release. Start a box inside an open bag to select only its contents. A box on the main screen skips items obscured by windows. Multiple views of an item share one identity.
- Preserve relative cell positions for items selected within a grid, including existing gaps. Use a compact layout up to four cells wide for picks from different grids. The two pockets share a selection row. A single item cannot cross the dark center seam.
- Rotations affect the item footprint and thumbnail. The source stays in place until the drop succeeds. The selected items can overlap their own former positions. A red preview gives a reason such as **Occupied**, **Outside grid** or **Pocket divider**. A release over red or outside storage cancels the entire move.
- A selected pack carries its contents once. Its child items are excluded from the moving group. Keep contents attached during equipment swaps and confirm before dropping a worn, loaded pack on the ground.
- A successful group move leaves the group selected. The context menu acts on the right-clicked item. The prototype remembers each grid’s scroll position separately. The same example Ground items appear in both locations so transfers are easy to test.

## Menu and inspector rules

Use one action list per item. Both surfaces show the same choices in the same order. Omit the command for the view already open. An equipped pack offers Inspect, Open and Drop in the field. The equivalent inspector keeps Open and Drop. The contents window keeps Inspect and Drop.

- Keep the selected item outlined while the menu is open. Anchor the list by the cursor and flip it inward near a screen edge. Clicking outside dismisses the menu.
- Keep unavailable destinations visible with a reason such as **No space**. Hide actions that have no meaning for this item. Separate Drop at the bottom of the menu and at the far end of the inspector. Use rust red for Drop and invalid placements.
- Confirm a loaded backpack drop once and show how many items will remain inside. A loose item's Drop moves it directly to the Ground grid. Neither operation deletes an item.
- Keep each compartment independent. Check the full rectangular footprint before moving anything. For the Take action, try each pocket, then the equipped pack, in row order. Prevent a bag from going inside itself or another bag. Clear shortcuts when the linked item leaves the player.
- Keep storage attached to the pack instance. A swap places the worn pack at the external location and equips the selected one. Derive loaded weight, carried weight and occupied cells from the contents after each move.

## Visual specification

The reference resolution is 1920 × 1080. Scale both axes together. The 204 px menu has 35 px rows, a 1 px edge and a 2 px selection mark. The inspector is 656 px wide with a 46 px title bar, 410 px viewer and 35 px action buttons. The contents window is 418 px wide with 62 px cells. Split each 48-cell example pack into one 6 × 6 bay and two 3 × 2 bays. The field grid retains the darker outer edge from Gear B.

| Element | Color |
|---|---|
| Inspector body / title | `#121617` / `#222829` |
| Primary / secondary text | `#F1EFE6` / `#A1A9A7` |
| Focus / Drop | `#CFAA5A` / `#DF8167` |
| Selection box edge / fill | #82B2D4 / #528ABD at 25% |
| Valid edge / fill | #98CE80 / #579D46 at 43% |
| Invalid edge / fill | #F28B72 / #BE4639 at 41% |

### Full-resolution captures

[Box selection](previews/Box.png) · [Moving four items](previews/MoveGroup.png) · [Rotated group](previews/GroupTurn.png) · [Open pack selection](previews/Select.png) · [Valid placement](previews/Accept.png) · [Occupied cells](previews/Reject.png) · [Rotated roll](previews/Rotate.png) · [Blocked roll](previews/Blocked.png) · [Two open packs](previews/TwoBags.png) · [Stash transfer](previews/StashMove.png)

[Gear](previews/Gear.png) · [Carried actions](previews/Equipped_Actions.png) · [Carried inspector](previews/Equipped_Inspect.png) · [Drop confirmation](previews/Drop.png) · [Ground actions](previews/Actions.png) · [Ground inspector](previews/Inspect.png) · [Backpack contents](previews/Contents.png) · [Unrolled tools](previews/Tools.png) · [Hideout](previews/Stash.png)

## Source and Bevy handoff

This is a browser prototype on the existing Wormwood field capture. State lives in memory. Weights, capacities, condition and descriptions are examples. Gear is the active tab. Other tabs, the empty rig and belt mounts, and the special equipment slots are visual references. The prototype covers drag and drop, menu actions and inspection. It does not simulate treatment, persist a save, or connect to the game runtime.

- [drag.js](src/drag.js) handles the selection rectangle, click modifiers, window ordering, scroll offsets and temporary placement overlay. Use one pointer capture throughout a move and cancel on focus loss.
- [placement.js](src/placement.js) computes the group footprint in cell coordinates. Represent a move in Bevy with a list of item IDs, destination container and compartment IDs, cell coordinates and quarter turns. Validate the entire batch again on release. Apply all changes together only if every placement passes.
- [inventory.js](src/inventory.js) defines instances, actions, placement and commits. In Bevy, keep the game inventory authoritative. Send the instance ID and action from both surfaces, then check reach, ownership and space again before changing storage. Validate both halves of a swap together.
- [main.js](src/main.js) handles pointer input and the window stack. Route input to the topmost surface first. Capture the pointer during rotation and suppress camera look and world interaction while Gear is open.
- [viewer.js](src/viewer.js) renders the selected mesh with an orthographic camera and separate lights. In Bevy, isolate the inspection camera and model on a render layer, render to a texture and rotate a centered parent. Update on input or model changes. The browser viewer reads just the supplied static glTF layouts.
- [actions.js](src/actions.js), [theme.css](src/theme.css), [gear.js](src/gear.js) and [storage.js](src/storage.js) define buttons, styles, grid layout and compartment shapes.
- The HTML contains the Wormwood BB-102 inventory meshes in olive and coyote, gauze, IPP-1, M-8V tin, jerrycan, spark plugs and both tool-roll poses. Thumbnails come from those meshes. The embedded WebP maps are reduced for preview. Keep the original project textures for production. See the [project](src/LICENSE.txt), [typeface](src/OFL.txt) and [Three.js](src/LICENSE-THREE.txt) notices.

## Rebuild and checks

Keep the supplied HTML as the asset container. Run `node Rebuild.cjs` in the extracted folder to refresh the inline UI sources and CSS. Changes to the renderer also require Three.js 0.180.0 and esbuild 0.25.10, then `node Rebuild.cjs --viewer`. Captures are separate reference images.

Run `node Check.cjs` to verify placement, item ownership and 800 simulated actions with Node alone. For the interaction tests, install Playwright and Chromium and run `node BrowserCheck.cjs` and `node DragCheck.cjs`. The optional `CHROMIUM_PATH` environment variable selects an existing Chromium executable. The browser check covers rotation, zoom, reset, nested views, transfers, loaded-pack handling and shared actions at 1920 × 1080 and 1366 × 768 across the test sequence.

The drag tests use actual mouse and keyboard input at 1920 × 1080 and 1280 × 720. They cover selection, cancellation, group rotation, overlapping grids, transfers, the pocket seam, shortcut binding, pack swaps, hideout tabs and automatic scrolling.
