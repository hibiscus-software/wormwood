# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Checks what a change of skin tone and eye colour changes in a character.

Run headless:

    blender --background --factory-startup --python colour.py -- \
        <name a> <name b> <repo root> <output dir>

`a` and `b` are the same character built twice, `b` with another skin tone
and eye colour. Both must be converted. The script answers three things
from their texture sources (`assets/source/metahuman/<name>/textures/`):

  maps    which maps differ at all between the two;
  eyes    where the eye colour map differs (iris, white), and how closely
          the iris of `b` is the iris of `a` put through a colour ramp;
  skin    whether the body of `a` can be tinted to go with the head of
          `b`: a colour ramp per channel is learnt from the two heads only
          (as the engine could from any head) and applied to the body of
          `a`; the result is compared with the body Unreal built for `b`.

The tinted body is kept as `<b>/tint/body_BaseColor.png`, the numbers as
`colour/colour_report.json`, both under `assets/source/metahuman/`. A sheet
goes to `<output dir>/colour_variation.png`: columns `a`, `b`, and `b`
wearing the tinted body of `a`; rows bust, eyes and hand.
"""

import json
import os
import sys

import bpy
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import convert  # noqa: E402
import review  # noqa: E402

TILE = 768
SAMPLES = 128
# Radii in the eye map's texture space, from its centre.
PUPIL, IRIS = 0.04, 0.155
ROWS = ("bust", "05_eyes", "08_hand")


def log(message):
    print(f"[wormwood] {message}", flush=True)


def colour(root, name, stem):
    """A colour map as stored (sRGB values, 0..1), full size."""
    path = os.path.join(root, "assets", "source", "metahuman", name, "textures", f"{stem}.png")
    return convert.read_pixels(path)[..., :3].astype(np.float64)


def thin(image, size=1024):
    """Every n-th texel, enough for statistics."""
    step = max(image.shape[0] // size, 1)
    return image[::step, ::step]


def steps(a, b, mask=None):
    """How far two colour maps are apart, in 8-bit steps."""
    apart = np.abs(a - b).max(axis=-1) * 255.0
    if mask is not None:
        apart = apart[mask]
    return {
        "mean": round(float(apart.mean()), 2),
        "p95": round(float(np.percentile(apart, 95)), 1),
        "p99": round(float(np.percentile(apart, 99)), 1),
        "over_16": round(float((apart > 16).mean()), 4),
    }


def skin_mask(image):
    """Texels that are bare skin: clearly redder than green, greener than blue."""
    red, green, blue = image[..., 0], image[..., 1], image[..., 2]
    return (red > green * 1.12) & (green > blue * 1.02) & (red > 0.45)


def learn_ramp(source, target, mask):
    """Per channel, the value `target` has where `source` has each 8-bit value."""
    ramp = np.zeros((256, 3))
    for channel in range(3):
        index = np.round(source[..., channel][mask] * 255).astype(np.int64)
        total = np.bincount(index, weights=target[..., channel][mask], minlength=256)
        count = np.bincount(index, minlength=256)
        known = np.nonzero(count > 20)[0]
        ramp[:, channel] = np.interp(np.arange(256), known, total[known] / count[known])
    return ramp


def apply_ramp(image, ramp):
    index = np.round(np.clip(image, 0.0, 1.0) * 255).astype(np.int64)
    return np.stack([ramp[index[..., c], c] for c in range(3)], axis=-1)


def changed_maps(root, a, b, stems):
    result = {}
    for stem in stems:
        first, second = thin(colour(root, a, stem)), thin(colour(root, b, stem))
        result[stem] = (
            steps(first, second) if first.shape == second.shape else "different size"
        )
    return result


def eyes(root, a, b):
    first, second = thin(colour(root, a, "eye_BaseColor")), thin(colour(root, b, "eye_BaseColor"))
    size = first.shape[0]
    rows, columns = np.mgrid[0:size, 0:size]
    radius = np.hypot(rows / size - 0.5, columns / size - 0.5)
    iris = (radius > PUPIL) & (radius < IRIS)
    white = radius > IRIS * 1.25
    # The iris of `b` from the brightness of the iris of `a`: one grey
    # pattern and a colour ramp, which is what a material parameter can do.
    grey = np.repeat(first.mean(axis=-1, keepdims=True), 3, axis=-1)
    ramp = learn_ramp(grey, second, iris)
    return {
        "iris_share_of_map": round(float(iris.mean()), 3),
        "iris": steps(first, second, iris),
        "white": steps(first, second, white),
        "mean_iris": {
            a: [round(float(v) * 255) for v in first[iris].mean(axis=0)],
            b: [round(float(v) * 255) for v in second[iris].mean(axis=0)],
        },
        "mean_white": {
            a: [round(float(v) * 255) for v in first[white].mean(axis=0)],
            b: [round(float(v) * 255) for v in second[white].mean(axis=0)],
        },
        "iris_from_grey_pattern_and_ramp": steps(apply_ramp(grey, ramp), second, iris),
    }


def skin(root, a, b, tinted_path):
    head_a, head_b = colour(root, a, "head_BaseColor"), colour(root, b, "head_BaseColor")
    body_a, body_b = colour(root, a, "body_BaseColor"), colour(root, b, "body_BaseColor")
    small_a, small_b = thin(head_a), thin(head_b)
    ramp = learn_ramp(small_a, small_b, skin_mask(small_a))
    tinted = apply_ramp(body_a, ramp)
    os.makedirs(os.path.dirname(tinted_path), exist_ok=True)
    alpha = np.ones((*tinted.shape[:2], 1))
    convert.write_pixels(np.concatenate([tinted, alpha], axis=-1), tinted_path)

    mask = skin_mask(thin(body_a))
    result = {
        "body_untinted": steps(thin(body_a), thin(body_b), mask),
        "body_tinted_by_head_ramp": steps(thin(tinted), thin(body_b), mask),
    }
    for name, head, body in ((a, head_a, body_a), (b, head_b, body_b)):
        result[f"mean_skin_{name}"] = {
            "head": [round(float(v) * 255) for v in thin(head)[skin_mask(small_a)].mean(axis=0)],
            "body": [round(float(v) * 255) for v in thin(body)[mask].mean(axis=0)],
        }
    return result


def render_sheet(root, a, b, tinted_path, work, out_file):
    review.SIZE, review.SAMPLES = TILE, SAMPLES
    columns = []
    for label, name, swap in (
        ("a", a, None),
        ("b", b, None),
        ("b_tinted", b, {"body_BaseColor": tinted_path}),
    ):
        with open(os.path.join(root, "tools", "metahuman", "presets", f"{name}.json")) as handle:
            preset = json.load(handle)
        views = review.stage(root, preset, swap)
        review.subsurface(True)
        review.close_skin()
        tiles = []
        for row in ROWS:
            path = os.path.join(work, f"{label}_{row}.png")
            review.shoot(views[row], path)
            tiles.append(convert.read_pixels(path))
        # Rows of an image run bottom up.
        columns.append(np.concatenate(tiles[::-1], axis=0))
    convert.write_pixels(np.concatenate(columns, axis=1), out_file)


def main():
    a, b, root, out_dir = sys.argv[sys.argv.index("--") + 1 :][:4]
    work = os.path.join(root, "assets", "source", "metahuman", "colour")
    os.makedirs(work, exist_ok=True)
    os.makedirs(out_dir, exist_ok=True)
    tinted_path = os.path.join(
        root, "assets", "source", "metahuman", b, "tint", "body_BaseColor.png"
    )

    report = {
        "a": a,
        "b": b,
        "maps": changed_maps(
            root,
            a,
            b,
            [
                "head_BaseColor", "head_Normal", "head_ORM", "head_Scatter",
                "body_BaseColor", "body_Normal", "body_ORM", "body_Scatter",
                "eye_BaseColor", "eye_Normal", "teeth_BaseColor", "teeth_Normal",
                "lashes_BaseColor", "hair_BaseColor", "brows_BaseColor",
            ],
        ),
        "eyes": eyes(root, a, b),
        "skin": skin(root, a, b, tinted_path),
    }
    with open(os.path.join(work, "colour_report.json"), "w", encoding="utf-8") as handle:
        json.dump(report, handle, indent=2)
    log(json.dumps(report, indent=2))

    render_sheet(root, a, b, tinted_path, work, os.path.join(out_dir, "colour_variation.png"))
    log("rendered colour_variation.png")


if __name__ == "__main__":
    main()
