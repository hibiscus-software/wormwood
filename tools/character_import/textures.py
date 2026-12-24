# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""The maps of a character, taken out of its source files.

They are written as PNG to `assets/source/characters/<name>/textures/`
under the names the materials of the part files carry, where
`tools/compress_textures` finds them (`assets/textures/compress.ron`) and
turns them into the tiered KTX2 files the engine loads. A map the source
holds ready is copied out as it is, but for the texels it leaves unpainted
(`padded`); the few the engine needs otherwise are made here.

Runs inside Blender (bpy), which reads and writes the images.
"""

import hashlib
import os

import bpy
import numpy as np


def _png_has_alpha(data):
    """Whether a PNG stores an alpha channel (colour type 4 or 6)."""
    return data[:8] == b"\x89PNG\r\n\x1a\n" and data[25] in (4, 6)


def _load(path):
    """The pixels of an image as stored, (height, width, 4) in 0..1."""
    image = bpy.data.images.load(path)
    image.colorspace_settings.name = "Non-Color"
    width, height = image.size
    pixels = np.empty(width * height * 4, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    bpy.data.images.remove(image)
    return pixels.reshape(height, width, 4)


def padded(pixels):
    """Fills the texels a map leaves unpainted (alpha 0) from the painted
    ones around them, (height, width, 3).

    A layout cut into many pieces leaves gaps between them. Left black,
    the gaps darken every edge of every piece as soon as the map is
    averaged down (the lower tiers and mips), and show through wherever a
    reduced triangle reaches across one. Filled by push-pull: the painted
    texels are averaged down level by level until nothing is empty, then
    each empty texel takes the value of the first level that has one.
    """
    weight = (pixels[:, :, 3] > 0.5).astype(np.float32)
    levels = [(pixels[:, :, :3] * weight[:, :, None], weight)]
    while min(levels[-1][1].shape) > 1:
        colour, weight = levels[-1]
        rows, columns = colour.shape[0] // 2, colour.shape[1] // 2
        colour = colour[: rows * 2, : columns * 2].reshape(rows, 2, columns, 2, 3).sum(axis=(1, 3))
        weight = weight[: rows * 2, : columns * 2].reshape(rows, 2, columns, 2).sum(axis=(1, 3))
        levels.append((colour, weight))
    colour, weight = levels[-1]
    fill = np.broadcast_to(colour.sum(axis=(0, 1)) / max(float(weight.sum()), 1e-6), colour.shape)
    for colour, weight in reversed(levels):
        rows, columns = weight.shape
        wide = np.repeat(np.repeat(fill, 2, axis=0), 2, axis=1) if fill.shape != colour.shape else fill
        wide = np.pad(wide, ((0, max(0, rows - wide.shape[0])), (0, max(0, columns - wide.shape[1])), (0, 0)), "edge")
        value = colour / np.maximum(weight, 1e-6)[:, :, None]
        fill = np.where((weight > 0.0)[:, :, None], value, wide[:rows, :columns])
    return fill


def copy(glb, texture, path):
    """A map of the source as it is, its unpainted texels filled in."""
    data, kind = glb.image(texture)
    if kind != "image/png":
        raise SystemExit(f"{glb.path}: texture {texture} is {kind}, a PNG was expected")
    # What the file was made from, so a second run does not make it again.
    mark = hashlib.sha256(data).hexdigest()
    note = path + ".from"
    if os.path.isfile(path) and os.path.isfile(note):
        with open(note, encoding="utf-8") as handle:
            if handle.read() == mark:
                return
    with open(path, "wb") as handle:
        handle.write(data)
    if _png_has_alpha(data):
        pixels = _load(path)
        if (pixels[:, :, 3] < 0.5).any():
            save(padded(pixels), pixels.shape[1], pixels.shape[0], path)
    with open(note, "w", encoding="utf-8") as handle:
        handle.write(mark)


def save(pixels, width, height, path):
    """Writes (height, width, 3) values in 0..1, bottom row first, as a
    PNG, as they are."""
    image = bpy.data.images.new("map", width, height, alpha=False)
    image.colorspace_settings.name = "Non-Color"
    rgba = np.ones((height, width, 4), dtype=np.float32)
    rgba[:, :, :3] = pixels
    image.pixels.foreach_set(rgba.ravel())
    image.filepath_raw = path
    image.file_format = "PNG"
    image.save()
    bpy.data.images.remove(image)


def flattened_normal(glb, texture, scale, path):
    """A normal map with its strength (glTF's `normalTexture.scale`, which
    the engine's material does not have) worked into the map."""
    data, _ = glb.image(texture)
    with open(path, "wb") as handle:
        handle.write(data)
    pixels = _load(path)
    height, width = pixels.shape[:2]
    normal = pixels[:, :, :3] * 2.0 - 1.0
    normal[:, :, :2] *= scale
    normal /= np.maximum(np.linalg.norm(normal, axis=2, keepdims=True), 1e-6)
    save(normal * 0.5 + 0.5, width, height, path)


def flat(value, path, size=16):
    """A map that is one value everywhere."""
    save(np.full((size, size, 3), value, dtype=np.float32), size, size, path)
