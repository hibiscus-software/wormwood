# Wormwood · Interaction and vehicle HUD

**Review baseline** · [Current V3 specification](../../WORMWOOD_UI_V3.md) · [Integration notes](../HANDOFF.md)

The agreed default centres the prompt under the reticle. Keep one shared location for actions, work in progress and results. Leave the world visible at the actual aim point.

[Interactive comparison](Wormwood_HUD_Review.html) · [Reference sheet](Wormwood_HUD_Review.jpg) · [Reviewed source, cff3c65](https://github.com/hibiscus-software/wormwood/tree/cff3c65797c69ad2ae241711d49cec6fb1435141)

The source review uses the December 23 main branch snapshot and [WORMWOOD_UI_V3.md](https://github.com/hibiscus-software/wormwood/blob/cff3c65797c69ad2ae241711d49cec6fb1435141/docs/ui/WORMWOOD_UI_V3.md). The two original captures show the door selector and the hood checklist. The comparison uses a cleaned version of the door image and patches over the existing text in the hood capture. Driving and shifting use a V3 landscape to demonstrate layout. No illustrated frame is a new capture from a running Bevy build.

## What to change first

| Priority | Finding | Action |
|---|---|---|
| 1 | Single actions start at +17, +14, multi-action lists at +30, +24. Only the second offset scales with the HUD. The use ring already occupies the space under the dot. | Replace the offsets in V3 section 4 with one centred anchor. Reserve that space for one state at a time. |
| 1 | A timed refusal can keep the dot and keycap on screen when the player no longer has an offer. | Compute the mark from a live actionable target. Let the brief reason stand alone without a keycap. |
| 1 | A requested gear can replace the actual gear when the two disagree. A dim number is the only distinction. | Keep actual gear large and bright. Add a small amber request only while it differs. |
| 2 | The door's other action looks disabled. The selector hardcodes 45% alpha even in high contrast. | Separate available actions from unavailable ones. Keep all usable verbs legible. |
| 2 | The hood capture uses one long list and a different left margin. | Align under weather, group by system, keep faults and levels visible, expand for fitted parts. |
| 2 | Show HUD hides the driving strip while the held shifter bypasses that toggle. V3 section 2 promises a blank screen. | Resolve the policy explicitly in Interface and the guide. |
| 3 | The driving strip can move as speed or the lights label changes. BRAKE is fed from the parking brake. | Give each field a stable width and call the indicator HANDBRAKE. |

## Interaction layout

The dot stays at the projected view centre. Centre the **whole key-and-text group**, including its keycap and padding. Anchoring only the verb produces a visible lean. Use a full-width flex parent with centred children. Avoid measuring and re-centring the text on the following frame.

| Element | Proposed dimensions in logical pixels at 100% |
|---|---|
| Anchor | Centre X, centre Y + 24 to the top edge. At 1920 × 1080 this is (960, 564). |
| Single offer | 22 high keycap, min width 22, 8 gap, 16 SemiBold sentence case. Allow key names to widen the cap. No enclosing list. |
| Multiple offers | 132 minimum width, 4 vertical padding, 26 row height, 1 edge. Use a shared key column as wide as the binding. Keep rows left-aligned inside the centred group. |
| Selection | Keycap follows the wheel selection, plus a 2 px #C9A24A left stroke. Available alternatives use #D4D2C8, selected text #F2F0E8. No arrows. |
| Background | Use #08090A at 0.66 opacity behind choices over busy scenes. Use a 1 px #8E9699 hairline. Reserve menu gold for menus. |
| Progress | Keep the existing 24 marks, radius 11, each 2 × 2. Place the centre 36 below aim, then the action label 56 below aim. |
| Result | One short line in the same region for up to two seconds. Dismiss sooner when the target changes or a new action is available. |

**Settings → Interface → Interaction placement** offers Below (default), Above and Offset (legacy). Offset preserves the two original offer offsets and uses Below for progress and results. Above aligns the bottom edge 24 above aim. Keep list order and place the ring closest to aim in both orientations. Keep one placement across target changes. Do not auto-flip each time the number of offers changes. Limit the list to the current five visible rows. Reserve the widest key and label in the active offer set so scrolling keeps the panel steady.

Use Roboto Condensed, a small dark shadow and the existing HUD opacity. At small sizes test 12 physical pixels minimum for secondary labels and 14 for ordinary actions. Apply both the UI scale and HUD scale only once, then enforce legibility floors. The 720p screenshot study shows the proposed sizes at a readable scale.

### Resolve overlaps before drawing

1. Suppress everything during fullscreen menus, loading and pause. Respect Show HUD, independent mark style and Interaction prompts.
2. While an item or vehicle job is active, show progress and its short action label. Hide new action offers, and give the wheel back when choices disappear. Clear obsolete result text before writing a new job label.
3. While a refusal is relevant, show its sentence-case reason with no key. Revoke stale interactive prompts immediately on lost sight or range.
4. Otherwise show the valid single action or list. If no offer is pending, a recent result may occupy the same location. Never delay a fresh action to finish a toast.
5. Keep the contextual 2 px dot with its 1 px dark edge. Preserve Off, Dot, Cross and Both. A valid target can still display a mark when prompts are disabled. A result alone cannot display one.

The current code already resolves bindings, hides the single prompt while the selector is present, and supports the wheel. Retain those behaviours. The screenshot's two options are both actionable, so reserve low alpha for unavailable or inactive state. Use `Close hood` as one readable phrase. Preserve the object's actual display name for unique items and proper nouns.

## Vehicle checks

The hood panel is assessed from the supplied capture. I could verify part state and work logic in the reviewed revision but could not locate that exact 11-row player-facing widget there. Its implementation path remains unverified. The F10 developer panel is a separate surface.

Use the same left inset as weather. Set the top relative to the actual bottom of that panel, leaving 48 px at this reference scale and a minimum 16 px in a tight safe area. Start at 254 px wide. Use small uppercase headings, 14 px sentence-case labels, right-aligned values and 22 px rows. In the comparison **Engine** shows the missing battery, radiator and spark plugs. **Fluids** keeps the oil and two tank levels distinct. **Wheels** lists front left and rear right as missing. Show Missing in #E4785B with a word as well as colour. A fitted spare must not imply that a missing road wheel is installed.

Default to **Contextual** while inspecting the relevant vehicle. Hold the existing Check HUD binding (F1) for all 11 entries, including fitted wheels and spare. Keep F1 tap timing consistent with V3. Support Full while inspecting and Off. Never let F1 override Off. Keep the list out of ordinary driving. If there are no faults, collapse empty groups and keep levels available during an explicit check.

### Driving strip and shifter

Keep the outside-camera strip at bottom centre, 64 up. Keep the cockpit dashboard primary. Retain the existing Driving readout setting, driver-only checks and the strip's suppression while the gate is open. Reserve a speed column for three digits, one gear column, then fixed widths for lights, handbrake, 4WD and low range. Leave inactive indicators dim. Check changing 99 to 100 and LIGHTS to MAIN without moving adjacent fields.

Keep the gate in its current lower-right position, 16 from the reserved weapon area with its bottom aligned to it. Do not let it hop sideways when the contextual weapon readout fades. Preserve vehicle-specific geometry. The UAZ gate has reverse at upper left, first and second in the centre and third and fourth on the right. Keep the square knob, 8 × 120 RPM bar, limit tick and bound axle and range keys. Use the engaged gear as the 34 px numeral. If the lever requests third from neutral but the shift fails, keep N bright and show REQ 3 in amber. Show a specific short reason when the drivetrain supplies one. Never guess why a shift failed.

Treat the held shifter as a deliberate control exception only if selected. Use **Shifter with HUD off**, default off for V3 consistency. With that enabled, show only the held control while driving. Always hide both surfaces during pause, Gear and loading. This changes the current default exception, so update the guide and tests together.

## Code review map

All paths refer to the pinned commit linked above.

| Files and lines | Evidence and suggested change |
|---|---|
| `src/ui/hud/aim.rs` 33–39, 91–169, 198–235 | Mark sizing, fixed prompt offset and prompt rendering. Use one shared centred parent for offers. |
| `src/ui/hud/selector.rs` 33–39, 91–154, 177–210 | Separate scaled offset, five rows, hardcoded dim colour. Reserve the same binding width on every row and use a legible available state. |
| `src/ui/hud/feed.rs` 77–129, 133–189 and `visibility.rs` 196–201, 336–344 | The prompt can represent a refusal. The dot depends on prompt presence and the use group is separate. Split live target from message, then arbitrate once. |
| `src/ui/hud/body.rs` 25–33, 91–180 and `src/player/vitals/using.rs` 263–300 | Ring and result. A timed use feeds progress. Supply a player-facing active label through the same resource. |
| `src/ui/hud/drive.rs` 146–201, 331–378, 420–429, 498–541 | Anchors, variable-width strip, all-caps refusal, pending gear and handbrake label. |
| `src/ui/hud/feed.rs` 306–375 and `visibility.rs` 210–212 | Shifter and readout have different visibility paths. `src/core/settings.rs` 258–272 and 384–404 contain defaults. |
| `assets/data/vehicles/uaz469.ron` 1131–1140 | Actual UAZ lever positions. Keep their data-driven shape. |

## Acceptance checks for the game

- Try one, two and six offers. Scroll the full list. Rebind F to a longer key. Verify that neither the marker nor the group centre drifts.
- Begin, finish and interrupt item use, then look away during a refusal. Ensure there is one message and no stale key or dot.
- Test the same vehicle with the hood open and shut, in first and third person, with both an accepted shift and a refused one.
- Test HUD off, prompts off, high contrast, 80%, 100% and 130% HUD scale over grass and bright sky at 720p, 1080p and ultrawide. Check pause, Gear, loading and focus loss.
- The enclosed comparison is a browser study. These engine checks remain to be run in Wormwood.

