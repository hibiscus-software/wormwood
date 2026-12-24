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
    return script


FILMS = {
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
