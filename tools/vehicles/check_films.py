#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes the film scripts of the vehicle checks (handoffs V2 and V3) and
makes the films in `docs/screenshots/28/`.

    python tools/vehicles/check_films.py [film names ...] [--exe <game>]
        [--blender <blender>] [--logs <folder>] [--scripts-only]

Each film is one check of `src/vehicle/debug/checks.rs` run on the debug
course (`src/vehicle/debug/course.rs`). The scripts go to `tools/film/scripts/check_*.film`;
`tools/film/film.py` films them, one run of the game at a time, at its
usual 1280 x 720 in a window. The game logs each check's result
(`vehicle check <name>: ...`); `--logs` keeps each run's log there.

The `drive_*` and `dash_*` films are not checks: a UAZ-469 driven by the
film's `drive` and `set` commands on the terrain's own ground, and its
dashboard filmed from the driver's seat.

The camera stands on the course (`tripod`, in the course's own metres: +X
to the right of a vehicle driving its lines, -Z ahead of it), keeps beside
the vehicle (`watch`: right, up, back) or is fixed to it (`cab`: where and
the point looked at, in the vehicle's own frame).
"""

import argparse
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SCRIPTS = os.path.join(ROOT, "tools", "film", "scripts")
OUT = os.path.join(ROOT, "docs", "screenshots", "28")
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
# From the driver's eyes to the dials, and close to them; from the
# passenger's side down at the levers; from beside the column at the pedals.
DIALS = "cab -0.30 1.36 0.05 0.02 1.20 -0.42"
CLOSE = "cab -0.02 1.25 -0.10 0.03 1.215 -0.42"
LEVERS = "cab 0.38 1.30 0.12 -0.04 0.80 -0.16"
PEDALS = "cab -0.20 1.12 -0.02 -0.42 0.95 -0.48"
BESIDE = "watch 6 1.5 1"
BEHIND = "watch 2.5 2.2 7"

# name: (check, camera command, seconds held after the check, longest the
# film may run, the game's variables)
FILMS = {
    # Suspension and tyres (V2), run again with the engine driving.
    "check_rest": ("rest", "tripod 28.5 1.3 35.5", 2.0, 20, {}),
    "check_drop_05": ("drop_0.5", "tripod 29.5 1.1 37.5", 2.0, 20, {}),
    "check_drop_15": ("drop_1.5", "tripod 29.5 1.1 37.5", 2.0, 20, {}),
    "check_roll_down": ("roll_down", "watch 4.5 1.8 5.5", 2.0, 150, {}),
    "check_brake_tarmac": ("brake_tarmac", BESIDE, 2.0, 80, {}),
    "check_brake_tarmac_wet": ("brake_tarmac", BESIDE, 2.0, 80, SOAKED),
    "check_brake_gravel": ("brake_gravel", BESIDE, 2.0, 80, {}),
    "check_brake_grass": ("brake_grass", BESIDE, 2.0, 80, {}),
    "check_brake_mud": ("brake_mud", BESIDE, 2.0, 80, {}),
    "check_circle": ("circle", "watch 7 2.2 4", 2.0, 260, {}),
    "check_circle_4wd": ("circle_4wd", "watch 7 2.2 4", 2.0, 260, {}),
    "check_slalom_40": ("slalom_40", "watch 0 4 9", 1.0, 140, {}),
    "check_slalom_60": ("slalom_60", "watch 0 4 9", 1.0, 140, {}),
    "check_bump": ("bump", "tripod -10 0.8 -67", 2.0, 80, {}),
    "check_descent": ("descent", "tripod 93 3.5 -22", 2.0, 100, {}),
    "check_side_slope": ("side_slope", "watch 0.5 1.8 7", 2.0, 100, {}),
    "check_kerb": ("kerb", "tripod 16.5 0.8 -43", 2.0, 80, {}),
    # Parking on 25 degrees, and in first on 15.
    "check_park": ("park", "tripod 137 8.2 -12", 1.0, 60, {}),
    "check_park_down": ("park_down", "tripod 137 8.2 -12", 3.0, 60, {}),
    "check_park_down_4wd": ("park_down_4wd", "tripod 137 8.2 -12", 1.0, 60, {}),
    "check_park_down_reverse": ("park_down_reverse", "tripod 137 8.2 -12", 3.0, 60, {}),
    "check_park_down_reverse_4wd": ("park_down_reverse_4wd", "tripod 137 8.2 -12", 1.0, 60, {}),
    "check_park_15_first": ("park_15_first", BESIDE, 1.0, 60, {}),
    # Engine and gears (V3).
    "check_idle": ("idle", DIALS, 2.0, 60, {}),
    "check_pull_away_helper": ("pull_away_helper", BESIDE, 2.0, 60, {}),
    "check_pull_away_hand": ("pull_away_hand", BESIDE, 2.0, 60, {}),
    "check_stall_clutch": ("stall_clutch", BESIDE, 2.0, 60, {}),
    "check_stall_brake": ("stall_brake", BESIDE, 2.0, 60, {}),
    "check_accel": ("accel", DIALS, 2.0, 80, {}),
    "check_gear_limit_1": ("gear_limit_1", BESIDE, 1.0, 80, {}),
    "check_gear_limit_2": ("gear_limit_2", BESIDE, 1.0, 80, {}),
    "check_gear_limit_3": ("gear_limit_3", BESIDE, 1.0, 100, {}),
    "check_top_speed": ("top_speed", DIALS, 1.0, 160, {}),
    "check_cruise": ("cruise", DIALS, 1.0, 120, {}),
    "check_engine_brake_high": ("engine_brake_high", BEHIND, 1.0, 120, {}),
    "check_engine_brake_low": ("engine_brake_low", BEHIND, 1.0, 160, {}),
    "check_climb": ("climb", "tripod 93 3.5 -9", 2.0, 100, {}),
    "check_climb_high": ("climb_high", "tripod 93 3.5 -9", 2.0, 100, {}),
    "check_grass_hill_2wd": ("grass_hill_2wd", BEHIND, 2.0, 100, SOAKED),
    "check_grass_hill_4wd": ("grass_hill_4wd", BEHIND, 2.0, 100, SOAKED),
    "check_scrub_2wd": ("scrub_2wd", "watch 5 6 5", 1.0, 100, {}),
    "check_scrub_4wd": ("scrub_4wd", "watch 5 6 5", 1.0, 100, {}),
    "check_grass_launch_2wd": ("grass_launch_2wd", BESIDE, 1.0, 80, {}),
    "check_grass_launch_4wd": ("grass_launch_4wd", BESIDE, 1.0, 80, {}),
    "check_grass_launch_2wd_wet": ("grass_launch_2wd", BESIDE, 1.0, 80, SOAKED),
    "check_grass_launch_4wd_wet": ("grass_launch_4wd", BESIDE, 1.0, 80, SOAKED),
    "check_start_in_gear": ("start_in_gear", BESIDE, 2.0, 60, {}),
    "check_start_in_gear_handbrake": ("start_in_gear_handbrake", BESIDE, 2.0, 60, {}),
    "check_empty_tank": ("empty_tank", DIALS, 2.0, 120, {}),
    "check_grind": ("grind", LEVERS, 2.0, 100, {}),
}


# Seconds, then the command: off east across the field, weaving, and a stop.
MEADOW = (
    (0.2, "watch -7 2.5 4"),
    (0.5, "drive 0 0 1"),
    (3.0, "drive 0 0.6 0 1"),
    (6.0, "drive 0 0.5 0 2"),
    (8.0, "drive 0.35 0.4 0 2"),
    (9.5, "drive -0.35 0.4 0 2"),
    (11.5, "drive 0.35 0.4 0 2"),
    (13.0, "drive 0 0.4 0 2"),
    (15.0, "drive 0 0 1 n"),
    (19.0, "end"),
)
# The dashboard: every needle held low, half way and high, then live with
# the engine started and revved against the handbrake's absence in neutral.
NEEDLES = (
    (0.2, CLOSE),
    (0.5, "set key 1"),
    (1.0, "dash low"),
    (3.0, "dash half"),
    (5.0, "dash high"),
    (7.0, "dash live"),
    (8.0, "set high_beam 1"),
    (9.0, "set lights 1"),
    (10.0, "drive 0 0 0 n"),
    (14.0, "drive 0 0.5 0 n"),
    (16.0, "drive 0 0 0 n"),
    (18.0, "set key 0"),
    (21.0, "end"),
)
# The levers and the pedals: each gear, the transfer levers, the handbrake.
CONTROLS = (
    (0.2, LEVERS),
    (0.5, "set key 0"),
    (1.0, "drive 0 0 0 1"),
    (2.0, "drive 0 0 0 2"),
    (3.0, "drive 0 0 0 3"),
    (4.0, "drive 0 0 0 4"),
    (5.0, "drive 0 0 0 r"),
    (6.0, "drive 0 0 0 n"),
    (7.0, "set front 1"),
    (8.0, "set low 1"),
    (9.0, "set low 0"),
    (9.5, "set front 0"),
    (10.0, "set handbrake 1"),
    (11.0, "set handbrake 0"),
    (12.0, PEDALS),
    (13.0, "drive 0 1 0 n"),
    (14.0, "drive 0 0 1 n"),
    (15.0, "drive 0 0 0 n"),
    (16.0, "end"),
)
PARKED = {"WORMWOOD_VEHICLES": "uaz469:weathered:8,-6,-90"}
DRIVES = {
    "drive_meadow": (MEADOW, PARKED),
    "drive_meadow_wet": (MEADOW, dict(PARKED, **SOAKED)),
    "dash_needles": (NEEDLES, PARKED),
    "dash_controls": (CONTROLS, PARKED),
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
