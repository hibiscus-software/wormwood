#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes the film scripts of the suspension and tyre checks (handoff V2)
and makes the films in `docs/screenshots/27/`.

    python tools/vehicles/check_films.py [film names ...] [--exe <game>]
        [--blender <blender>] [--logs <folder>] [--scripts-only]

Each film is one check of `src/vehicle/debug/checks.rs` run on the debug
course (`src/vehicle/debug/course.rs`). The scripts go to `tools/film/scripts/check_*.film`;
`tools/film/film.py` films them, one run of the game at a time, at its
usual 1280 x 720 in a window. The game logs each check's result
(`vehicle check <name>: ...`); `--logs` keeps each run's log there.

`drive_meadow` is not a check: a UAZ-469 driven across the field east of
the start by the film's `drive` command, on the terrain's own ground.

The camera either stands on the course (`tripod`, in the course's own
metres: +X to the right of a vehicle driving its lines, -Z ahead of it) or
keeps beside the vehicle (`watch`: right, up, back).
"""

import argparse
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SCRIPTS = os.path.join(ROOT, "tools", "film", "scripts")
OUT = os.path.join(ROOT, "docs", "screenshots", "27")
HEADER = """# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
# Written by tools/vehicles/check_films.py; change it there.
"""
# A UAZ-469 near the start, so that its model is loaded before the film
# begins; the check takes it to the course.
JEEP = {"WORMWOOD_VEHICLES": "uaz469:weathered:0,8,90"}
SOAKED = {"WORMWOOD_CAPTURE_WETNESS": "1"}

# name: (check, camera command, seconds held after the check, longest the
# film may run, the game's variables)
FILMS = {
    "check_rest": ("rest", "tripod 28.5 1.3 35.5", 2.0, 20, {}),
    "check_drop_05": ("drop_0.5", "tripod 29.5 1.1 37.5", 2.0, 20, {}),
    "check_drop_15": ("drop_1.5", "tripod 29.5 1.1 37.5", 2.0, 20, {}),
    "check_roll_down": ("roll_down", "watch 4.5 1.8 5.5", 2.0, 120, {}),
    "check_brake_tarmac": ("brake_tarmac", "watch 6 1.5 1", 2.0, 60, {}),
    "check_brake_tarmac_wet": ("brake_tarmac", "watch 6 1.5 1", 2.0, 60, SOAKED),
    "check_brake_gravel": ("brake_gravel", "watch 6 1.5 1", 2.0, 60, {}),
    "check_brake_grass": ("brake_grass", "watch 6 1.5 1", 2.0, 60, {}),
    "check_brake_mud": ("brake_mud", "watch 6 1.5 1", 2.0, 60, {}),
    "check_circle": ("circle", "watch 7 2.2 4", 2.0, 220, {}),
    "check_slalom_40": ("slalom_40", "watch 0 4 9", 1.0, 120, {}),
    "check_slalom_60": ("slalom_60", "watch 0 4 9", 1.0, 120, {}),
    "check_bump": ("bump", "tripod -10 0.8 -67", 2.0, 60, {}),
    "check_climb": ("climb", "tripod 93 3.5 -9", 2.0, 80, {}),
    "check_descent": ("descent", "tripod 93 3.5 -22", 2.0, 80, {}),
    "check_side_slope": ("side_slope", "watch 0.5 1.8 7", 2.0, 80, {}),
    "check_park": ("park", "tripod 137 8.2 -12", 1.0, 60, {}),
    "check_park_nose_down": ("park_down", "tripod 137 8.2 -12", 3.0, 60, {}),
    "check_kerb": ("kerb", "tripod 16.5 0.8 -43", 2.0, 60, {}),
}
# The bump again with each coarser detail level held: the same motion.
for level in (1, 2, 3):
    FILMS[f"check_bump_level{level}"] = (
        "bump",
        "tripod -10 0.8 -67",
        2.0,
        60,
        {"WORMWOOD_VEHICLES": f"{JEEP['WORMWOOD_VEHICLES']}:{level}"},
    )


# Seconds, then the command: off east across the field, weaving, and a stop.
MEADOW = (
    (0.2, "watch -7 2.5 4"),
    (0.5, "drive 0 0 1"),
    (2.0, "drive 0 0.45"),
    (6.0, "drive 0.35 0.25"),
    (7.5, "drive -0.35 0.25"),
    (9.5, "drive 0.35 0.25"),
    (11.0, "drive 0 0.3"),
    (13.0, "drive 0 0 1"),
    (17.0, "end"),
)
DRIVES = {
    "drive_meadow": (MEADOW, {"WORMWOOD_VEHICLES": "uaz469:weathered:8,-6,-90"}),
    "drive_meadow_wet": (
        MEADOW,
        {"WORMWOOD_VEHICLES": "uaz469:weathered:8,-6,-90", "WORMWOOD_CAPTURE_WETNESS": "1"},
    ),
}


def script(check, camera, held, longest):
    lines = [
        f"0.2 {camera}",
        # Held at the start until its model is in the picture.
        f"0.2 check {check} 2.5",
        f"0.2 end_checked {held}",
        f"{longest} end",
    ]
    return HEADER + "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("films", nargs="*")
    parser.add_argument("--exe")
    parser.add_argument("--blender")
    parser.add_argument("--logs")
    parser.add_argument("--scripts-only", action="store_true")
    arguments = parser.parse_args()
    for name, (check, camera, held, longest, _) in FILMS.items():
        with open(os.path.join(SCRIPTS, f"{name}.film"), "w", newline="\n") as file:
            file.write(script(check, camera, held, longest))
    for name, (lines, _) in DRIVES.items():
        with open(os.path.join(SCRIPTS, f"{name}.film"), "w", newline="\n") as file:
            file.write(HEADER + "".join(f"{at} {command}\n" for at, command in lines))
    if arguments.scripts_only:
        return
    for name in arguments.films or [*FILMS, *DRIVES]:
        command = [
            sys.executable,
            os.path.join(ROOT, "tools", "film", "film.py"),
            OUT,
            name,
            "--view",
            "scripted",
        ]
        if arguments.exe:
            command += ["--exe", arguments.exe]
        if arguments.blender:
            command += ["--blender", arguments.blender]
        if arguments.logs:
            command += ["--keep", arguments.logs]
        variables = DRIVES[name][1] if name in DRIVES else dict(JEEP, **FILMS[name][4])
        environment = dict(os.environ, **variables)
        subprocess.run(command, env=environment, check=True)
        if arguments.logs:
            # The frames are not kept, only what the game said.
            shutil.rmtree(os.path.join(arguments.logs, name), ignore_errors=True)


if __name__ == "__main__":
    main()
