# Wormwood · Gear B · Modding with floating slots

Open [Wormwood_Gear_Modding.html](Wormwood_Gear_Modding.html) locally in a desktop browser. All assets are embedded. The demo starts in Gear. It does not save or modify a game installation. WebGL 2 enables rotation and zoom. With WebGL 2 unavailable, the side profile still reflects all edits. The static fallback omits the projected lines and camera controls.

[Complete rifle](previews/1920x1080/02-complete.png) · [Part preview](previews/1920x1080/05-triad-preview.png) · [Keyboard selection](previews/1280x720/12b-keyboard-row.png) · [Separate HUD review](../../v3/interaction/Wormwood_HUD_Review.md) · [Interactive HUD comparison](../../v3/interaction/Wormwood_HUD_Review.html)

![Floating controls and their attachment points after rotation](previews/1280x720/03-three-quarter.png)

[Current V3 guide](../../WORMWOOD_UI_V3.md) · [Open slot menu](previews/1920x1080/19-floating-menu.png) · [End-on](previews/1920x1080/20-end-on.png) · [Reverse](previews/1920x1080/21-reverse.png) · [Steep angle](previews/1920x1080/22-steep.png)

## Try it

1. Right-click **BRN-180** at the top of Ground and select **Modding**. The same command appears in Inspect. The default rifle has 12 fitted components including its lower. Only Foregrip and Suppressor are empty. Drag in the space around the rifle, then rotate it past end-on. Watch the muzzle and butt pad trade sides. Hover a cell to trace its line in amber. Use 0 to reset.
2. Open **Muzzle** and remove the PWS FRC Triad. Open the slot again. Hover over a Triad from Pockets. The model and readouts preview the change. Move off the row or press Esc to cancel. Click a row to fit it. Two identical parts can appear because one started in the pocket. Their location labels identify the pocket and cell.
3. Check **Barrel** with the tool roll still on Ground. Both removal and replacement require the tool roll. Check **Handguard**. The long option requires the longer barrel.
4. Close the list and window. Right-click the canvas roll at the top right of Ground and choose **Take**. This also frees the cell the rifle needs. Open Modding again and select the 16 in option in Barrel. Gear now shows a 6 × 2 item. The original barrel retains its fitted muzzle and any child part. The long handguard is now available.
5. To see **No space**, start from F8 in Gear, take the roll and drag the small loose foregrip into the first vacant cell immediately to the right of the rifle. Check the 16 in row again. The original footprint remains intact.
6. Reset with F8 in Gear. In Modding, choose **Upper** and remove the Gen 3 upper. The status changes to Missing Upper. The slots owned by that assembly disappear. Open Upper and fit the assembly again to get its children back.
7. Try the four buttons under the tree. Folding the stock changes the default item from 5 × 2 to 4 × 2. Both sights, the extension and the fold retain their own states. Right-click a fitted slot to inspect or remove that part.
8. Close the window, draw a selection box on Ground and drag the selection to free cells. Open the coyote BB-102 to transfer items directly. Use H to check the hideout.

## Controls

| In Modding | Result |
|---|---|
| Right-click weapon → Modding, or Inspect → Modding | Open a single window above any open bags |
| Drag in view / wheel | Rotate on two axes / zoom from 0.5× to 3× |
| Double-click view / Reset view / 0 | Return to the starting side view |
| Click a slot / Enter on focused slot | Open fitting parts for that slot |
| Tab / Shift+Tab | Cycle through visible slots forward / backward |
| Up / Down | Move the preview through the list, including unavailable rows |
| Hover a row / leave the menu | Preview / restore live values |
| Enter or Space in list / click row | Revalidate and apply if valid |
| Right-click filled slot | Inspect or Remove |
| Drag title bar | Move the window with a 6 px screen inset |
| Click outside the list | Dismiss without applying the preview |
| Esc | Dismiss list, then window. Resume normal Gear dismissal order |
| Inspect / Close / title cross | Switch to the rifle inspector / return to Gear |

### Gear and contents windows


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


## Rules

### Parts, ownership and reach

- The weapon is a persistent lower instance. Each part has a unique instance ID, a game definition ID, child slots and local pose state. Only the root of a loose assembly occupies a grid. Every instance has exactly one owner.
- Required slots are Upper, Pistol grip, Barrel and Handguard when their parents exist. Missing parents hide descendants. A partial rifle can still be carried, inspected and moved. Missing performance data is shown as a dash.
- An item must match the slot interface. The long handguard requires the 16 in barrel in the proposed tree. The tool roll must be carried for a direct Barrel change. Detaching a whole upper leaves its barrel attached.
- Candidates are sorted by carried items, items inside open nearby bags, Ground, then accessible Stash in the hideout. The open session ends if the gun loses reach. The demo simulates reach through inventory ownership and location.
- Plan the entire edit on a clone. Check the resulting tree and the rotated rectangle at the existing grid origin, reserving the new footprint before placing anything else. A removal tries two pockets, worn compartments in order, then Ground, scanning each row left to right. A swap tries the incoming item's vacated origin first. Removed assemblies use their upright grid orientation. Never discard an item on failure.
- The default grid width is two for the lower, plus one for the upper, one for the short barrel or two for the long barrel, plus one for an unfolded stock. The presence of a magazine or pistol grip adds the second row. Rotation swaps axes. A detached upper with a barrel uses four or five columns. Other detached groups use the largest child dimensions on each axis. Suppressor, extension and sight poses do not add inventory cells in this sample.
- Sum each attached part's mass once. Refresh the main view, inspector, all duplicate grid thumbnails, total carried mass and pack occupancy from the same committed tree. Preview changes are local. On click, rerun the same validation against live state.
- Green indicates less mass, fewer cells, less recoil, smaller MOA or higher ergonomics or velocity. A change in the opposite direction is red. The displayed numbers demonstrate comparison and layout only. All values are sample data.

### Delivered definitions

| Parent | Slot | Definition |
|---|---|---|
| Root | Lower | `WPN_AR_BRN180` |
| Lower | Upper | `MOD_UPPER_BRN180_GEN3` |
| Lower | Pistol grip | `MOD_PGRIP_MAGPUL_MOE_BLK` |
| Lower | Magazine | `MAG_MAGPUL_PMAG_30_AR_M4_GEN_M3_BLK` |
| Lower | Adapter | `MOD_STOCKADPT_SIG_1913_LPT` |
| Upper | Barrel | `MOD_BARREL_BRN180_556_13P9IN` |
| Upper | Handguard | `MOD_HGUARD_BRN180_MED` |
| Upper | Rear sight | `MOD_SIGHT_MAGPUL_MBUS_PRO_LR_REAR` |
| Barrel | Muzzle | `MOD_MUZZLE_PWS_FRC_TRIAD` |
| Muzzle | Suppressor | `MOD_SUPP_OCL_POLONIUM` |
| Handguard | Front sight | `MOD_SIGHT_MAGPUL_MBUS_PRO_FRONT` |
| Handguard | Foregrip | `MOD_FGRIP_BCM_MOD_3_MLOK_BLK` |
| Adapter | Stock | `MOD_STOCK_MAGPUL_CTR` |
| Stock | Butt pad | `MOD_BUTTPAD_MAGPUL_CTR` |

The two extra, **prototype-only** alternatives reuse the earlier sample identifiers `MOD_BARREL_BRN180_556_16IN` and `MOD_HGUARD_BRN180_LONG`. Keep them outside production catalogues until approved model and item data exist.

 
### Selection and placement

- Use a pale blue marquee while selecting and amber outlines after release. Start a box inside an open bag to select only its contents. A box on the main screen skips items obscured by windows. Multiple views of an item share one identity.
- Preserve relative cell positions for items selected within a grid, including existing gaps. Use a compact layout up to four cells wide for picks from different grids. The two pockets share a selection row. A single item cannot cross the dark center seam.
- Rotations affect the item footprint and thumbnail. The source stays in place until the drop succeeds. The selected items can overlap their own former positions. A red preview gives a reason such as **Occupied**, **Outside grid** or **Pocket divider**. A release over red or outside storage cancels the entire move.
- A selected pack carries its contents once. Its child items are excluded from the moving group. Keep contents attached during equipment swaps and confirm before dropping a worn, loaded pack on the ground.
- A successful group move leaves the group selected. The context menu acts on the right-clicked item. The prototype remembers each grid’s scroll position separately. The same example Ground items appear in both locations so transfers are easy to test.

### Menu and inspector rules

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

### Modding geometry

All coordinates are logical pixels at 1920 × 1080. Scale by the smaller of width / 1920 and height / 1080 and centre the result. At 1280 × 720 multiply by two thirds. Cells and UI edges are included in border-box dimensions. Everything is square-cornered. The Modding surface uses flat fills. The unmodified Gear item backgrounds and inspector lighting remain as in Gear B.

| Region | Reference size and placement |
|---|---|
| Frame | x 320, y 160, 1280 × 760. 1 px outer edge, 1278 × 758 inside. Above the contents windows, below local menus. |
| Title | 1278 × 46. Left inset 16, gap 16, 1 px divider, name inset 16. Right close area 44 wide with an 18 px cross. |
| Body | 1278 × 652. Readouts 300 wide including a 1 px right rule. Model column 978 wide. |
| Readouts | 20 inset. Name gap 4. Status margins 12 above and 13 below. Values between 1 px rules with 11 px vertical inset. Tree heading margins 15 and 6. Indent 13 per depth with an 8 × 1 line and 7 px gap. |
| Pose buttons | Two columns by two rows. 20 from either side, 16 above footer. Height 30, gap 6, 1 px border. |
| Floating cells | 62 × 62 with a 1 px edge, contained 54 × 54 image and 92 × 62 hit region. Label starts 3 px beyond the outer edge, 2 px vertical and 4 px horizontal inset. Keep it upright. |
| View | x 621, y 207, 978 × 652. Side-on, muzzle right. Orthographic render target 1260 × 840. The static image has 48 horizontal and 134 vertical inset. |
| Leaders | Begin at the nearest point along the ray from the square centre through its edge. Draw a 1 px line to the actual projection with a 5 × 5 square. Far side at 30%. Highlight at 1.5 px. When clipped use a 4 px dash and 4 px gap to the viewport edge with no false endpoint. |
| Part list | 320 wide, 1 px edge. Maximum height 630 with scrolling. 46 high sticky heading and rows. Open 40 to the right of the cell centre or 360 to its left. Start at the cell top. Clamp to y 50 through 694 in frame coordinates, including the menu height. |
| List content | Heading and empty row inset 12. Action row inset 10, thumbnail 38 × 38, gap 8, changes or reason up to 92 wide. Fine 1 px dividers. |
| Footer | 1278 × 60 with 1 px top rule. 15 horizontal and 12 vertical inset. Help on left. Three 100 × 35 buttons, minimum width 100 and gaps of 8, aligned right. |

### Attachment projection and placement

1. Read the assembly after its pose update. The armature and visible part geometry use the same transforms as the slot points. Where the files supply sockets, inherit their transforms. Other points use per-part local anchors or empty-slot positions in the parent assembly. These prototype coordinates are in `src/assembly.js`.
2. Project each target through the same orthographic camera as the mesh. Convert normalised device coordinates to the 978 × 652 plane with `x = (ndc.x + 1) × 489` and `y = (1 − ndc.y) × 326`. The positions belong to the view, so dragging the window or scaling the whole canvas keeps the pointers attached.
3. Derive the preferred cell offset from the projected point, camera orientation, zoom and slot role. Offset and depth spread are in `src/floating.js`. Split the assembled vertices into local boxes and reproject these on rotation. Fit the model vertically before applying the requested zoom. The view can crop deliberately above 1×.
4. Keep cell centres in x 54–924 and y 63–584. Use the previous nearby position to stabilise motion. Resolve collisions against the projected boxes, then other labels and cells. Target 94 px horizontal or 104 px vertical separation. The final pass checks a conservative 92 × 101 region and selects the nearest free candidate if necessary. Retain the actual projected endpoint during every adjustment. In an end-on view multiple attachments can project to the same spot. Hover or focus one to trace it.
5. Do not change the DOM or keyboard order to match screen order. Use a single Tab cycle. Start with Stock, Adapter, Rear sight, Upper, Handguard, Front sight, Muzzle. Continue with Butt pad, Pistol grip, Magazine, Foregrip, Barrel and Suppressor. Skip missing descendants. Pose and fit changes preserve instance identity.
6. Pin cell positions while the choice list is open. The model and the endpoints follow the preview. A click outside dismisses it. Resume full placement after commit or cancellation. Fit the list to the actual cell position after scaled window drags. No idle animation or delayed leader motion.
7. Without WebGL 2, use the static side image and fixed fallback controls. Their centres come from `slotXPos`. Disable spin and zoom and omit the live leaders. All ownership and placement rules still run.

### Type

Use the embedded Roboto Condensed Regular (400) and SemiBold (600). The CSS family alias is WormUI. Use sentence case for actions and explanations. Use tabular numbers in the readouts. The smallest text is 12 px at the reference resolution.

| Element | Size / weight |
|---|---|
| MODDING / BRN-180 | 19 / 600, tracking 0.25 and 16 / 600, tracking 0.4 |
| Rifle name | 20 / 600 |
| Class, fitted-parts heading and list heading | 13 / 600, capitals, tracking 0.5 |
| Complete or Missing | 15 / 400, line 18 |
| Metric, previous value / current value | 15 / 400 and 15 / 600, line 22 |
| Fitted tree | 14 / 400, root 600, line 18 |
| Slot name / Required | 12 / 600 capitals, line 14 and 12 / 400, line 13 |
| Part name and Remove | 15 / 600, line 17 |
| Part location, deltas, refusal and empty list | 13 / 400 |
| Pose buttons | 14 / 400 |
| Footer help or refusal / action | 15 / 400 and 15 / 600 |

### Colours and states

| Role | Colour |
|---|---|
| Veil, outer frame, window shadow | `#04060768`, `#59605E`, `#00000099` and `#000000AA` |
| Body, title or list header, title divider | `#121617`, `#222829`, `#454C4B` |
| Close separator / hover | `#414846` / `#53352F` |
| Model background, label backing, footer and pose button | `#242929`, `#242929E6`, `#1A1F20` |
| Readout and footer rules, tree tick | `#434A49`, `#59605E` |
| Filled cell, optional empty, cell line and leader | `#15191AEB`, `#121617C9`, `#424847` |
| Primary, body or fitted slot, secondary or empty slot | `#F1EFE6`, `#D4D5CB`, `#A1A9A7` |
| Leader and square / hovered or selected leader | `#A1A9A7` / `#CFAA5A` |
| Required edge and text, Missing, current selection | `#CFAA5A` |
| Menu body, outline, hover and list dividers | `#151919`, `#565C59`, `#333936` |
| Menu shadow, thumbnail shadow | `#000000AA`, `#00000088` |
| Remove or refused action message | `#DF8167` |
| Disabled candidate, reason, disabled button | `#929B98`, `#B2B9B5`, `#7B8281` |
| Button fill, edge and text | `#242929`, `#49514F`, `#DBDCD3` |
| Better and worse | `#98CE80` and `#F28B72` |

Hover and keyboard focus brighten the cell edge and label to primary over the hover fill. Opening the list applies a 2 px amber mark to the cell's inner left edge. A highlighted row has the same mark. A required empty cell adds **Required**. An optional empty cell stays blank with a muted label. A denied candidate keeps its reason visible with 55% image opacity. Compare old and new values together. Reserve the rust message for a refusal. No idle spin or decorative animation.

## Source and Bevy handoff

| File | Responsibility |
|---|---|
| `src/actions.js` | Shared item actions and reused Gear symbols. Modding follows Inspect for weapons only. |
| `src/gear.js`, `storage.js`, `inventory.js`, `hud.js` | Original layout, compartment definitions, live instance store and field HUD. |
| `src/placement.js`, `drag.js` | Integral cell geometry, selection, move proposals, drag feedback and commits. |
| `src/main.js` | Window stack, focus, inspect, timers, input and painting. |
| `src/weapons.js` | Game IDs, example stats, slot graph, proposals, storage reservations and atomic commit. |
| `src/modding.js` | Projected leaders, preview controls, floating menus, stats and component thumbnail composition. |
| `src/floating.js` | Placement hints, projection clearance, hit-box separation and line clipping. |
| `src/viewer.js`, `assembly.js` | Shared Three.js renderer, glTF loader, separate component scenes, local pose endpoints, anchor projection. |
| `src/theme.css` | Shared Gear and Modding rules. Fonts live in the standalone file. |
| `src/LICENSE.txt`, `LICENSE-THREE.txt`, `OFL.txt` | Original project, Three.js and font notices. The project-supplied models retain their existing terms. |

In Bevy, let the inventory own instance identity, slot relationships, poses, tools, reach, rotation, occupied cells and derived carried weight. Feed the item menu and the inspector from the same action query. Use the same pure validation for hover previews and authoritative edits. Recheck both containers and all affected item revisions before commit. Commit the tree and placement changes together or leave the session unchanged. Rebuild thumbnails when the assembly or a pose changes. A preview must never emit an inventory event. Dismiss stale menus and the window on loss of reach.

Use one preview camera and the actual project models. Start from the item's saved pose. Project each visible slot from the corresponding node, then transform into the view's local rectangle. The example uses hand-placed anchors for illustration. Prefer the authored socket transforms in the game. Keep synthetic performance values and demo hotkeys out of production. No gameplay bindings or repository files are changed by this package.

### Changes from the initial brief

- The revised Gen 3 tree supersedes the early sample. The default includes the PWS device and stock. A second Triad in the pockets keeps the preview exercise possible. Removing the upper leaves the grip, magazine and stock assembly with the lower.
- The 16 in barrel and long handguard are lengthened stand-ins for the compatibility and size examples. All 14 final definitions use their own supplied geometry. The embedded files retain the mesh buffers and clip tracks. Base colour maps are reduced to at most 768 px, normal and material maps to 384 px, encoded as WebP. Use the full source files for shipping.
- Four buttons switch to delivered clip endpoints without automatic playback. Grid images and the fallback layer the corresponding transparent component renders. These orthographic layers can differ in occlusion from the live 3D view.
- The floating slots now use all 978 × 652 px of the live view. Fixed controls remain in the static fallback.
- This is an offline design reference. Network authority, world distance, ballistics and persistence are outside this demo. The separate HUD study uses screenshots and its own interactive comparison.

## Rebuild and checks

The HTML alone runs offline. Keep it as the embedded asset store. Missing binary blocks cannot be rebuilt from the JavaScript alone. Use Node 20 or later for development. From this directory, `node Rebuild.cjs` replaces the readable runtime and CSS in the HTML. For viewer edits install `three@0.170.0` and `esbuild@0.25.12`, then run `node Rebuild.cjs --viewer`. If you change geometry, materials or poses, regenerate the pre-rendered thumbnail layers with the included baking tool.

- `node Check.cjs` verifies the original 800-operation inventory regression and the assembly rules, including ownership and mass conservation, nested removals, failed edits and rotated footprints.
- Install Playwright with Chromium for browser tests. Set `CHROMIUM_PATH` to an existing Chromium executable if needed. The browser tests load the page from disk. They do not use a server.
- `node DragCheck.cjs` exercises the previous Gear B inventory fixture, including multi-selection, four-way rotation, both bags, Ground, Stash and scaled input.
- `node BrowserCheck.cjs` drives the new fixture with mouse and keyboard at both resolutions, checks the model, interaction states and visibility, and forces a separate static fallback run. It also simulates a reach change and checks for script errors and network requests.
- `node BrowserCheck.cjs --capture` refreshes the full-size reference images. `node Bake.cjs` refreshes the component passes from the current embedded meshes. Reopen the HTML after rebuilding.

### Reference captures

The same 24 PNGs appear under [1920 × 1080](previews/1920x1080/) and [1280 × 720](previews/1280x720/). These are browser captures, with no in-engine rendering implied.

| Frames | State |
|---|---|
| 01–04 | Item menu, complete side view, three-quarter rotation and slot hover |
| 05–06 | Triad hover comparison and committed result |
| 07–10 | Missing tool, compatibility requirement, upper removed, space refusal |
| 11a–11b | Five-column and six-column Gear footprints |
| 12a–12b | Keyboard focus and keyboard list selection |
| 13–15 | Folded, extended with both sights raised, all options installed |
| 16–18 | Mounted part inspector, rifle inspector, static fallback |
| 19–22 | Open list on a rotated model, end-on, opposite side and steep angle |
