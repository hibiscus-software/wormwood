# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Renders the garment test: a worn garment, on and removed.

Run headless:

    blender --background --factory-startup --python garment.py -- \
        <name a> <name b> <repo root> <output dir>

`a` and `b` are two test characters converted with a garment (presets with
`outfits`). Their .glb holds the garment as `Outfit_LOD*` and the body
faces it covers as `<Part>_under_LOD*`. The sheet
`<output dir>/garment.png` shows, left to right:

  1. `a` with the garment on and the covered body faces switched off;
  2. `a` with the garment on over the whole body (does the body show
     through where nothing is switched off?);
  3. `a` with the garment removed: the whole body;
  4. `b` with the garment on, as 1.

Top row the whole figure, bottom row the trunk.
"""

import json
import os
import sys

import bpy
import numpy as np
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import convert  # noqa: E402
import review  # noqa: E402

TILE = 768
SAMPLES = 128


def log(message):
    print(f"[wormwood] {message}", flush=True)


def show(garment, covered):
    """Switches the garment and the body faces it covers on or off."""
    for obj in bpy.data.objects:
        base = obj.name.split(".")[0]
        if not base.endswith("_LOD0"):
            continue
        if base.startswith("Outfit_"):
            obj.hide_render = not garment
        elif "_under_" in base:
            obj.hide_render = not covered


def main():
    a, b, root, out_dir = sys.argv[sys.argv.index("--") + 1 :][:4]
    work = os.path.join(root, "assets", "source", "metahuman", "garment")
    os.makedirs(work, exist_ok=True)
    os.makedirs(out_dir, exist_ok=True)
    review.SIZE, review.SAMPLES = TILE, SAMPLES

    columns = []
    for name, states in (
        (a, (("on", True, False), ("on_whole_body", True, True), ("removed", False, True))),
        (b, (("on", True, False),)),
    ):
        with open(os.path.join(root, "tools", "metahuman", "presets", f"{name}.json")) as handle:
            preset = json.load(handle)
        views = review.stage(root, preset)
        review.subsurface(False)
        figure = views["09_full_body"]
        middle = figure[1]
        trunk = (middle + Vector((0.55, -1.75, 0.35)), middle + Vector((0.0, 0.0, 0.22)), 60)
        for label, garment, covered in states:
            show(garment, covered)
            tiles = []
            for row, view in (("figure", figure), ("trunk", trunk)):
                path = os.path.join(work, f"{name}_{label}_{row}.png")
                review.shoot(view, path)
                tiles.append(convert.read_pixels(path))
            # Rows of an image run bottom up.
            columns.append(np.concatenate(tiles[::-1], axis=0))
            log(f"{name} {label}")
    convert.write_pixels(np.concatenate(columns, axis=1), os.path.join(out_dir, "garment.png"))
    log("rendered garment.png")


if __name__ == "__main__":
    main()
