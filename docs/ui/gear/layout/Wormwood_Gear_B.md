# Wormwood · Gear B

[Open the offline preview](Wormwood_Gear_B.html) in a desktop browser. It starts with the field kit. Press **X** once to try the largest kit. Scroll over the vest or backpack to see the lower compartments. Press **R** to remove all three containers. Pockets and special slots stay in place.

![Field kit with empty compartments and continuous Ground grid](Wormwood_Gear_B_Ground_Grids.png)

## Layout rules

- An equipped item's definition supplies its storage shape. An empty mount supplies zero cells. Use a separate identity for each compartment so an item can span connected cells but cannot straddle two compartments.
- Pockets are fixed. Each of the two 2 × 1 pockets accepts two single-cell objects or one horizontal two-cell object. Leave 12 px between the pockets. Keep three individual special slots alongside them.
- Ground has one continuous 8-column grid. Stash uses the same connected layout in the hideout. The examples use 18 and 36 rows respectively, with 12 visible. Retain each scroll position separately. In the game, filter Ground by proximity and reach. Use the hideout state to determine Stash access.
- Draw one dark perimeter per compartment. Share a single lighter 1 px line between adjacent cells. Use 8 px of open space between separate compartments on the same container. Keep all item surfaces clear of placeholder icons, including the special slots.
- Let the rig and belt share available vertical space. The pack occupies the second column. Only overflowing grids get scrollbars. Keep each mount and its title visible while scrolling. Reset the changed item's offset and clamp other offsets to their new bounds.
- Keep Equipment, Pockets, Special slots, Quick Use and the footer fixed while scrolling. Reserve the footer for controls that work in the current view.

## Preview controls

| Input | Action |
|---|---|
| Tab / Esc | Toggle Gear / close Gear |
| Mount arrows | Cycle that mount through sample items and unequipped. Clicking its empty square advances one step. |
| X / R | Cycle sample kits / remove all three containers |
| H | Switch between Ground and Stash |
| Mouse wheel / drag thumb | Scroll only the grid under the pointer |
| Page Up / Page Down | Page through the grid under the pointer, defaulting to the external grid |

The arrows, kit presets and H are for comparing layouts. In Bevy, selecting an item for a mount should update the grid from the item definition. Store contents by item instance and compartment. Check footprint and occupancy inside one compartment before committing a move. When removing a container, retain its contents on that item.

## Example capacity and views

| View | Rig | Belt | Backpack | Total including 4 pocket and 3 special cells |
|---|---:|---:|---:|---:|
| [Unequipped](Wormwood_Gear_B_Blank.png) · [Hideout](Wormwood_Gear_B_Empty_Stash.png) | 0 | 0 | 0 | 7 |
| [Light](Wormwood_Gear_B_Light.png) | 8 | 4 | 20 | 39 |
| [Field](Wormwood_Gear_B_Ground_Grids.png) · [Hideout](Wormwood_Gear_B_Stash.png) | 18 | 6 | 48 | 79 |
| [Large](Wormwood_Gear_B_Large.png) · [Scrolled](Wormwood_Gear_B_Large_Scrolled.png) | 28 | 18 | 144 | 197 |
| [Mixed](Wormwood_Gear_B_Mixed.png) | 8 | 6 | 144 | 165 |

The large kit is a scrolling stress test. All names, capacities, times, weight and status values are illustrative. These examples contain no loot, transfers or persistent game state. Each context uses the same Wormwood field capture. Closing Gear reveals the V3 circular HUD. Other navigation tabs are static.

## Measurements and source

Use a uniform scale from the 1920 × 1080 reference canvas. Standard equipment surfaces measure 132 × 132 px, excluding the label strip. The long weapons, armband and dogtag retain their rectangular outlines. Container mounts are 96 × 96 px. Carried grids use square cells up to 46 px wide, sized once per container to fit the widest band. Pocket and special cells are 52 × 52 px. External cells measure 66 × 66 px and Quick Use cells measure 65 × 65 px. Footer keycaps measure 34 × 22 px and share a baseline at y = 1002.

Edit [storage.js](Source/storage.js) to change the samples. Each band holds independent rectangles. Each pair lists columns followed by rows. For example, `[[[2,1],[2,1]]]` gives two connected pairs with a gap between them. Layout and input are in [gear.js](Source/gear.js) and [control.js](Source/control.js).

Run `node Rebuild.cjs` from the extracted directory to refresh the embedded scripts in the HTML. The PNGs are reference renders. Run `node Check.cjs` with the supplied examples to repeat the scripted checks. The checks use simulated browser events and cover 128 equipment and location combinations at two scroll positions, plus scrolling, controls and an oversized test belt. The Bevy runtime is outside this preview.

The HTML contains the game capture, fonts, and map assets. See the [font licence](Source/OFL.txt) and [project licence](Source/LICENSE.txt).
