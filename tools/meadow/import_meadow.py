#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Brings the meadow plant model into the project.

Usage: python -I tools/meadow/import_meadow.py [path to grass.glb]
Needs numpy and Pillow.

The model is "grass" by Georgeous on Sketchfab (licence "Free Standard",
not CC0; see `CLAUDE.md`, Textures). It is one file: a sample meadow of 85
cards of eight kinds on one 2048 sheet, and nine cards of tall seeding
grass on a 1024 sheet. Every card of a kind is the same card, turned.

  * The file is kept, untouched, as `assets/source/meadow/grass.glb`
    (gitignored). Given a path, it is copied there first.
  * Eleven pieces go to `assets/models/meadow/<piece>.gltf` with their
    `.bin`: the eight kinds and three tall ones, each a pair of cards that
    cross. The node transforms are applied (metres, +Y up), the origin is
    the middle of the base on the ground, the second UV set is dropped and
    no image is linked. The first card's triangles come first, so the
    first half of a piece is a piece. The material names its maps in
    `extras` (`base_color`, `normal`, `pack`: file stems, and `layer`:
    which layer of those arrays), bound by the engine from
    `assets/textures/meadow/<stem>.<tier>.ktx2`.
  * The maps go to `assets/source/meadow/maps/` as PNG, both sheets 2048
    square (the tall grass's is enlarged; an array's layers are one size):
    `<sheet>_colour` (with alpha), `<sheet>_normal`, and three made here,
    which the model does not have: `<sheet>_keep` (petals and seed heads,
    which keep their own colour when the rest is tinted to the grass),
    `<sheet>_occlusion` (a ramp from the base of a plant to its tip) and
    `<sheet>_translucency` (leaves and petals let light through, stems
    less). Roughness is one number (0.8) in the material, not a map.
  * `assets/models/meadow/CREDITS.md` is written with every piece's
    triangle count and size.

Then run `cargo run -p compress_textures --release -- --job "meadow_*"`.
"""
import io
import json
import shutil
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets" / "source" / "meadow"
MODELS = ROOT / "assets" / "models" / "meadow"

AUTHOR = "Georgeous (https://sketchfab.com/intice184)"
LINK = "https://sketchfab.com/3d-models/grass-674d42354f6348a7a85fc06a7f004db5"
LICENCE = "Sketchfab Free Standard (https://sketchfab.com/licenses)"

SIDE = 2048  # both sheets, as written
ROUGHNESS = 0.8
ALPHA_CUTOFF = 0.4

# The sheets, in the order of their layers in the texture arrays (the
# compressor stacks them by name), with the mesh of the model that uses each.
SHEETS = ["base", "reeds"]
MESH_OF = {"base": "GrassBase", "reeds": "Grass_Reeds"}

# The kinds: piece name, sheet, and the corner of the sheet's grid its cards'
# UVs start in (column, row from the top of the image, where the roots are).
# The base sheet is 2 columns by 4 rows; the tall grass's sheet holds one
# whole plant and its two halves.
KINDS = [
    ("leafy_grass", "base", (0, 0)),
    ("yellow_flowers", "base", (1, 0)),
    ("fine_grass", "base", (0, 1)),
    ("white_blue_flowers", "base", (1, 1)),
    ("bent_grass", "base", (0, 2)),
    ("poppies", "base", (1, 2)),
    ("dry_stems", "base", (0, 3)),
    ("seed_stems", "base", (1, 3)),
    ("tall_whole", "reeds", "whole"),
    ("tall_left", "reeds", "left"),
    ("tall_right", "reeds", "right"),
]
FLOWER_CELLS = [(1, 0), (1, 1), (1, 2)]


# --------------------------------------------------------------------------
# The file
# --------------------------------------------------------------------------

def read_glb(path: Path):
    data = path.read_bytes()
    magic, version, length = struct.unpack_from("<III", data, 0)
    if magic != 0x46546C67 or version != 2:
        raise SystemExit(f"{path}: not a glTF 2 binary")
    chunks, at = [], 12
    while at < length:
        size, _kind = struct.unpack_from("<II", data, at)
        chunks.append(data[at + 8: at + 8 + size])
        at += 8 + size
    return json.loads(chunks[0]), chunks[1]


def accessor(gltf, blob, index):
    acc = gltf["accessors"][index]
    view = gltf["bufferViews"][acc["bufferView"]]
    kind = {5126: np.float32, 5125: np.uint32, 5123: np.uint16}[acc["componentType"]]
    width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[acc["type"]]
    start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
    size = np.dtype(kind).itemsize * width
    stride = view.get("byteStride", size)
    rows = np.frombuffer(blob, np.uint8, stride * (acc["count"] - 1) + size, start)
    rows = np.lib.stride_tricks.as_strided(rows, (acc["count"], size), (stride, 1))
    return np.ascontiguousarray(rows).view(kind).reshape(acc["count"], width)


def image(gltf, blob, texture_info):
    source = gltf["textures"][texture_info["index"]]["source"]
    view = gltf["bufferViews"][gltf["images"][source]["bufferView"]]
    start = view.get("byteOffset", 0)
    return Image.open(io.BytesIO(blob[start: start + view["byteLength"]]))


def world_matrices(gltf):
    """Every node's matrix in the scene, from its parents'."""
    def local(node):
        if "matrix" in node:
            return np.array(node["matrix"], float).reshape(4, 4).T
        if any(key in node for key in ("translation", "rotation", "scale")):
            raise SystemExit("a node with translation, rotation or scale: not handled")
        return np.eye(4)

    out = {}

    def walk(index, parent):
        out[index] = parent @ local(gltf["nodes"][index])
        for child in gltf["nodes"][index].get("children", []):
            walk(child, out[index])

    for root in gltf["scenes"][gltf.get("scene", 0)]["nodes"]:
        walk(root, np.eye(4))
    return out


# --------------------------------------------------------------------------
# Cards and pieces
# --------------------------------------------------------------------------

class Card:
    """One connected card of a mesh, in the scene's space."""

    def __init__(self, position, normal, uv, triangles):
        used = np.unique(triangles)
        renumber = np.full(len(position), -1)
        renumber[used] = np.arange(len(used))
        self.position, self.normal, self.uv = position[used], normal[used], uv[used]
        self.triangles = renumber[triangles]
        low = self.position[:, 1] < self.position[:, 1].min() + 0.1 * np.ptp(self.position[:, 1])
        self.base = self.position[low][:, [0, 2]].mean(axis=0)
        # The way the card faces, level: the least spread of its plan.
        plan = self.position[:, [0, 2]] - self.position[:, [0, 2]].mean(axis=0)
        self.facing = np.linalg.svd(plan, full_matrices=False)[2][-1]
        self.uv_min, self.uv_max = self.uv.min(axis=0), self.uv.max(axis=0)

    def turned(self, quarter_turns):
        """A copy turned about its base."""
        angle = quarter_turns * np.pi / 2
        c, s = np.cos(angle), np.sin(angle)
        turn = np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
        origin = np.array([self.base[0], 0.0, self.base[1]])
        return Card((self.position - origin) @ turn.T + origin, self.normal @ turn.T, self.uv, self.triangles)


def cards_of(gltf, blob, matrices, name):
    """The connected cards of the mesh whose name holds `name`."""
    for index, node in enumerate(gltf["nodes"]):
        if "mesh" in node and node["name"].endswith(f"{name}_0"):
            break
    else:
        raise SystemExit(f"no mesh named {name}")
    primitive = gltf["meshes"][node["mesh"]]["primitives"][0]
    attributes = primitive["attributes"]
    matrix = matrices[index]
    position = accessor(gltf, blob, attributes["POSITION"]).astype(float) @ matrix[:3, :3].T + matrix[:3, 3]
    normal = accessor(gltf, blob, attributes["NORMAL"]).astype(float) @ np.linalg.inv(matrix[:3, :3])
    normal /= np.linalg.norm(normal, axis=1, keepdims=True)
    uv = accessor(gltf, blob, attributes["TEXCOORD_0"]).astype(float)
    triangles = accessor(gltf, blob, primitive["indices"]).reshape(-1, 3).astype(int)

    # Vertices at one place are one vertex for finding what hangs together.
    group = np.arange(len(position))

    def find(v):
        while group[v] != v:
            group[v] = group[group[v]]
            v = group[v]
        return v

    seen = {}
    for v, key in enumerate(map(tuple, np.round(position, 4))):
        if key in seen:
            group[find(v)] = find(seen[key])
        else:
            seen[key] = v
    for a, b, c in triangles:
        group[find(b)] = find(a)
        group[find(c)] = find(a)
    roots = np.array([find(v) for v in range(len(position))])
    material = gltf["materials"][primitive["material"]]
    cards = [Card(position, normal, uv, triangles[roots[triangles[:, 0]] == root])
             for root in np.unique(roots[triangles[:, 0]])]
    return cards, material


def of_kind(cards, sheet, where):
    """The cards whose UVs lie in a kind's part of the sheet."""
    if sheet == "base":
        column, row = where
        return [c for c in cards
                if int(c.uv_min[0] + 0.02 > 0.5) == column and int((c.uv_min[1] + 0.02) * 4) == row]
    width = [c.uv_max[0] - c.uv_min[0] for c in cards]
    return [c for c, w in zip(cards, width)
            if (where == "whole" and w > 0.8) or (where == "left" and w <= 0.8 and c.uv_min[0] < 0.3)
            or (where == "right" and w <= 0.8 and c.uv_min[0] >= 0.3)]


def best_pair(cards):
    """Two cards of a kind standing as a cross: the model's own nearest to a
    right angle on one spot or, where it has none, its middling card twice."""
    best = None
    for i, a in enumerate(cards):
        for b in cards[i + 1:]:
            apart = np.linalg.norm(a.base - b.base)
            square = 1.0 - abs(float(a.facing @ b.facing))  # 1 at a right angle
            score = apart + 0.5 * (1.0 - square)
            if apart < 0.35 and square > 0.5 and (best is None or score < best[0]):
                best = (score, a, b)
    if best:
        return best[1], best[2], "the model's own cross"
    by_size = sorted(cards, key=lambda c: len(c.triangles) * 1000 + np.ptp(c.position[:, 1]))
    card = by_size[len(by_size) // 2]
    return card, card.turned(1), "one card and its copy a quarter turn round"


def tangents(card):
    """Per vertex: the way U runs along the card, and the sign that makes
    the bitangent run up the image (towards the roots; the sheets are
    stored roots up)."""
    out = np.zeros((len(card.position), 4))
    for tri in card.triangles:
        p, t = card.position[tri], card.uv[tri]
        e1, e2, d1, d2 = p[1] - p[0], p[2] - p[0], t[1] - t[0], t[2] - t[0]
        det = d1[0] * d2[1] - d2[0] * d1[1]
        if abs(det) < 1e-12:
            continue
        along_u = (e1 * d2[1] - e2 * d1[1]) / det
        along_v = (e2 * d1[0] - e1 * d2[0]) / det
        for v in tri:
            out[v, :3] += along_u
            n = card.normal[v]
            # glTF: bitangent = cross(normal, tangent) * w, and it runs with -V here.
            out[v, 3] += np.sign(np.cross(n, along_u) @ -along_v)
    n = card.normal
    t = out[:, :3] - n * np.einsum("ij,ij->i", out[:, :3], n)[:, None]
    t /= np.maximum(np.linalg.norm(t, axis=1, keepdims=True), 1e-9)
    return np.column_stack([t, np.where(out[:, 3] < 0, -1.0, 1.0)])


def write_piece(name, sheet, pair, cutoff):
    """Writes a piece. Returns (triangles, size, vertices)."""
    origin = 0.5 * (pair[0].base + pair[1].base)
    shift = np.array([origin[0], 0.0, origin[1]])
    position, normal, tangent, uv, index, start = [], [], [], [], [], 0
    for card in pair:
        position.append(card.position - shift)
        normal.append(card.normal)
        tangent.append(tangents(card))
        uv.append(card.uv)
        index.append(card.triangles + start)
        start += len(card.position)
    position, normal, tangent, uv = (np.vstack(a).astype("<f4") for a in (position, normal, tangent, uv))
    index = np.vstack(index).astype("<u2").ravel()

    parts = [index.tobytes(), position.tobytes(), normal.tobytes(), tangent.tobytes(), uv.tobytes()]
    views, at = [], 0
    for part in parts:
        views.append({"buffer": 0, "byteOffset": at, "byteLength": len(part)})
        at += len(part) + (-len(part)) % 4
    blob = b"".join(part + b"\0" * ((-len(part)) % 4) for part in parts)
    views[0]["target"] = 34963
    for view in views[1:]:
        view["target"] = 34962
    count = len(position)
    gltf = {
        "asset": {
            "version": "2.0",
            "generator": "tools/meadow/import_meadow.py",
            "copyright": f"\"grass\" by {AUTHOR}, {LICENCE}",
            "extras": {"title": "grass", "author": AUTHOR, "source": LINK, "license": LICENCE},
        },
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": name, "mesh": 0}],
        "meshes": [{"name": name, "primitives": [{
            "attributes": {"POSITION": 1, "NORMAL": 2, "TANGENT": 3, "TEXCOORD_0": 4},
            "indices": 0, "material": 0,
            # The first card alone is the piece at a distance.
            "extras": {"first_card_indices": int(len(pair[0].triangles) * 3)},
        }]}],
        "materials": [{
            "name": f"meadow_{sheet}",
            "alphaMode": "MASK", "alphaCutoff": cutoff, "doubleSided": True,
            "pbrMetallicRoughness": {"metallicFactor": 0.0, "roughnessFactor": ROUGHNESS},
            "extras": {"base_color": "meadow_colour", "normal": "meadow_normal", "pack": "meadow_pack",
                       "layer": SHEETS.index(sheet)},
        }],
        "accessors": [
            {"bufferView": 0, "componentType": 5123, "count": len(index), "type": "SCALAR"},
            {"bufferView": 1, "componentType": 5126, "count": count, "type": "VEC3",
             "min": position.min(axis=0).tolist(), "max": position.max(axis=0).tolist()},
            {"bufferView": 2, "componentType": 5126, "count": count, "type": "VEC3"},
            {"bufferView": 3, "componentType": 5126, "count": count, "type": "VEC4"},
            {"bufferView": 4, "componentType": 5126, "count": count, "type": "VEC2"},
        ],
        "bufferViews": views,
        "buffers": [{"uri": f"{name}.bin", "byteLength": len(blob)}],
    }
    (MODELS / f"{name}.gltf").write_text(json.dumps(gltf, indent=2) + "\n", encoding="utf-8", newline="\n")
    (MODELS / f"{name}.bin").write_bytes(blob)
    return len(index) // 3, np.ptp(position, axis=0), count


# --------------------------------------------------------------------------
# Maps
# --------------------------------------------------------------------------

def hsv(rgb):
    """Hue in degrees, saturation and value of an RGB image in 0..1."""
    high, low = rgb.max(axis=2), rgb.min(axis=2)
    spread = np.maximum(high - low, 1e-6)
    r, g, b = rgb[..., 0], rgb[..., 1], rgb[..., 2]
    hue = np.where(high == r, (g - b) / spread % 6, np.where(high == g, (b - r) / spread + 2, (r - g) / spread + 4))
    return hue * 60.0, np.where(high > 0, (high - low) / np.maximum(high, 1e-6), 0.0), high


def blur(a, passes):
    for _ in range(passes):
        a = (a + np.roll(a, 1, 0) + np.roll(a, -1, 0) + np.roll(a, 1, 1) + np.roll(a, -1, 1)) / 5.0
    return a


def grow(a, passes):
    for _ in range(passes):
        a = np.maximum.reduce([a, np.roll(a, 1, 0), np.roll(a, -1, 0), np.roll(a, 1, 1), np.roll(a, -1, 1)])
    return a


def made_maps(sheet, colour):
    """The three maps the model lacks, from its colour (RGBA, 0..1)."""
    rgb, alpha = colour[..., :3], colour[..., 3]
    hue, sat, val = hsv(rgb)
    side = colour.shape[0]
    rows, cols = np.mgrid[0:side, 0:side] / side
    solid = alpha > 0.25

    if sheet == "base":
        # Petals, in the three cells that hold flowers: anything that is
        # not leaf green or straw, and the white ones.
        cell = np.zeros(alpha.shape, bool)
        for column, row in FLOWER_CELLS:
            cell |= (cols >= 0.5 * column) & (cols < 0.5 * column + 0.5) & (rows >= 0.25 * row) & (rows < 0.25 * row + 0.25)
        coloured = (sat > 0.45) & ((hue < 40.0) | (hue > 165.0))
        yellow = (hue >= 40.0) & (hue < 62.0) & (sat > 0.62) & (val > 0.62)
        white = (val > 0.74) & (sat < 0.2)
        keep = solid & cell & (coloured | yellow | white)
        # Height above the base within a row of the grid.
        up = (rows * 4.0) % 1.0
    else:
        # The seed heads and spikelets: brown, purple and gold, not green.
        keep = solid & (((hue < 48.0) | (hue > 200.0)) & (sat > 0.1) | (sat < 0.1)) & (rows > 0.18)
        up = rows
    keep = np.clip(blur(grow(keep.astype(float), 1), 2) * 1.6, 0.0, 1.0)

    # Leaves let light through: broad and green. Stems less: thin, or straw.
    broad = np.clip(blur(alpha, 3) * 1.5, 0.0, 1.0)
    green = np.clip((rgb[..., 1] - 0.5 * (rgb[..., 0] + rgb[..., 2])) * 6.0 + 0.3, 0.0, 1.0)
    translucency = np.clip(0.3 + 0.7 * np.maximum(keep, broad * green), 0.0, 1.0)

    # Dark at the foot of the plant, where its neighbours stand close.
    t = np.clip(up / 0.6, 0.0, 1.0)
    occlusion = 0.45 + 0.55 * t * t * (3.0 - 2.0 * t)
    return keep, occlusion, translucency


def write_maps(gltf, blob, sheet, material):
    out = SOURCE / "maps"
    out.mkdir(parents=True, exist_ok=True)
    pbr = material["pbrMetallicRoughness"]
    colour = image(gltf, blob, pbr["baseColorTexture"]).convert("RGBA")
    normal = image(gltf, blob, material["normalTexture"]).convert("RGB")
    size = colour.size[0]
    if colour.size != (SIDE, SIDE):
        colour = colour.resize((SIDE, SIDE), Image.LANCZOS)
        normal = normal.resize((SIDE, SIDE), Image.LANCZOS)
    # One cutoff for both sheets: the alpha is scaled so the model's own
    # cutoff for this sheet falls on it.
    rgba = np.asarray(colour).astype(float) / 255.0
    rgba[..., 3] = np.clip(rgba[..., 3] * ALPHA_CUTOFF / material["alphaCutoff"], 0.0, 1.0)
    Image.fromarray((rgba * 255.0 + 0.5).astype(np.uint8)).save(out / f"{sheet}_colour.png")
    normal.save(out / f"{sheet}_normal.png")
    for name, grey in zip(("keep", "occlusion", "translucency"), made_maps(sheet, rgba)):
        Image.fromarray((grey * 255.0 + 0.5).astype(np.uint8)).save(out / f"{sheet}_{name}.png")
    return size, float((rgba[..., 3] >= ALPHA_CUTOFF).mean())


# --------------------------------------------------------------------------

CREDITS = """# Meadow plant credits

The tall seeding grass, the leafy tufts and the flowers of the open ground
are cut from one model:

- **"grass"** by {author}
- {link}
- Licence: {licence}. **Not CC0.** Cody read the licence on 2026-12-25 and
  decided the model and what is built from it may be used in the game and
  committed to this repository (`CLAUDE.md`, Textures). That decision
  covers this one model.

The author and the link are also in every file's `asset.extras`. The
untouched download stays local as `assets/source/meadow/grass.glb`;
`python -I tools/meadow/import_meadow.py <path to grass.glb>` and
`cargo run -p compress_textures --release -- --job "meadow_*"` rebuild
everything here and under `assets/textures/meadow/` from it.

## What was changed

- The model's node transforms are applied and each piece's origin is the
  middle of its base on the ground. The second UV set (a copy of the
  first) is dropped.
- Every card of a kind in the model is the same card, turned, so one pair
  of crossed cards per kind is kept; the first card's triangles come first.
- The tall grass's 1024 maps are enlarged to 2048 to share texture arrays
  with the meadow's.
- Three maps are made from the colour, which the model does not have:
  which texels keep their own colour (petals, seed heads), an occlusion
  ramp from base to tip, and how much light comes through.

## Pieces

Sizes in metres (across, tall, across). Triangles: both cards, then the
first card alone.

| Piece | Sheet | Triangles | Vertices | Size | Kept |
| ----- | ----- | --------- | -------- | ---- | ---- |
{rows}

## Maps

| Sheet | Size in the model | Texels passing the alpha cut |
| ----- | ----------------- | ---------------------------- |
{maps}

Texture arrays, two layers (0 the meadow's sheet, 1 the tall grass's):
`meadow_colour` (BC7 sRGB with alpha, coverage kept through the mips at a
cutoff of {cutoff}), `meadow_normal` (BC5, OpenGL), `meadow_pack` (BC7:
R keep own colour, G occlusion, B translucency).
"""


def main() -> None:
    if len(sys.argv) > 2:
        raise SystemExit(__doc__)
    kept = SOURCE / "grass.glb"
    if len(sys.argv) == 2 and Path(sys.argv[1]).resolve() != kept.resolve():
        SOURCE.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(sys.argv[1], kept)
    if not kept.is_file():
        raise SystemExit(f"{kept} is not there; give the path to grass.glb")
    gltf, blob = read_glb(kept)
    matrices = world_matrices(gltf)

    MODELS.mkdir(parents=True, exist_ok=True)
    for old in list(MODELS.glob("*.gltf")) + list(MODELS.glob("*.bin")):
        old.unlink()
    rows, maps, cards, materials = [], [], {}, {}
    for sheet in SHEETS:
        cards[sheet], materials[sheet] = cards_of(gltf, blob, matrices, MESH_OF[sheet])
        size, passing = write_maps(gltf, blob, sheet, materials[sheet])
        maps.append(f"| `{sheet}` | {size} | {passing * 100:.1f} % |")
        print(f"{sheet}: {len(cards[sheet])} cards, maps {size} px, {passing * 100:.1f} % of texels pass the cut")
    counted = 0
    for name, sheet, where in KINDS:
        kind = of_kind(cards[sheet], sheet, where)
        counted += len(kind)
        a, b, how = best_pair(kind)
        triangles, size, vertices = write_piece(name, sheet, (a, b), ALPHA_CUTOFF)
        rows.append(f"| `{name}` | `{sheet}` | {triangles}, {len(a.triangles)} | {vertices} "
                    f"| {size[0]:.2f} x {size[1]:.2f} x {size[2]:.2f} | {how} (of {len(kind)} cards) |")
        print(rows[-1])
    if counted != sum(len(c) for c in cards.values()):
        raise SystemExit(f"{counted} cards named of {sum(len(c) for c in cards.values())}")
    (MODELS / "CREDITS.md").write_text(CREDITS.format(
        author=AUTHOR, link=LINK, licence=LICENCE, rows="\n".join(rows), maps="\n".join(maps),
        cutoff=ALPHA_CUTOFF), encoding="utf-8", newline="\n")
    print(f"{len(KINDS)} pieces written under {MODELS.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
