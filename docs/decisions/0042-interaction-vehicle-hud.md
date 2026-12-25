# 0042 — Interaction placement and vehicle HUD (handoff U1)

(Numbered 0032 until handoff 12a; `0032-rifle-pilot.md` had the number
first.)

The interaction prompt sits centred under the aim point, and that space
has one owner at a time: work in progress, a refusal, a live offer or a
result. V6's list under the hood is the grouped vehicle condition panel
under the weather block. The driving strip has fixed fields, the shifter
shows the engaged gear and the asked-for gear apart, and Settings →
Interface has three more controls. The specification is
`docs/ui/WORMWOOD_UI_V3.md` (replaced by the U1 pack, with
`docs/ui/v3/` and `docs/ui/gear/modding/`, which is W2's); its numbers
are not repeated here. Nothing is pushed: Cody reviews first. Films and
stills are in `docs/screenshots/32/`, written and run by
`tools/ui/u1_films.py`.

## Settings

`InterfaceSettings` has `interaction_placement` (Below, Above, Offset),
`vehicle_condition` (Contextual, Full, Off) and `shifter_with_hud_off`,
defaulting to Below, Contextual and off; the struct is `serde(default)`,
so a settings file without them loads with those and everything else as
it was (`a_file_without_the_u1_fields_takes_their_defaults`). The
Interface tab has them in the order of the guide's picture: Visibility
is Weather and clock, Compass, Minimap, Weapon, Show HUD, Vehicle
condition, Driving readout, Shifter with HUD off; Display is HUD scale,
HUD opacity, Exact bearing, Interaction prompts, Interaction placement,
Crosshair, High contrast icons. The panel is 556 px high on that tab and
535 px on the others. Reset tab stages the defaults.

## One anchor

`HudAnchor` is one node the size of the view, built with the HUD. The
mark's pieces, the offers, the selector, the ring and the one line of
text are its children, each in a container that is centred by the first
layout pass (`ui/hud/aim.rs`); nothing is measured and then moved. The
placement is part of `HudLayout`, so Apply builds the group again for
the new place, like a new HUD scale; it never changes with the target.
Below hangs the group from 24 px under the centre and Above stands it
24 px over the centre, growing up, with the rows in the same order.
Offset puts a single offer and the list where 0029 had them and leaves
the ring, a refusal and a result centred below. UI scale is the window's
and HUD scale is the layout's, once each.

## One owner

`feed.rs` gathers what there is to say, once a frame, and `aim::owner`
picks one before anything is laid out: work, then a refusal, then a
live offer, then a result. `HudAim` carries that owner and, apart from
it, whether the look rests on something that can be used. The mark is
drawn from that alone: a refusal, a result or the ring never draws it,
it is hidden while something is being done, and it shows with
Interaction prompts off.

- **Work** is the ring (24 marks on an 11 px radius) with one label,
  from `Interact::work` (parts, jack, pouring, siphoning) or from an
  item in use ("Using IPP-1"). The stamina bar stays in
  `body.rs`; the use ring that was there is gone.
- **A refusal** is its reason, without a keycap. It ends after 1.5 s,
  when the look comes to rest on another thing, on a pause and when the
  window loses the focus. While it stands, the selector does not have
  the wheel.
- **An offer** is the single action or the list.
- **A result** ("Battery fitted", "Jack raised", "Stopped", "IPP-1 used",
  "Cancelled") is said for 2 s if nothing else has
  the space, and goes with a new job, a new target, a pause or a lost
  focus. Because an offer comes first, the result of work on a part is
  only seen once the look has left the part: the part's next offer
  ("Remove battery") is there the moment the work ends.

A refusal and a result are said whatever Interaction prompts is set to,
as the ring is: they are answers to something the player did. Show HUD
off hides them all.

"Loses the focus" is the frame it is lost, not every frame without it:
a film's window never has the focus, and with the first reading nothing
refused was ever seen in a film.

## The selector

`selector.rs` is now the lines and which five are seen; `aim.rs` draws
them. The panel is as wide as the widest line of the whole set (every
line is laid out, at no height, under the five that show) and every row
keeps the keycap's column, so the wheel moves the keycap and nothing
else. A line that cannot be done stays in the list, dim, with its
reason after it ("Fit battery · Needs a wrench set"); pressing F on it
refuses, as in V6. The wheel is the selector's while more than one line
shows and nothing is being done or refused; otherwise it is the view's
(`Interact::selecting`).

## Vehicle condition

`vehicle::parts::status::condition` makes the groups from the vehicle's
own definition: Engine is the battery, radiator and plug slots; Fluids
is the oil, the coolant and each tank against its capacity; Wheels is
every wheel slot and the spare by itself. Nothing names the UAZ. A
spare on its carrier is a row of its own and does nothing for an empty
hub. A level of nothing is a number ("0.0 / 39 L"); a missing part is
the word "Missing" in the warning colour.

- It shows where V6's list did: on foot, hood up, within 2.2 m of the
  radiator's filler. It is read-only and to one side: under the weather
  block, whose place is kept whether or not the block shows.
- Contextual is the faults and every level; a group with nothing to say
  is left out. F1 makes it the whole list for the tap's three seconds
  or the hold. Full is the whole list all the time. Off is nothing, F1
  included.
- The F10 panel is as it was.

Two things beyond the guide: the coolant's row is only there with a
radiator fitted (there is nowhere for it to be otherwise; the bare jeep
is the guide's eleven rows, a complete one has twelve), and a battery
too flat for the starter reads "Flat" in amber and counts as a fault.

## Driving strip and shifter

- The strip's speed, gear and four tell-tales have the guide's widths,
  so nothing moves between 99 and 100 km/h or between LIGHTS and MAIN.
  The parking brake's tell-tale reads HANDBRAKE. A tell-tale that is
  off is dim, not gone.
- The shifter always shows the gear that is in, large. While another is
  asked for, "REQ 3" stands beside it in amber and goes when the gear
  goes in or the lever is let go. A gear the gate stops the knob short
  of is asked for too (`Cab::stopped`, new): first at speed reads N,
  "REQ 1" and, above the gate, the drivetrain's own "Too fast: no
  synchromesh". That line is only what the drivetrain says, and the
  gate's goes once the knob is no longer held against it. The gate is
  still built from the vehicle's data and the panel is 326 px wide
  whatever it says.
- Strip and shifter are never both there. Show HUD off hides both;
  Shifter with HUD off lets the held shifter through and nothing else.

Third from neutral is not refused by this drivetrain: standing, the
clutch helper holds the clutch down and any gear goes in, and on the
move third's synchromesh takes it (N with "REQ 3" for a moment, then 3).
What the box does refuse is first and reverse on the move, so the film
refuses first from neutral at about 35 km/h and shows third going in
beside it.

## Where the guide overrode an earlier record

| Record | It said | Now |
| --- | --- | --- |
| 0029, the selector | top left corner 30 px right of and 24 px below the aim point | centred, 24 px below (or above); the old place is the Offset choice |
| 0029, the selector | other lines `BONE` at 45 %, no keycap column | other lines fully legible, the keycap's column kept on every row |
| 0029 and 0022, the prompt | a single action 17 px right of and 14 px below the aim point | centred below; Offset keeps the old place |
| 0029 | a refusal shows in the prompt's place | a refusal is an owner of its own, centred, and cannot keep an offer or the mark alive |
| 0030 | the crosshair shows when there is something to use (it followed the prompt) | from a live target only; hidden during work; shows with prompts off |
| 0030 | the strip's tell-tale read BRAKE and the strip was as wide as its text | HANDBRAKE, fixed fields |
| 0030 and 0031 | the shifter's large figure was the lever's gear while it was on its way | the large figure is the gear that is in; the request is the small amber one |
| 0030 | the held shifter showed with Show HUD off | hidden, unless Shifter with HUD off |
| 0031, "The list under the hood" | one list at the left of the screen | the grouped panel under the weather block, with a setting |
| 0031, "After the handoff" | the readout shows from the driver's eyes as well | from the view round the vehicle only; from the eyes the dashboard has it |
| 0022 | the use ring 34 px and its label 54 px below the aim point, drawn by the body group | 36 px and 56 px, drawn by the aim group |
| 0022 and 0025 | the settings panel is 900 × 535 | 900 × 556 on Interface |

The readout deserves a word: showing it from the eyes was
Cody's own request after V6, and the guide takes it back. If that was
not meant, it is one condition in `feed.rs::drive`.

**After the handoff (Cody, 2026-12-24):** it was not meant. The readout
shows from the driver's eyes again, as well as from outside.

## Not in the guide, and left as it was

- Discord status has no place in the guide's Interface picture. It is
  kept, at the foot of the Display column.
- The keycap's letter is 13 px (the guide gives the keycap's size, not
  its type).
- F1 and Shift+F1 are as they were in the code.

## Checks

`cargo test`: 495 pass (0031 had 476). The new ones cover the owner's
order, that keycap, ring and result never meet, that what is said never
draws the mark, the settings file without the new fields, the Interface
tab's rows and reset, the condition panel's groups, the strip's fixed
fields and the shifter under Show HUD.

The films (`python tools/ui/u1_films.py`, one run of the game at a
time) and what they show:

| Film | What |
| --- | --- |
| `u1_door` | the selector on the driver's door, every line by the wheel, the door opened, the target lost |
| `u1_prompt` | one thing to take; a dressing used to its result; used with nothing to treat (refused); used and given up for a sprint (Cancelled) |
| `u1_hood` | a bare jeep with the hood up: the short list, F1 tapped and held, the look taken away; a battery refused without its tools, fitted with them, its result |
| `u1_worn` | a jeep with its spare, no front left wheel, no coolant, a dry tank and a flat battery |
| `u1_shift` | the shifter held, first and second engaged; on the move in neutral, first refused and third taken, from outside and from the eyes; the strip's tell-tales |
| `u1_strip` | through 100 km/h from outside, lights dipped and on main beam |
| `u1_sky` | the examples (`WORMWOOD_HUD_EXAMPLE`) over the grass and against the sky |
| `menu` (a still) | Settings, Interface |

Stills are named `<still>_<size>[_<setting>].png`, and those of the
examples `u1_sky_<example>_<size>[_<setting>]_<grass|sky>.png`. Sizes:
`1080`, `720` and `wide` (1720 × 720, an ultrawide shape that fits a
1080p monitor). Settings: `s80` and `s130` (HUD scale; the others are at
100% whatever the settings file has), `contrast`, `above`, `offset`,
`full` and `off` (the condition panel), `hudoff`, `gate` (Show HUD off,
with the shifter let through), `noprompts`, `longkey` (the interact key
named BACKSPACE), `rain`, `night`. Every film is kept whole at 1080p; a
run with a setting leaves only the stills the setting changes.

What the handoff asked to be checked, and what was found:

- **A settings file without the new fields** loads as Below, Contextual
  and off (the unit test).
- **The mark and the group's centre with a long key name and while
  scrolling.** In `u1_sky_offer_1080_grass` and its `longkey` twin the
  mark is the same four pixels at the centre of the picture and the
  keycap with its text spans 904 to 1014 and 875 to 1043: both centred
  on 959. The list's panel is centred the same with F and with
  BACKSPACE, and the mark does not move as the highlight goes down six
  lines (`grass`, `grass_scrolled`, `grass_last`).
- **No frame with two of keycap, ring and result**: by construction
  (one `Owner`, one of its parts displayed) and by test
  (`keycap_ring_and_result_never_meet`); none in the films.
- **The strip between 99 and 100 km/h and between LIGHTS and MAIN.** In
  `u1_strip` the unit starts at the same pixel, and so does the gear and
  each tell-tale, in every frame from 97 km/h through 99, 100 and 101;
  MAIN stands centred in LIGHTS's field. The jeep tops out at about
  100 km/h and the pad is not long enough to hold it there, so the film
  takes the reading past 100 by running off the pad's far end: the
  speeds over 101 in it are a fall, not driving.
- **Lost target**: the offer and the mark go with it (`u1_door_lost`,
  `u1_offer_lost`). The picture as the look swings away can show the
  old offer for one more frame.
- **Both master-off states**: with Show HUD off nothing shows, the held
  shifter included (`_hudoff`); with Shifter with HUD off, the shifter
  alone (`_gate`).

## Not done

- 1440p and 4K: the monitors here are 1080p. The layout is in logical
  pixels under the window's UI scale, as at 720p and 1080p.
- The guide's acceptance lines on the compass, the minimap, the weapon
  panel, pause and the settings buttons were not gone through again:
  that code is as 0022 and 0025 left it, and their tests pass.
- Passengers were not filmed. The strip and the shifter are fed for
  whoever is at the wheel and nobody else, as before.
- Loss of focus and pause are covered by the code reading them, not by
  a film: a film's window never has the focus.
- The Modding section of the guide is W2's.
- No new sounds, bindings or saved state, as the handoff says.
