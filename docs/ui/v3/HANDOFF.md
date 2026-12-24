# Wormwood · V3 repository handoff

The archive opens at `docs/`. Merge it at the root of the Wormwood checkout, keeping the existing directory layout. The updated [V3 guide](../WORMWOOD_UI_V3.md) is the design reference. Review the resulting diff before committing. All three browser previews run locally. The package changes documentation and prototypes only. Runtime settings, persistence and Bevy integration still require engine work.

## Start here

| File | What to try |
|---|---|
| [Gameplay and settings](preview/index.html) | Press 3, then Esc → Settings → Interface. Change Interaction placement and Apply. Press Esc twice. Verify your choice on 4, 5 and 6 as well. |
| [Original versus proposed HUD](interaction/Wormwood_HUD_Review.html) | Choose Door or Hood, then switch between Original, Below, Above and Offset. Use the wheel on the door. Tap or hold F1 on the hood. |
| [Source review](interaction/Wormwood_HUD_Review.md) | Read the file and line references for the reviewed snapshot and the capture-only caveat for the condition panel. |
| [Gear B Modding](../gear/modding/Wormwood_Gear_Modding.html) | Right-click the BRN-180 on Ground and choose Modding. Drag to turn, scroll to zoom, hover a cell and press 0 to reset. |
| [Modding source and specifications](../gear/modding/README.md) | See the slot graph, geometry, attachment rules, sample assets and the 24 reference states at each of two resolutions. |

When opening the main HUD preview, keep its scripts, CSS and `data/` folder together. The comparison and Modding pages are each self-contained. Download the HTML to open it in a desktop browser. A repository web viewer ordinarily shows source. A WebGL 2 context is required for live rifle rotation. With WebGL unavailable, the Gear fallback keeps assembly changes and inventory transfers usable.

## What changes in this merge

- `docs/ui/WORMWOOD_UI_V3.md` incorporates the interaction, item-use, vehicle and floating-slot rules. The original navigation, minimap, weapon, pause and settings sections remain.
- `docs/ui/v3/preview/` updates the existing demo in place. It preserves the original gameplay scenes, adds the placement and vehicle settings, and supplies examples on keys 4 through 9. These extra keys are preview controls. No additional gameplay bindings are implied.
- `docs/ui/v3/img/` updates the interaction and Interface images and adds six interaction and vehicle references. Original V3 data and the other reference images are included so a clean extraction works offline.
- `docs/ui/v3/interaction/` holds the comparison and its original source-review notes. The guide records the current decision. The review describes code examined at [cff3c65](https://github.com/hibiscus-software/wormwood/tree/cff3c65797c69ad2ae241711d49cec6fb1435141).
- `docs/ui/gear/modding/` is self-contained. It leaves `gear/layout/` and `gear/drag-drop/` untouched. The local `.gitattributes` applies Git LFS to the new embedded model preview alone. The repository already tracks UI images with Git LFS. Keep the folder's hidden attribute file with the preview when merging. Other Gear prototypes and the root Git configuration are unchanged.

## Engine implementation order

1. Add a defaulted `InteractionPlacement` preference with Below, Above and Offset. Add a defaulted vehicle-condition preference and an explicit master-off shifter exception, initially disabled. Preserve existing saved settings. Stage and commit through the existing settings model.
2. Resolve a live target separately from active work and transient text. Use the active camera viewport, final binding label and shared placement. Test target loss, scrolling, high contrast, long localisations, a refused action and use interruption.
3. Feed faults and fluid levels from vehicle data. The condition panel in the screenshot is a layout reference. Confirm its actual ownership in the target branch. Keep the debug panel separate.
4. Preserve engaged gear, requested gear and refusal as distinct values. Keep the external strip and shifter mutually exclusive. Verify HUD-off, pause and focus-loss behaviour.
5. Project the live assembly after world transforms settle. Apply overlap resolution only to the floating controls. Validate each change against current ownership and space at commit. Keep preview-only geometry and sample stats out of game data.

## Verification

Run `node PreviewCheck.cjs` from this folder with Playwright and Chromium available. Set `CHROMIUM_PATH` if using an existing Chromium executable. The optional `--capture` flag refreshes the eight updated HUD images. The comparison uses its own prepared backgrounds. Its raw originals remain available via Original.

The HUD check covers centred alignment in a 16:9 and ultrawide viewport, switching placement through Settings, checking a vehicle, cycling the action selector, single-owner progress, shifting and the master toggle. The [Gear checks](../gear/modding/README.md#rebuild-and-checks) cover rotated projection, end-on and opposite-side views, steep angles, zoom limits, assembly changes, ownership, refused moves, drag and drop and no-WebGL fallback. Browser results do not substitute for the engine acceptance checklist in the guide.

