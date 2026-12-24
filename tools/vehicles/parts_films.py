#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes the film scripts of handoff V6 (carry and parts) and of the
hull's first revision, and makes the films and stills in
`docs/screenshots/31/`.

    python tools/vehicles/parts_films.py [film names ...] [--exe <game>]
        [--blender <blender>] [--logs <folder>] [--frames] [--scripts-only]
        [--quality <tier>] [--size <width>x<height>]

The scripts go to `tools/film/scripts/<name>.film`; `tools/film/film.py`
films them, one run of the game at a time, as `drive_films.py` does (this
uses its script writer and its runner).

`r1_*` are the revised hull: the lamp lenses lit and dark from in front
and from behind, each side's indicators alone, the wipers through their
new sweep from the seat and from outside, and the dampers' two halves
over the one-wheel bump.
"""

import os

import drive_films as base
from drive_films import JEEP, NIGHT, PAD, RAIN, Script

base.HEADER = base.HEADER.replace("drive_films", "parts_films")

OUT = os.path.join(base.ROOT, "docs", "screenshots", "31")

# Cameras fixed to the vehicle (its own frame: +X right, +Y up, -Z ahead).
NOSE = "cab 1.1 1.2 -4.2 0 0.9 -1.8"
TAIL = "cab -1.1 1.3 4.4 0 0.9 2.0"
SCREEN = "cab 0 1.75 -2.3 0 1.45 -0.7"
FRONT_DAMPER = "cab -1.9 0.45 -1.9 -0.42 0.52 -1.02"
REAR_DAMPER = "cab -1.9 0.45 0.3 -0.42 0.52 1.04"


def flashes(script, name, seconds=1.4, every=0.25):
    """Stills through two flashes, so that one of them has the lamps lit."""
    for at in range(int(seconds / every)):
        script.still(f"{name}_{at + 1}").wait(every - 0.2)
    return script


def lamps(camera, where):
    """Out, dipped, main beam, the brake, each indicator and the hazards."""
    script = Script("seat driver", PAD, camera)
    script.wait(1.5).still(f"r1_lamps_{where}_out").do("tap ignition", 1.5)
    script.do("tap lights", 2.5).still(f"r1_lamps_{where}_dim")
    script.do("tap lights", 2.5).still(f"r1_lamps_{where}_bright")
    script.do("keys 0 0 1", 1.5).still(f"r1_lamps_{where}_brake").do("keys 0 0", 0.5)
    script.do("tap lights", 1.5)
    script.do("tap left", 0.3)
    flashes(script, f"r1_lamps_{where}_left")
    script.do("tap left", 0.5).do("tap right", 0.3)
    flashes(script, f"r1_lamps_{where}_right")
    script.do("tap right", 0.5).do("use hazard", 0.3)
    flashes(script, f"r1_lamps_{where}_hazard")
    script.do("use hazard", 1.0)
    return script.end()


def wipers(camera=None):
    """The wipers parked, through a sweep and parked again."""
    where = "outside" if camera else "seat"
    script = Script("seat driver", *([camera] if camera else []))
    script.wait(2.0).still(f"r1_wipers_{where}_parked").do("tap ignition", 1.0)
    script.do("tap wipers", 0.2)
    # 45 sweeps a minute: one there and back is 1.33 s.
    for at in range(6):
        script.still(f"r1_wipers_{where}_{at + 1}").wait(0.03)
    script.wait(3.0).do("tap wipers", 3.0).still(f"r1_wipers_{where}_parked_again")
    return script.end()


def dampers(camera, where):
    """The one-wheel bump at 20 km/h, filmed at the damper."""
    script = Script(camera, "check bump 1")
    script.wait(1.0).still(f"r1_dampers_{where}_rest")
    script.do("end_checked 1.5")
    # The check ends the film; this is only the script's last line.
    script.at = 80.0
    return script.do("end")


# V6: carry and parts. The jeep is parked at 6, -6 facing north; places
# are in its own frame (+X its right, +Z behind it).
BARE = {"WORMWOOD_VEHICLES": "uaz469:weathered:6,-6,0:-:bare"}
# The player starts with nothing: a pack for the tools to go in.
PACK = "gear give GEAR_PACK_RD54"
# The kit's things by their ids.
KIT = {
    "wrench": "VEH_TOOL_WRENCH_SET", "lug": "VEH_TOOL_LUG_WRENCH", "jack": "VEH_TOOL_JACK",
    "hose": "VEH_TOOL_SIPHON_HOSE", "can": "VEH_FLUID_JERRYCAN", "oil": "VEH_FLUID_OIL_CAN",
    "battery": "VEH_PART_BATTERY_LIGHT", "radiator": "VEH_PART_RADIATOR_LIGHT",
    "plugs": "VEH_PART_PLUG_SPARK", "wheel": "VEH_PART_WHEEL_UAZ469",
}
# Where to stand for a part, and the node to aim at.
PLACES = {
    # The hood is hinged at the windshield: the engine is reached from
    # in front.
    "hood": ((-1.25, -1.3), "col_hood"),
    "battery": ((-1.3, -1.7), "socket_battery"),
    "radiator": ((0.3, -2.45), "socket_radiator"),
    "plugs": ((-0.3, -2.4), "socket_plug_2"),
    "oil": ((0.2, -2.4), "oil_filler_cap"),
    "wheel_fl": ((-1.75, -1.19), "wheel_fl"),
    # From a step back: close to, the fuel cap above the arch is what
    # the look down at the hub meets.
    "wheel_rr": ((2.4, 1.19), "wheel_rr"),
    "fuel_l": ((-1.75, 1.12), "socket_fuel_l"),
    "fuel_r": ((1.75, 1.12), "socket_fuel_r"),
}


def at(script, place, then=0.6):
    """Stands at a part and looks at it."""
    (x, z), node = PLACES[place]
    script.do(f"stand {x} {z}", 0.5).do(f"aim {node}", 0.3)
    return script.do(f"aim {node}", then)


def take(script, thing, line=0, then=1.6, start=(5.7, 0)):
    """Stands by the such thing lying nearest `start`, looks at it and
    presses F on the selector's line `line` (0 Pick up, 1 Carry)."""
    script.do(f"stand {start[0]} {start[1]}", 0.4).do(f"near {KIT[thing]}", 0.5)
    script.do(f"near {KIT[thing]}", 0.5)
    if line:
        script.do(f"wheel {-line}", 0.3)
    return script.do("interact", then)


def press(script, seconds=0.0, then=0.6):
    """F: a tap, or held for `seconds`."""
    if seconds:
        return script.do(f"hold_interact {seconds}", seconds + then)
    return script.do("interact", then)


def carry():
    """Each thing carried in both hands taken up, walked and put down;
    sprint, jump and a second carry refused."""
    script = Script("kit")
    script.wait(1.0)
    for thing in ("battery", "radiator", "wheel", "can", "jack"):
        script.do("stand 5.7 0", 0.4).do(f"near {KIT[thing]}", 0.5)
        script.do(f"near {KIT[thing]}", 0.5)
        script.still(f"v6_carry_{thing}_offer").do("wheel -1", 0.3).still(f"v6_carry_{thing}_line")
        script.do("interact", 1.6).still(f"v6_carry_{thing}_held")
        script.do("look 90 -20 0.4", 0.5).do("move 0 1", 3.0).still(f"v6_carry_{thing}_walk")
        script.do("sprint 1", 1.0).do("jump", 0.6).do("sprint 0", 0.2).do("move 0 0", 0.4)
        # A seat is refused with the hands full (the log says why).
        script.do("seat driver", 0.6)
        script.do("look 90 -75 0.3", 0.5).do("interact", 1.0).still(f"v6_carry_{thing}_down")
    return script.end()


def hood_work():
    """A first look: the hood, the list, a battery fitted with the tools
    to hand, and the list again."""
    script = Script("kit", "tools 1", PACK)
    script.wait(1.0)
    take(script, "wrench")
    at(script, "hood").still("v6_hood_offer")
    press(script, then=1.5)
    script.still("v6_hood_open_list")
    take(script, "battery", line=1)
    script.do("look 180 -50 0.2", 0.4).still("v6_battery_in_hands")
    at(script, "battery").still("v6_battery_offer")
    press(script, then=0.3).still("v6_battery_begun")
    script.wait(2.4).still("v6_battery_half")
    script.wait(4.0).still("v6_battery_fitted")
    at(script, "battery").still("v6_battery_remove_offer")
    return script.end()


def down(script):
    """Puts down what is carried: F with nothing under the aim point."""
    # A fresh spot each time: F on a thing lying there would take it.
    spot = getattr(script, "spots", 0)
    script.spots = spot + 1
    script.do(f"stand {-3.5 - 0.9 * (spot % 4)} {-4.0 - 0.9 * (spot // 4)}", 0.5)
    script.do("look 300 -60 0.3", 0.6)
    return script.do("interact", 0.9)


def work(script, place, seconds, name=None, line=0):
    """F on a part, on the selector's line `line`, and the wait for it."""
    at(script, place)
    if line:
        script.do(f"wheel {-line}", 0.3)
    if name:
        script.still(f"{name}_offer")
    script.do("interact", seconds * 0.5)
    if name:
        script.still(f"{name}_half")
    script.wait(seconds * 0.5 + 0.6)
    if name:
        script.still(f"{name}_done")
    return script


def pour(script, place, seconds, name, line=0):
    """F held on a filler with a can in the hands."""
    at(script, place)
    if line:
        script.do(f"wheel {-line}", 0.3)
    script.still(f"{name}_offer").do(f"hold_interact {seconds}", seconds * 0.5)
    script.still(f"{name}_half").wait(seconds * 0.5 + 0.8)
    return script.still(f"{name}_done")


def wheel(script, corner, name):
    """The jack under a corner, a wheel on its hub, the jack out."""
    take(script, "jack", line=1)
    work(script, corner, 3.0, f"{name}_jack", line=1)
    take(script, "wheel")
    work(script, corner, 14.0, f"{name}_fit")
    return work(script, corner, 3.0, f"{name}_lower", line=1)


def revival():
    """A bare jeep and the kit, then by hand: hood, battery, radiator,
    plugs, water, oil, two wheels, fuel, and away."""
    script = Script("kit", "tools 1", PACK)
    script.wait(1.0).still("v6_revival_bare")
    take(script, "wrench")
    take(script, "lug")
    at(script, "hood")
    press(script, then=1.6)
    at(script, "battery").still("v6_revival_list_1")
    take(script, "battery", line=1)
    work(script, "battery", 6.0, "v6_revival_battery")
    take(script, "radiator")
    work(script, "radiator", 12.0, "v6_revival_radiator")
    take(script, "plugs")
    work(script, "plugs", 8.0, "v6_revival_plugs")
    # The water can lies at the far end of the row.
    take(script, "can", line=1, start=(2.8, 3.0))
    pour(script, "radiator", 19.0, "v6_revival_water", line=1)
    down(script)
    take(script, "oil", line=1)
    pour(script, "oil", 26.0, "v6_revival_oil")
    down(script)
    at(script, "battery").still("v6_revival_list_2")
    at(script, "hood")
    press(script, then=1.6)
    wheel(script, "wheel_fl", "v6_revival_fl")
    down(script)
    wheel(script, "wheel_rr", "v6_revival_rr")
    down(script)
    take(script, "can", line=1, start=(1.9, 1.05))
    at(script, "fuel_l")
    press(script, then=1.6)
    pour(script, "fuel_l", 20.5, "v6_revival_fuel", line=1)
    down(script)
    at(script, "hood")
    press(script, then=1.6)
    at(script, "battery").still("v6_revival_list_3")
    at(script, "hood")
    press(script, then=1.6)
    script.do("seat driver", 1.0).do("look 0 -8 0.3", 0.6).start()
    # A tree stands seventeen metres ahead: round it to the right.
    script.shift("1", lift=False).go(2.0).go(2.0, right=0.6).still("v6_revival_away")
    script.shift("2").go(2.0, right=0.3).go(3.0).coast(1.0).still("v6_revival_gone")
    return script.end()


def refused(script, place, name, line=0):
    """F on a part that will not have it: the offer, and what it says."""
    at(script, place)
    if line:
        script.do(f"wheel {-line}", 0.3)
    script.still(f"v6_refuse_{name}_offer").do("interact", 0.4)
    return script.still(f"v6_refuse_{name}").wait(1.2)


def refusals():
    """Each thing that is refused, once: no tool, hands full, hood
    closed, handbrake off, wrong fluid, tank full, can empty."""
    script = Script("kit", "tools 1", PACK)
    script.wait(1.0)
    at(script, "hood")
    press(script, then=1.6)
    take(script, "battery", line=1)
    refused(script, "battery", "no_tool")
    # Hands full: the radiator lying in the row.
    script.do("stand 1.9 -0.35", 0.4).do(f"near {KIT['radiator']}", 0.5)
    script.do(f"near {KIT['radiator']}", 0.5).still("v6_refuse_hands_full_offer")
    script.do("interact", 0.4).still("v6_refuse_hands_full").wait(1.2)
    # Hood closed: the battery's place is not offered at all.
    at(script, "hood")
    press(script, then=1.6)
    at(script, "battery").still("v6_refuse_hood_closed")
    down(script)
    take(script, "lug")
    take(script, "jack", line=1)
    script.do("set handbrake 0", 0.4)
    refused(script, "wheel_fl", "handbrake", line=1)
    script.do("set handbrake 1", 0.4)
    down(script)
    # The water can lies at the far end of the row.
    take(script, "can", line=1, start=(2.8, 3.0))
    at(script, "fuel_l")
    press(script, then=1.6)
    refused(script, "fuel_l", "wrong_fluid", line=1)
    down(script)
    take(script, "can", line=1, start=(1.9, 1.05))
    script.do("fluid left 39", 0.3)
    refused(script, "fuel_l", "tank_full")
    script.do("fluid left 0", 0.3)
    down(script)
    script.do("give VEH_FLUID_JERRYCAN", 0.8)
    refused(script, "fuel_l", "can_empty")
    return script.end()


def cancel():
    """A fit given up at half its time by walking away: nothing changed."""
    script = Script("kit", "tools 1", PACK)
    script.wait(1.0)
    take(script, "wrench")
    at(script, "hood")
    press(script, then=1.6)
    take(script, "battery", line=1)
    at(script, "battery").still("v6_cancel_before")
    press(script, then=3.0).still("v6_cancel_half")
    script.do("move 0 -1", 1.2).do("move 0 0", 0.5).still("v6_cancel_walked")
    at(script, "battery").still("v6_cancel_after")
    return script.end()


def missing():
    """A jeep in running order with one thing taken out at a time: no
    battery, no plugs, no coolant, three wheels."""
    script = Script("seat driver", base.DASH)
    script.wait(1.0)
    script.do("part battery 0", 0.5).do("tap ignition", 0.8).do("hold ignition 1", 2.5)
    script.still("v6_missing_battery").do("hold ignition 0", 0.5).do("part battery 1", 0.5)
    script.do("part plugs 0", 0.5).do("hold ignition 1", 3.5)
    script.still("v6_missing_plugs").do("hold ignition 0", 0.5).do("part plugs 1", 0.5)
    script.do("hold ignition 1", 2.5).do("hold ignition 0", 1.0)
    return script.end()


def coolant(litres):
    """A hot engine worked hard on the pad, with its coolant and without:
    the gauge and the log's temperature."""
    name = "v6_coolant_full" if litres else "v6_coolant_none"
    script = Script("seat driver", base.PAD, base.DASH, f"fluid coolant {litres}")
    script.wait(1.5).start().do("heat 100", 0.3).still(f"{name}_start")
    base.away(script, 60)
    script.go(10.0).still(f"{name}_end").brake(6.0)
    return script.end()


def mass():
    """A bare jeep made whole a thing at a time, for the body's mass in
    the log after each."""
    script = Script()
    script.wait(1.0)
    for slot in ("battery", "radiator", "plugs", "wheel_fl", "wheel_rr"):
        script.do(f"part {slot} 1", 0.5)
    for fluid, litres in (("coolant", 13), ("oil", 5.8), ("left", 39), ("right", 39)):
        script.do(f"fluid {fluid} {litres}", 0.5)
    return script.end()


def meadow_lights(name, camera=None):
    """The headlamps on the meadow at night, among the trees: dipped,
    then main beam (a leftover of handoff V5)."""
    script = Script("seat driver", *([camera] if camera else []))
    # The handbrake stays on: the meadow slopes.
    script.wait(1.5).do("tap ignition", 0.8).do("hold ignition 1", 2.5).do("hold ignition 0", 1.5)
    script.do("tap lights", 2.0).still(f"{name}_dim").do("tap lights", 2.0).still(f"{name}_bright")
    return script.end()


def grind(waits=(0.36, 0.4, 0.44, 0.38)):
    """The clutch on its key, let up while the lever is still on its
    way: the gears grind (a leftover of handoff V5)."""
    script = Script("clutch_always 0", "seat driver", base.PAD, base.LEVERS)
    script.wait(1.5).start()
    script.do("keys 0 0 0 1", 0.4).do("shift 1", 1.3)
    script.do("keys 0 1 0 1", 0.35).do("keys 0 1 0 0", 3.0)
    script.do("keys 0 0 0 1", 0.3).do("shift 2", 1.3).do("keys 0 1 0 0", 2.5)
    for at, gear in zip(waits, ("3", "2", "3", "2")):
        script.do("keys 0 0 0 1", 0.25).do(f"shift {gear}", at).do("keys 0 0 0 0", 2.0)
        script.do("keys 0 0 0 1", 0.3).do(f"shift {gear}", 1.3).do("keys 0 1 0 0", 2.0)
    script.do("keys 0 0 1 1", 5.0).do("shift n", 1.2).do("keys 0 0 0 0", 1.0)
    return script.end()


def front_axle_first():
    """Low range asked for with the front axle free, standing: refused
    (a leftover of handoff V5)."""
    script = Script("seat driver", base.PAD, base.LEVERS)
    script.wait(1.5).start()
    script.do("tap range", 0.5).still("v5_front_axle_first").wait(2.0)
    script.do("tap front", 1.5).do("tap range", 2.0).still("v5_low_range_in")
    return script.end()


def three_wheels():
    """The rear right wheel off a jeep in running order: it sits on the
    drum and drags it along."""
    script = Script("seat driver", base.BEHIND)
    script.wait(1.0).do("part wheel_rr 0", 2.0).still("v6_three_wheels_rest")
    script.do("tap ignition", 0.8).do("hold ignition 1", 2.5).do("hold ignition 0", 1.5)
    script.shift("1", lift=False).do("tap handbrake", 0.5).go(8.0).still("v6_three_wheels_drive")
    script.coast(1.0).brake(2.0)
    return script.end()


def weight():
    """A wheel in the hands and a pack filling up: past forty kilograms,
    then past sixty."""
    script = Script(PACK)
    script.wait(0.8).do("vitals", 0.4)
    script.do("give VEH_PART_WHEEL_UAZ469", 1.0).do("look 90 -10 0.3", 0.5)
    script.do("move 0 1", 3.0).still("v6_weight_under_soft").do("move 0 0", 0.5)
    # The pack has twelve cells: two batteries of 19 kg fill most of it.
    script.do("gear give VEH_PART_BATTERY_LIGHT", 0.6)
    script.do("move 0 1", 5.0).still("v6_weight_over_soft").do("move 0 0", 0.5)
    script.do("gear give VEH_PART_BATTERY_LIGHT", 0.6)
    script.still("v6_weight_over_hard_start").do("move 0 1", 3.0).still("v6_weight_over_hard")
    script.do("move 0 0", 0.5)
    return script.end()


def stow():
    """A light battery out of the hands into the pack on the Gear screen,
    and back into the hands by its menu."""
    script = Script("kit", PACK)
    script.wait(1.0)
    take(script, "battery", line=1)
    script.do("gear open", 1.0).still("v6_stow_hands")
    script.do("gear at VEH_PART_BATTERY_LIGHT carried 0.4", 0.8).still("v6_stow_pointer")
    script.do("gear rclick", 0.6).still("v6_stow_menu_hands")
    # The menu's second line, Stow.
    battery = "gear at VEH_PART_BATTERY_LIGHT carried 0.4"
    script.do(f"{battery} 53 39", 0.8).do("gear click", 0.8).still("v6_stow_stowed")
    script.do(battery, 0.8).do("gear rclick", 0.6).still("v6_stow_menu_pack")
    script.do(f"{battery} 53 39", 0.8).still("v6_stow_menu_pointer").do("gear click", 0.8)
    script.still("v6_stow_carried").do("gear close", 0.8).still("v6_stow_back_in_hands")
    return script.end()


def targets():
    """Where F can be pointed, drawn by the F10 panel."""
    script = Script("vehicles")
    script.wait(0.5)
    for name, (x, z) in (("rear_right", (2.6, 2.6)), ("side_right", (3.0, 1.19)), ("front", (-0.3, -3.6))):
        script.do(f"stand {x} {z}", 0.5).do("aim 0.72 0.6 1.19" if x > 0 else "aim 0 0.9 -1.2", 0.8)
        script.still(f"v6_targets_{name}")
    return script.end()


def siphon():
    """Ten litres siphoned out of the left tank and poured into the right."""
    script = Script("tools 1", PACK, "fluid left 30", "fluid right 5")
    script.wait(0.6).do("give VEH_TOOL_SIPHON_HOSE", 0.6).do("give VEH_FLUID_JERRYCAN", 1.0)
    at(script, "fuel_l")
    press(script, then=1.6)
    pour(script, "fuel_l", 20.0, "v6_siphon_out", line=2)
    # The highlight is where it was left: back up to Close.
    at(script, "fuel_l", then=0.4).do("wheel 2", 0.3)
    press(script, then=1.6)
    at(script, "fuel_r")
    press(script, then=1.6)
    pour(script, "fuel_r", 10.5, "v6_siphon_in", line=1)
    return script.end()


def shifter(camera=None):
    """The lever by straight drags of the mouse (first, second, across to
    third, fourth, back to second), then the automatic gearbox up through
    the gears and down again."""
    script = Script("seat driver", base.PAD, *([camera] if camera else []))
    script.wait(1.5).start()
    script.do("drag 1", 1.4).go(3.0)
    for gear, seconds in (("2", 4.0), ("3", 5.0), ("4", 4.0)):
        script.do("keys 0 0", 0.15).do(f"drag {gear}", 1.4).go(seconds)
    script.do("keys 0 0", 0.15).do("drag 2", 1.6).coast(2.0).brake(4.0).do("drag n", 1.2)
    return script.end()


def automatic(camera=None):
    """The automatic gearbox, a setting: first by hand, then up through
    the gears on the throttle and down again on the brake."""
    script = Script("automatic 1", "seat driver", base.PAD, *([camera] if camera else []))
    script.wait(1.5).start()
    script.do("drag 1", 1.4).go(14.0).coast(3.0)
    for _ in range(6):
        script.brake(1.0).coast(1.5)
    script.brake(3.0).do("drag n", 1.2).do("automatic 0", 0.2)
    return script.end()


COMPLETE = {"WORMWOOD_VEHICLES": "uaz469:weathered:6,-6,0"}
NO_WHEELS = {
    "WORMWOOD_VEHICLES": "uaz469:weathered:6,-6,0:-:only=battery+radiator+plugs+wheel_fr+wheel_rl+spare"
}

FILMS = {
    "v6_targets": (targets(), NO_WHEELS),
    "v6_revival": (revival(), BARE),
    "v6_siphon": (siphon(), COMPLETE),
    "v6_shifter": (shifter(), COMPLETE),
    "v6_shifter_levers": (shifter(base.LEVERS), COMPLETE),
    "v6_automatic": (automatic(), COMPLETE),
    "v6_refusals": (refusals(), BARE),
    "v6_cancel": (cancel(), BARE),
    "v6_missing": (missing(), COMPLETE),
    "v5_meadow_lights": (meadow_lights("v5_meadow_lights"), dict(COMPLETE, **NIGHT)),
    "v5_meadow_lights_outside": (
        meadow_lights("v5_meadow_lights_outside", base.BEHIND),
        dict(COMPLETE, **NIGHT),
    ),
    "v6_mass": (mass(), BARE),
    "v5_grind": (grind(), COMPLETE),
    "v5_front_axle_first": (front_axle_first(), COMPLETE),
    "v6_coolant_none": (coolant(0), COMPLETE),
    "v6_coolant_full": (coolant(13), COMPLETE),
    "v6_three_wheels": (three_wheels(), COMPLETE),
    "v6_weight": (weight(), COMPLETE),
    "v6_stow": (stow(), BARE),
    "v6_carry": (carry(), BARE),
    "v6_hood": (hood_work(), BARE),
    "r1_lamps_front": (lamps(NOSE, "front"), dict(JEEP, **NIGHT)),
    "r1_lamps_rear": (lamps(TAIL, "rear"), dict(JEEP, **NIGHT)),
    "r1_lamps_day": (lamps(TAIL, "day"), JEEP),
    "r1_wipers_seat": (wipers(), dict(JEEP, **RAIN)),
    "r1_wipers_outside": (wipers(SCREEN), dict(JEEP, **RAIN)),
    "r1_dampers_front": (dampers(FRONT_DAMPER, "front"), JEEP),
    "r1_dampers_rear": (dampers(REAR_DAMPER, "rear"), JEEP),
}


if __name__ == "__main__":
    base.main(FILMS, OUT, __doc__.split("\n")[0])
