#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes a PLACEHOLDER for the land far round a map: a coarse height raster
and a coarse ground colour raster for the 64 km square the flight ring will
be, for the far terrain's rings to draw (handoff M5).

THIS IS NOT THE MAP. Nothing here was designed: the hills, the woods and the
fields are noise, shaped only so that the land meets the slice's own heights
at its edge and the Tysna's valley runs on to east and west. Handoff M6
replaces both rasters with the big map's own. `far.json` says so too.

Conventions (the engine's): metres, +X east, +Z south, +Y up, Y = 0 the
Tysna's surface. The rasters are north-up, 2001 samples a side, 32 m apart,
the first at (-32000, -32000): sample (col, row) is the land at
(-32000 + 32 col, -32000 + 32 row). The colour is sRGB.

Usage: gen_far_placeholder.py <map directory>   (assets/maps/slice01)
Needs numpy and Pillow.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

SEED = 0xFA4001
CELL = 32.0  # metres between samples
N = 2001  # samples a side: 64 km
FIRST = -32000.0  # the first sample, on both axes
BLEND = 2500.0  # the slice's edge heights give way to the noise over this, metres

# Ground colours, sRGB: mid-October in Polesia, under haze. Chosen by eye
# from the art direction's palette, not measured against the ground shader.
MEADOW = (104, 103, 66)
WET_MEADOW = (86, 92, 58)
FIELD_STUBBLE = (140, 126, 84)
FIELD_PLOUGHED = (84, 70, 54)
PINE = (44, 58, 40)
MIXED = (88, 86, 46)
WATER = (38, 44, 42)
SAND = (150, 140, 110)
BUILT = (112, 108, 100)

# The slice's land use classes, in the order of its raster's values.
SLICE_COLOURS = [MEADOW, PINE, MIXED, FIELD_STUBBLE, BUILT, BUILT, WET_MEADOW,
                 WET_MEADOW, WATER, SAND, WATER, BUILT]


def smoothstep(edge0, edge1, x):
    t = np.clip((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def value_noise(rng, wavelength):
    """Smooth noise over the square, 0 to 1, with features `wavelength` metres
    across."""
    cells = max(int(round((N - 1) * CELL / wavelength)), 1)
    lattice = rng.random((cells + 1, cells + 1))
    t = np.linspace(0.0, cells, N)
    i = np.minimum(t.astype(int), cells - 1)
    f = t - i
    f = f * f * (3.0 - 2.0 * f)
    fx, fz = f[None, :], f[:, None]
    top = lattice[np.ix_(i, i)] * (1 - fx) + lattice[np.ix_(i, i + 1)] * fx
    bottom = lattice[np.ix_(i + 1, i)] * (1 - fx) + lattice[np.ix_(i + 1, i + 1)] * fx
    return top * (1 - fz) + bottom * fz


def fbm(rng, wavelengths, weights):
    total = sum(w * value_noise(rng, wl) for wl, w in zip(wavelengths, weights))
    return total / sum(weights)


def river_z(x, west, east):
    """Z of the Tysna's centre line at each X: the slice's own ends carried on
    west and east, wandering more the further out."""
    (wx, wz, wslope), (ex, ez, eslope) = west, east
    out = np.where(x < wx, wx - x, np.where(x > ex, x - ex, 0.0))
    z0 = np.where(x < wx, wz, ez)
    slope = np.where(x < wx, -wslope, eslope)
    ramp = 1.0 - np.exp(-out / 2000.0)
    return (z0 + slope * out * np.exp(-out / 1500.0)
            + ramp * (900.0 * np.sin(out / 2300.0) + 2500.0 * np.sin(out / 9100.0 + 0.7)))


def main(folder):
    slice_def = json.loads((folder / "slice01.json").read_text())
    water = json.loads((folder / "water.json").read_text())
    side = slice_def["height"]["side"]
    low, high = slice_def["height"]["min_m"], slice_def["height"]["max_m"]
    x0, z0 = slice_def["origin_xz"]
    size = (side - 1) * slice_def["height"]["spacing_m"]
    slice_heights = (np.asarray(Image.open(folder / slice_def["height"]["file"]),
                                dtype=np.float64) / 65535.0 * (high - low) + low)
    land_use = np.asarray(Image.open(folder / slice_def["landuse"]["file"]))

    rng = np.random.default_rng(SEED)
    axis = FIRST + CELL * np.arange(N)
    x, z = np.meshgrid(axis, axis)

    # The Tysna beyond the slice: where it enters and leaves, and its
    # heading there (dz/dx).
    centre = water["river"]["centre"]
    (ax, az, _), (bx, bz, _) = centre[0], centre[1]
    (cx, cz, _), (dx, dz, _) = centre[-2], centre[-1]
    line = river_z(x, (ax, az, (bz - az) / (bx - ax)), (dx, dz, (dz - cz) / (dx - cx)))
    from_river = np.abs(z - line)

    # The land: low hills, a flood plain along the river, its channel.
    hills = 3.0 + 26.0 * fbm(rng, [9000.0, 4200.0, 1700.0, 600.0], [1.0, 0.6, 0.3, 0.12])
    plain = 1.0 - smoothstep(250.0, 1100.0, from_river)
    channel = 1.0 - smoothstep(30.0, 70.0, from_river)
    noise = np.maximum(hills * (1.0 - 0.9 * plain) + 1.6 * plain, 0.8)
    noise = noise * (1.0 - channel) - 1.5 * channel

    # The slice's own edge heights carried outward, and how far outside the
    # slice each sample lies.
    col = np.clip(np.rint(x - x0), 0, side - 1).astype(int)
    row = np.clip(np.rint(z - z0), 0, side - 1).astype(int)
    carried = slice_heights[row, col]
    outside = np.hypot(np.maximum(np.maximum(x0 - x, x - (x0 + size)), 0.0),
                       np.maximum(np.maximum(z0 - z, z - (z0 + size)), 0.0))
    share = smoothstep(0.0, BLEND, outside)
    heights = carried * (1.0 - share) + noise * share

    # What grows on it.
    wood = fbm(rng, [5200.0, 2100.0, 700.0], [1.0, 0.6, 0.25])
    pine = fbm(rng, [3100.0, 900.0], [1.0, 0.4])
    tilled = fbm(rng, [3800.0, 1300.0], [1.0, 0.5])
    plots = value_noise(rng, 420.0)
    colour = np.empty((N, N, 3))
    colour[:] = MEADOW
    is_field = (tilled > 0.56) & (heights > 5.0)
    colour[is_field & (plots > 0.5)] = FIELD_STUBBLE
    colour[is_field & (plots <= 0.5)] = FIELD_PLOUGHED
    is_wood = (wood > 0.5) & (plain < 0.6)
    colour[is_wood & (pine > 0.5)] = PINE
    colour[is_wood & (pine <= 0.5)] = MIXED
    colour[(plain > 0.5) & ~is_wood] = WET_MEADOW
    colour[channel > 0.5] = WATER
    # Within the slice, its own land use; round it, meadow, as the apron is.
    inside = outside == 0.0
    classes = land_use[np.clip(row, 0, land_use.shape[0] - 1), np.clip(col, 0, land_use.shape[1] - 1)]
    own = np.asarray(SLICE_COLOURS, dtype=np.float64)[np.minimum(classes, len(SLICE_COLOURS) - 1)]
    near = 1.0 - smoothstep(600.0, 1600.0, outside)
    colour = colour * (1.0 - near[..., None]) + np.asarray(MEADOW) * near[..., None]
    colour[inside] = own[inside]
    # A little unevenness, so a field is not one flat tone.
    colour *= (0.92 + 0.16 * value_noise(rng, 180.0))[..., None]

    floor, ceiling = np.floor(heights.min()) - 1.0, np.ceil(heights.max()) + 1.0
    encoded = np.rint((heights - floor) / (ceiling - floor) * 65535.0).astype(np.uint16)
    Image.fromarray(encoded).save(folder / "far_height.png")
    Image.fromarray(np.clip(np.rint(colour), 0, 255).astype(np.uint8), "RGB").save(
        folder / "far_colour.png")
    (folder / "far.json").write_text(json.dumps({
        "placeholder": True,
        "note": "PLACEHOLDER, not the map: noise from tools/map/gen_far_placeholder.py, "
                "shaped to meet slice01 at its edge. Handoff M6 replaces it.",
        "seed": SEED,
        "origin_xz": [FIRST, FIRST],
        "side": N,
        "cell_m": CELL,
        "height": {
            "file": "far_height.png",
            "format": "16-bit grey PNG",
            "min_m": float(floor),
            "max_m": float(ceiling),
            "decode": "y = min_m + value / 65535 * (max_m - min_m)",
        },
        "colour": {"file": "far_colour.png", "format": "8-bit sRGB PNG"},
    }, indent=1) + "\n")
    print(f"far placeholder: {N} x {N} at {CELL:.0f} m, heights {heights.min():.1f} to "
          f"{heights.max():.1f} m; wood {is_wood.mean():.0%}, fields {is_field.mean():.0%}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(Path(sys.argv[1]))
