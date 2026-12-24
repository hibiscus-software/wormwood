# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Makes the films of stage 18 (`docs/screenshots/18/`): picking up at
three stances, both packs worn, and the sprint to empty stamina under
three loads, each on the bodies and from the views the handoff asks for.

    python tools/film/stage18.py [--exe <game>] [--blender <blender>]

It runs `film.py` once for each; see there for what is needed.
"""

import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "docs", "screenshots", "18")
BODIES = ("char_male_01", "pilot_female")
SIZE = ("--size", "1920x1080", "--display", "borderless")


def film(names, *options, **variables):
    command = [sys.executable, os.path.join(HERE, "film.py"), OUT, *names, *SIZE]
    command += [*options, *sys.argv[1:]]
    subprocess.run(command, env=dict(os.environ, **variables), check=True)


def main():
    for body in BODIES:
        film(
            ("pick_up", "pick_up_crouch", "pick_up_prone"),
            "--character",
            body,
            WORMWOOD_ITEMS="MED_DRESS_IPP1",
        )
    with tempfile.TemporaryDirectory() as scratch:
        for pack, tag in (("GEAR_PACK_RD54", "rd54"), ("GEAR_PACK_BB102", "bb102")):
            script = os.path.join(scratch, f"{tag}.txt")
            with open(script, "w") as file:
                file.write(f"5 give {pack}\n")
            for body in BODIES:
                film(
                    ("pack",),
                    "--character",
                    body,
                    "--tag",
                    tag,
                    "--view",
                    "free_fly",
                    WORMWOOD_GEAR_SCRIPT=script,
                )
    for load in (0, 30, 45):
        film(
            ("stamina",),
            "--tag",
            f"{load}kg",
            "--view",
            "first_person",
            WORMWOOD_BALLAST=str(load),
        )


main()
