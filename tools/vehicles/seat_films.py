#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes the film scripts of the interaction and seat checks (handoff V4)
and makes the films and stills in `docs/screenshots/29/`.

    python tools/vehicles/seat_films.py [film names ...] [--exe <game>]
        [--blender <blender>] [--logs <folder>] [--frames] [--scripts-only]

Each film is a UAZ-469 (or its wreck) standing on the terrain's own ground
with the player beside it or in it, doing what the script says with the
player's own keys: `stand` and `aim` put the body and the view where a
person would have them, `interact`, `wheel`, `hold_interact` and `view`
are the keys. The scripts go to `tools/film/scripts/seat_*.film`;
`tools/film/film.py` films them, one run of the game at a time. A film
whose name ends in `_144` is stepped at 144 frames a second, the others at
30. `--logs` keeps each run's log there, and with `--frames` its frames.

Places are in the vehicle's own frame (metres: +X its right, +Y up, -Z
ahead; the driver sits on the left). A film is in first person unless it
has a `cab` camera, which is fixed to the vehicle and sees the body from
outside.

The stills are frames of the `seat_views` and `seat_legs` films, saved as
PNGs beside them.
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SCRIPTS = os.path.join(ROOT, "tools", "film", "scripts")
OUT = os.path.join(ROOT, "docs", "screenshots", "29")
HEADER = """# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
# Written by tools/vehicles/seat_films.py; change it there.
"""
JEEP = {"WORMWOOD_VEHICLES": "uaz469:weathered:6,-6,0"}
# A wall along the driver's side, its face 0.45 m from the body.
WALL = "wall -1.5 0 90 7 2.6"
BURNT = {"WORMWOOD_VEHICLES": "uaz469_wreck:burnt:6,-6,0"}
RUSTED = {"WORMWOOD_VEHICLES": "uaz469_wreck:rusted:6,-6,0"}

# Where to stand to work each thing, and what to look at.
SPOTS = {
    "door_fl": ((-1.75, 0.75), "col_door_fl"),
    "door_fr": ((1.75, 0.75), "col_door_fr"),
    "door_rl": ((-1.75, 1.60), "col_door_rl"),
    "door_rr": ((1.75, 1.60), "col_door_rr"),
    "hood": ((-1.55, -1.45), "col_hood"),
    "windshield": ((-1.50, -0.75), "col_body_screen"),
    "tailgate": ((-0.60, 2.85), "col_tailgate"),
    "spare_carrier": ((-0.95, 2.95), "col_body_spare"),
    "fuelcap_l": ((-1.60, 1.12), "socket_fuel_l"),
    "fuelcap_r": ((1.60, 1.12), "socket_fuel_r"),
}
WRECK_SPOTS = {
    "hood": ((-1.55, -1.45), "col_body_bonnet"),
    "tailgate": ((-0.60, 2.85), "col_body_gate"),
    "spare_carrier": ((-0.95, 2.95), "wheel_spare"),
}
# From outside: along the driver's side from ahead of it, the front from
# the passenger's side, the rear from the passenger's side, and from above
# and ahead, where both sides show.
LEFT = "cab -2.4 2.1 -1.8 -1.0 0.8 0.8"
FRONT = "cab 1.7 1.8 -3.0 -0.2 1.0 -0.7"
REAR = "cab 2.4 2.0 4.1 0.0 0.8 2.0"
ABOVE = "cab 0.0 4.6 -3.4 0.0 0.8 0.7"
# From ahead on the passenger's side, for a wall along the driver's.
FRONT_RIGHT = "cab 2.2 2.0 -2.8 0.0 1.0 0.3"
# Inside, at the driver's legs: from the passenger's side down at the
# levers and from beside the column at the pedals (V3's two), across the
# cab at the whole body, from the passenger's footwell and from the
# driver's door at the shins and feet, and from under the floor.
LEVERS = "cab 0.38 1.30 0.12 -0.04 0.80 -0.16"
PEDALS = "cab -0.20 1.12 -0.02 -0.42 0.95 -0.48"
ACROSS = "cab 0.62 1.25 0.15 -0.45 0.85 -0.05"
FOOTWELL = "cab 0.30 0.78 -0.30 -0.45 0.80 -0.48"
DOORSIDE = "cab -0.84 0.86 -0.12 -0.35 0.74 -0.50"
UNDER = "cab -0.40 0.22 -1.50 -0.40 0.55 -0.20"


class Script:
    """Commands at a running time."""

    def __init__(self, *first):
        self.at = 0.2
        self.lines = []
        self.stills = []
        for command in first:
            self.do(command, 0.0)
        self.wait(0.3)

    def do(self, command, then=0.1):
        self.lines.append((round(self.at, 2), command))
        self.at += then
        return self

    def wait(self, seconds):
        self.at += seconds
        return self

    def at_spot(self, spot):
        (x, z), part = spot
        return self.do(f"stand {x} {z}").do(f"aim {part}", 0.6)

    def press(self, spot, then):
        """Looks at the thing again (it has moved) and presses F."""
        return self.do(f"aim {spot[1]}", 0.4).do("interact", then)

    def twice(self, spot, seconds):
        self.at_spot(spot)
        for _ in range(4):
            self.press(spot, seconds + 0.6)
        return self

    def still(self, name):
        self.stills.append((name, self.at))
        return self.wait(0.2)

    def end(self):
        return self.wait(0.5).do("end")

    def text(self):
        return HEADER + "".join(f"{at} {command}\n" for at, command in self.lines)


def get_in(script, door, hold=3.2):
    """By the door's second line, and out again by holding F."""
    script.at_spot(SPOTS[door]).do("wheel -1", 0.5).do("interact", hold)
    return script


def get_out(script, then=2.2):
    return script.do("hold_interact 0.6", then)


def doors(camera=None):
    script = Script(*([camera] if camera else []))
    for door in ("door_fl", "door_rl", "door_fr", "door_rr"):
        script.twice(SPOTS[door], 0.6)
    return script.end()


def front(camera=None):
    script = Script(*([camera] if camera else []))
    script.twice(SPOTS["hood"], 1.0)
    script.twice(SPOTS["windshield"], 1.5)
    # Neither moves while the other is out of its place.
    script.at_spot(SPOTS["hood"]).press(SPOTS["hood"], 1.6)
    script.at_spot(SPOTS["windshield"]).press(SPOTS["windshield"], 2.0)
    script.at_spot(SPOTS["hood"]).press(SPOTS["hood"], 1.6)
    script.at_spot(SPOTS["windshield"]).press(SPOTS["windshield"], 2.1)
    script.at_spot(SPOTS["hood"]).press(SPOTS["hood"], 2.0)
    script.at_spot(SPOTS["windshield"]).press(SPOTS["windshield"], 2.1)
    return script.end()


def rear(spots, camera=None):
    """Refused, then allowed: the tailgate waits for the spare wheel, and
    the spare wheel for the tailgate."""
    script = Script(*([camera] if camera else []))
    gate, spare = spots["tailgate"], spots["spare_carrier"]
    # Its left end: the spare wheel hangs over the rest of it.
    corner = (gate[0], "-0.55 1.05 1.9" if spots is SPOTS else "-0.55 0.80 1.9")
    script.at_spot(corner).press(corner, 2.0)
    script.at_spot(spare).press(spare, 1.8)
    script.at_spot(gate).press(gate, 1.3)
    script.at_spot(spare).press(spare, 2.0)
    script.at_spot(gate).press(gate, 1.3).press(gate, 1.3).press(gate, 1.3)
    script.at_spot(spare).press(spare, 1.8).press(spare, 1.8).press(spare, 1.8)
    return script.end()


def wreck():
    script = Script()
    script.twice(WRECK_SPOTS["hood"], 1.0)
    script.lines += rear(WRECK_SPOTS).shifted(script.at)
    return script


def caps():
    """Crouched beside the body, about as near as the eyes get; standing
    against it, looking down; then further and further off until the cap
    is out of reach. The log says how far off each press found it."""
    script = Script()
    # The jeep is still settling on the meadow for the first seconds.
    script.wait(3.0)
    for side, cap in ((-1, "socket_fuel_l"), (1, "socket_fuel_r")):
        script.do(f"stand {side * 1.85} 1.12").do("crouch", 1.5)
        for _ in range(2):
            # The eyes sit ahead of the body's middle, so they move as
            # the view turns: this close it takes a second and third go.
            script.do(f"aim {cap}", 0.3).do(f"aim {cap}", 0.3).do(f"aim {cap}", 0.4)
            script.do("interact", 1.9)
        script.do("crouch", 1.2)
        script.do(f"stand {side * 1.30} 1.12")
        for _ in range(2):
            script.do(f"aim {cap}", 0.4).do("interact", 1.9)
        for off in (3.2, 3.4, 3.6, 3.8):
            script.do(f"stand {side * off} 1.12").do(f"aim {cap}", 0.6).do("interact", 1.9)
    return script.end()


def door_into_player(camera=None):
    script = Script(*([camera] if camera else []))
    # In the door's arc, where its edge comes round to at about half way.
    script.do("stand -1.63 -0.46").do("aim col_door_fl", 0.8)
    script.do("interact", 2.5).press(SPOTS["door_fl"], 2.5)
    # A step back and it opens.
    script.at_spot(SPOTS["door_fl"]).press(SPOTS["door_fl"], 1.5)
    return script.end()


def selector():
    script = Script()
    script.at_spot(SPOTS["door_fl"]).wait(1.0)
    script.do("wheel -1", 0.8).do("wheel 1", 0.8).do("wheel -1", 0.8)
    script.do("interact", 3.5)
    get_out(script)
    return script.end()


def look_round(script):
    return script.do("look 70 -5 0.8", 1.1).do("look -70 -5 1.2", 1.5).do("look 0 0 0.6", 0.8)


def seats_doors(camera=None):
    """The five seats behind doors: each by its door, the middle one from
    the seat beside it."""
    script = Script(*([camera] if camera else []))
    for door in ("door_fl", "door_fr", "door_rr"):
        get_in(script, door)
        look_round(script)
        get_out(script)
    get_in(script, "door_rl")
    look_round(script)
    script.do("aim socket_rear_2", 0.6).do("interact", 1.6)
    look_round(script)
    get_out(script, 3.0)
    return script.end()


def seats_cargo(camera=None):
    script = Script(*([camera] if camera else []))
    spare, gate = SPOTS["spare_carrier"], SPOTS["tailgate"]
    script.at_spot(spare).press(spare, 1.8)
    script.at_spot(gate).press(gate, 1.3)
    for seat in ("socket_rear_4", "socket_rear_5"):
        script.do(f"aim {seat}", 0.8).do("interact", 2.6)
        look_round(script)
        get_out(script)
        script.do("stand -0.10 2.85", 0.3)
    return script.end()


def change_seats(camera=None):
    script = Script(*([camera] if camera else []))
    get_in(script, "door_fl")
    script.do("aim socket_passenger", 0.8).do("interact", 2.0)
    script.do("aim socket_driver", 0.8).do("interact", 2.0)
    script.do("aim socket_passenger", 0.8).do("interact", 2.0)
    get_out(script)
    return script.end()


def blocked_exit(camera=None):
    """In by the passenger's door, across, and out: the driver's door meets
    the wall, so the way out is the other side."""
    script = Script(WALL, *([camera] if camera else []))
    get_in(script, "door_fr")
    script.do("aim socket_driver", 0.8).do("interact", 2.0)
    script.do("look -60 0 0.5", 0.8)
    get_out(script, 7.0)
    return script.end()


def ride():
    script = Script("seat driver")
    script.wait(1.0).do("drive 0 0 1").wait(2.0)
    script.do("drive 0 0.7 0 1", 2.5).do("drive 0 0.6 0 2", 2.0)
    script.do("look 60 -10 1.0").do("drive 0.35 0.5 0 2", 1.5)
    script.do("look -60 -10 1.5").do("drive -0.35 0.5 0 2", 2.0)
    script.do("look 0 -25 1.0").do("drive 0 0.5 0 2", 1.5)
    script.do("look 0 0 0.5").do("drive 0 0 1 n", 3.0)
    return script.end()


def low_round():
    """On the meadow's own slope (the jeep comes to rest on about 8
    degrees of it): the camera as low as it goes, all the way round. Up
    the slope the ground brings it in."""
    script = Script()
    script.do("seat driver", 1.5).do("view", 1.5).do("look 0 10 1", 1.5)
    for azimuth in (60, 120, 180, 240, 300, 360):
        script.do(f"look {azimuth} 10 1.5", 2.0)
    script.do("look 360 -30 1.5", 2.0)
    for notches in (-1, -1, -1, -1, -1, -1, -1):
        script.do(f"wheel {notches}", 0.3)
    for azimuth in (90, 180, 270, 360):
        script.do(f"look {azimuth} 10 1.5", 2.0)
    script.do("view", 1.0)
    return script.end()


def third_person():
    script = Script(WALL)
    script.do("seat driver", 1.5).do("view", 1.5)
    # All the way round, down to the ground and up over the roof (the
    # pitch is the camera's: it looks down from above); then the wheel.
    script.do("look 90 -15 2", 2.3).do("look 180 -15 2", 2.3).do("look 270 -15 2", 2.3)
    script.do("look 360 -15 2", 2.3).do("look 360 10 1.5", 2.0).do("look 360 -75 2", 2.5)
    script.do("look 300 -20 1.5", 2.0)
    for notches in (-1, -1, -1, -1, -1, -1, -1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1):
        script.do(f"wheel {notches}", 0.3)
    # Towards the wall (or the hill): the camera comes in.
    script.do("look 90 -5 2", 3.0).do("look 60 8 2", 3.0)
    script.do("view", 1.5).do("view", 1.5).do("view", 1.0)
    return script.end()


def gear_screen():
    script = Script("seat driver")
    script.wait(1.5).do("inventory", 3.5).do("inventory", 1.5)
    script.do("seat passenger", 1.5).do("inventory", 3.0).do("inventory", 1.0)
    return script.end()


SEATS = ("driver", "passenger", "rear_left", "rear_middle", "rear_right", "fold_left", "fold_right")


def views():
    script = Script()
    for seat in SEATS:
        script.do(f"seat {seat}", 1.2).do("look 0 0", 0.5).still(f"seat_{seat}_ahead")
        script.do("look -70 -10", 0.5).still(f"seat_{seat}_left")
        script.do("look 70 -10", 0.5).still(f"seat_{seat}_right")
        script.do("look 0 -55", 0.5).still(f"seat_{seat}_down")
        script.do("look 150 0", 0.5).still(f"seat_{seat}_behind")
    return script.end()


def legs():
    script = Script("seat driver")
    for name, camera in (
        ("levers", LEVERS),
        ("pedals", PEDALS),
        ("across", ACROSS),
        ("footwell", FOOTWELL),
        ("doorside", DOORSIDE),
        ("under", UNDER),
    ):
        script.do(camera, 1.5).still(f"legs_{name}").wait(1.0)
    # Every gear's place, for the lever against the knee.
    script.do(LEVERS, 0.5).do("set key 0", 0.2)
    for gear in ("1", "2", "3", "4", "r", "n"):
        script.do(f"drive 0 0 0 {gear}", 1.0).still(f"legs_gear_{gear}")
    script.do(ACROSS, 0.5)
    for seat in SEATS[1:]:
        script.do(f"seat {seat}", 1.2)
    return script.end()


def shifted(self, by):
    return [(round(at + by, 2), command) for at, command in self.lines]


Script.shifted = shifted

# name: (script, the game's variables)
FILMS = {
    "seat_doors": (doors(), JEEP),
    "seat_doors_outside": (doors(ABOVE), JEEP),
    "seat_front": (front(), JEEP),
    "seat_front_outside": (front(FRONT), JEEP),
    "seat_rear": (rear(SPOTS), JEEP),
    "seat_rear_outside": (rear(SPOTS, REAR), JEEP),
    "seat_caps": (caps(), JEEP),
    "seat_wreck_burnt": (wreck(), BURNT),
    "seat_wreck_rusted": (wreck(), RUSTED),
    "seat_door_into_player": (door_into_player(), JEEP),
    "seat_door_into_player_outside": (door_into_player(LEFT), JEEP),
    "seat_selector": (selector(), JEEP),
    "seat_every_seat": (seats_doors(), JEEP),
    "seat_every_seat_outside": (seats_doors(ABOVE), JEEP),
    "seat_cargo_seats": (seats_cargo(), JEEP),
    "seat_cargo_seats_outside": (seats_cargo(REAR), JEEP),
    "seat_change": (change_seats(), JEEP),
    "seat_blocked_exit": (blocked_exit(), JEEP),
    "seat_blocked_exit_outside": (blocked_exit(FRONT_RIGHT), JEEP),
    "seat_ride": (ride(), JEEP),
    "seat_ride_144": (ride(), JEEP),
    "seat_third_person": (third_person(), JEEP),
    "seat_third_person_slope": (low_round(), JEEP),
    "seat_gear_screen": (gear_screen(), JEEP),
    "seat_views": (views(), JEEP),
    "seat_legs": (legs(), JEEP),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("films", nargs="*")
    parser.add_argument("--exe")
    parser.add_argument("--blender")
    parser.add_argument("--logs")
    parser.add_argument("--frames", action="store_true")
    parser.add_argument("--scripts-only", action="store_true")
    arguments = parser.parse_args()
    for name, (script, _) in FILMS.items():
        with open(os.path.join(SCRIPTS, f"{name}.film"), "w", newline="\n") as file:
            file.write(script.text())
    if arguments.scripts_only:
        return
    os.makedirs(OUT, exist_ok=True)
    for name in arguments.films or FILMS:
        script, variables = FILMS[name]
        rate = 144 if name.endswith("_144") else 30
        work = arguments.logs or tempfile.mkdtemp(prefix="wormwood_seat_")
        command = [
            sys.executable,
            os.path.join(ROOT, "tools", "film", "film.py"),
            OUT,
            name,
            "--view",
            "scripted",
            "--fps",
            str(rate),
            "--keep",
            work,
        ]
        if arguments.exe:
            command += ["--exe", arguments.exe]
        if arguments.blender:
            command += ["--blender", arguments.blender]
        subprocess.run(command, env=dict(os.environ, **variables), check=True)
        frames = os.path.join(work, name)
        for still, at in script.stills:
            shutil.copyfile(
                os.path.join(frames, f"{round(at * rate):05}.png"),
                os.path.join(OUT, f"{still}.png"),
            )
        # The frames are not kept unless asked, only what the game said.
        if not (arguments.logs and arguments.frames):
            shutil.rmtree(frames if arguments.logs else work, ignore_errors=True)


if __name__ == "__main__":
    main()
