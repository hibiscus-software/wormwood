# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Briefs for a body that comes without any.

They are the body's own skin round the pelvis, from a waist line down to a
line across each thigh, lifted off it by a few millimetres: a second skin
that bends exactly as the first does, since it has the same weights. The
two lines are cut straight through the triangles that cross them, and the
rim is laid back down onto the skin so no gap shows under it.

The source's skin texture is not touched; the briefs have a material of
their own, a plain colour.
"""

import numpy as np

import mesh as meshes
import parts

# The joints whose skin the briefs can be made of.
JOINTS = ("pelvis", "spine_01", "spine_02") + tuple(
    f"{joint}_{side}" for joint in ("thigh", "thigh_twist_01", "thigh_twist_02") for side in ("l", "r")
)
# How far off the skin the rim stays, metres: enough not to flicker.
RIM = 0.0004


def lines(skeleton, body, spec):
    """(waist height, leg height): where the briefs begin and end."""
    pelvis = skeleton.position("pelvis")
    low = np.array([0.0, pelvis[1] - 0.5, pelvis[2]])
    hits = meshes.ray_hits(body, low, (0.0, 1.0, 0.0))
    if not len(hits):
        raise SystemExit("briefs: no body above the ground between the legs")
    crotch = low[1] + hits[0]
    return pelvis[1] + spec["waist_above_pelvis_m"], crotch - spec["leg_below_crotch_m"]


def build(skin, skeleton, waist, leg, spec):
    """The briefs of one level of detail, from that level's skin."""
    allowed = np.isin(skin.dominant_joint(), [skeleton.index[joint] for joint in JOINTS])
    piece = skin.faces(allowed[skin.triangles].any(axis=1))
    piece.morphs = {}
    piece = meshes.clip(piece, (0.0, waist, 0.0), (0.0, -1.0, 0.0))
    piece = meshes.clip(piece, (0.0, leg, 0.0), (0.0, 1.0, 0.0))
    # The rim: vertices on an edge only one triangle has, counted by place.
    same = parts.weld(piece.positions)
    tri = same[piece.triangles].astype(np.int64)
    edges = np.stack([tri[:, [0, 1]], tri[:, [1, 2]], tri[:, [2, 0]]], axis=1).reshape(-1, 2)
    edges.sort(axis=1)
    key, uses = np.unique(edges[:, 0] * (int(same.max()) + 1) + edges[:, 1], return_counts=True)
    open_edges = key[uses == 1]
    rim = np.zeros(int(same.max()) + 1, dtype=bool)
    rim[open_edges // (int(same.max()) + 1)] = True
    rim[open_edges % (int(same.max()) + 1)] = True
    lift = np.where(rim[same], RIM, spec["offset_mm"] / 1000.0)
    piece.positions = (piece.positions + piece.normals * lift[:, None]).astype(np.float32)
    piece.uv = None
    piece.tangents = None
    piece.colour = None
    return piece
