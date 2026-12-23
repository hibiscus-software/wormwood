#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes the film scripts of the vehicle import (handoff V1) and makes the
films in `docs/screenshots/26/`.

    python tools/vehicles/films.py [film names ...] [--exe <game>]
        [--blender <blender>] [--scripts-only]

The scripts go to `tools/film/scripts/vehicle_*.film`; `tools/film/film.py`
films them, one run of the game at a time, at its usual 1280 x 720 in a
window.

- `vehicle_panel`: the F10 panel spawns a UAZ-469, draws its shapes, turns
  every moving part through its range, plays the four clips and shoves each
  corner.
- `vehicle_clips`: the fuel cap clips, close up.
- `vehicle_walk`: the player walks into a parked UAZ-469, round it, and
  sprints into it.
- `vehicle_hood`: the player climbs over the bumper onto the hood.
- `vehicle_levels`: the player runs up to a UAZ-469 from past the last
  changeover and back out again.
"""

import argparse
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SCRIPTS = os.path.join(ROOT, "tools", "film", "scripts")
OUT = os.path.join(ROOT, "docs", "screenshots", "26")
HEADER = """# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
# Written by tools/vehicles/films.py; change it there.
"""
RATE = 30
# Frames from one press to the next: every other frame, so that each is
# seen as a new press.
PRESS = 2


class Script:
    """Commands at whole frames, written half a frame late so that no
    rounding moves one to the frame before."""

    def __init__(self):
        self.frame = 0
        self.lines = []

    def do(self, command, wait=0.0):
        self.lines.append(f"{(self.frame + 0.5) / RATE:.3f} {command}")
        self.wait(wait)

    def wait(self, seconds):
        self.frame += round(seconds * RATE)

    def press(self, key, times=1):
        for _ in range(times):
            self.do(f"panel {key}")
            self.frame += PRESS

    def text(self):
        return HEADER + "\n".join(self.lines) + "\n"


def panel():
    """Rows: spawn, remove nearest, remove all, draw, level, shove, nine
    parts, steer, spin, clip."""
    script = Script()
    script.do("look 180 -8", 0.5)
    script.do("vehicles", 0.5)
    script.do("panel enter", 4.0)
    script.press("down", 3)
    script.do("panel enter", 1.0)
    script.press("down", 3)
    # Each part through its range: the key that opens it and the presses.
    parts = (
        ("left", 35),
        ("right", 35),
        ("left", 35),
        ("right", 35),
        ("right", 35),
        ("right", 45),
        ("right", 45),
        ("left", 57),
        ("right", 24),
    )
    for key, presses in parts:
        script.press(key, presses)
        script.wait(0.6)
        script.press("down")
    # Steer to one lock, to the other and back to the middle.
    script.press("right", 30)
    script.press("left", 60)
    script.press("right", 30)
    script.press("down")
    script.press("right", 72)
    script.press("down")
    for _ in range(4):
        script.do("panel enter", 2.5)
        script.press("right")
    script.do("panel backspace", 1.5)
    # Up to the shove row, and each corner in turn.
    script.press("up", 12)
    for _ in range(4):
        script.do("panel enter", 4.0)
        script.press("right")
    # Each detail level held in turn, then automatic again.
    script.press("up")
    for _ in range(5):
        script.press("right")
        script.wait(1.5)
    script.do("end")
    return script.text()


def clips():
    """A UAZ-469 parked with its right filler neck a metre in front of the
    player: the right cap opens and closes, then the left pair plays out
    of sight."""
    script = Script()
    script.do("look 180 -32", 1.0)
    script.do("vehicles", 0.5)
    # Up from the first row is the last one, the clips.
    script.press("up")
    script.press("right", 2)
    script.do("panel enter", 3.0)
    script.press("right")
    script.do("panel enter", 3.0)
    script.press("right")
    script.do("panel enter", 2.0)
    script.press("right")
    script.do("panel enter", 2.0)
    script.do("end")
    return script.text()


JOG = 3.6
SPRINT = 6.4


def walk():
    """A UAZ-469 parked 8 m south of the start, nose to the west: into its
    side, round it, and into its side again at a sprint."""
    script = Script()

    def turn(azimuth):
        script.do("move 0 0")
        script.do(f"look {azimuth} -10 0.4", 0.6)

    def go(metres):
        script.do("move 0 1", metres / JOG)

    script.do("look 180 -10", 1.0)
    # Into its side, and a second of pushing at it.
    go(6.3)
    script.wait(1.0)
    for azimuth, metres in ((270, 4.5), (180, 4.3), (90, 9.5), (0, 4.5), (270, 5.0), (0, 7.5)):
        turn(azimuth)
        go(metres)
    turn(180)
    script.do("sprint 1")
    script.do("move 0 1", 3.0)
    script.do("sprint 0")
    script.do("move 0 0", 2.5)
    script.do("end")
    return script.text()


def hood():
    """A UAZ-469 parked 7 m south of the start, nose to the player: over
    the bumper onto the hood, and off again."""
    script = Script()
    script.do("look 180 -20", 1.0)
    script.do("move 0 1", 1.0)
    for _ in range(4):
        script.do("jump", 0.7)
    script.do("move 0 0", 0.3)
    script.do("look 180 -55 0.5", 2.0)
    script.do("look 0 -15 0.5", 0.8)
    script.do("move 0 1", 1.5)
    script.do("move 0 0", 1.0)
    script.do("end")
    return script.text()


def levels():
    """A UAZ-469 parked 172 m east of the start, across the open field: in
    to a few metres of it and out again past the last changeover, with the
    panel open to name the level shown and the distance."""
    script = Script()
    script.do("look 81 -3", 1.0)
    script.do("vehicles", 0.5)
    script.do("sprint 1")
    script.do("move 0 1", 30.0)
    script.do("sprint 0")
    script.do("move 0 0", 1.0)
    script.do("move 0 -1", 68.0)
    script.do("end")
    return script.text()


# The films seen from the free camera; the rest are in first person, where
# the panel is in the picture.
VIEWS = {"vehicle_walk": "free_fly", "vehicle_hood": "free_fly"}

FILMS = {
    "vehicle_panel": (panel, {}),
    "vehicle_clips": (clips, {"WORMWOOD_VEHICLES": "uaz469:weathered:-1.125,2.1,90"}),
    "vehicle_walk": (walk, {"WORMWOOD_VEHICLES": "uaz469:weathered:0,8,90"}),
    "vehicle_hood": (hood, {"WORMWOOD_VEHICLES": "uaz469:weathered:0,7,0"}),
    "vehicle_levels": (levels, {"WORMWOOD_VEHICLES": "uaz469:weathered:170,-28,0"}),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("films", nargs="*")
    parser.add_argument("--exe")
    parser.add_argument("--blender")
    parser.add_argument("--scripts-only", action="store_true")
    arguments = parser.parse_args()
    for name, (write, _) in FILMS.items():
        with open(os.path.join(SCRIPTS, f"{name}.film"), "w", newline="\n") as file:
            file.write(write())
    if arguments.scripts_only:
        return
    for name in arguments.films or FILMS:
        command = [
            sys.executable,
            os.path.join(ROOT, "tools", "film", "film.py"),
            OUT,
            name,
            "--view",
            VIEWS.get(name, "first_person"),
        ]
        if arguments.exe:
            command += ["--exe", arguments.exe]
        if arguments.blender:
            command += ["--blender", arguments.blender]
        subprocess.run(command, env=dict(os.environ, **FILMS[name][1]), check=True)


if __name__ == "__main__":
    main()
