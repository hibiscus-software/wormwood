# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Cuts a body into the parts the engine can hide.

The parts are the contract's (`BODY_PARTS` in
tools/metahuman/blender/contract.py: Torso, Arms, Hands, Legs, Feet) and
the head. A triangle goes to the part most of its corners are weighted to;
the head is what the neck joints carry above a height, chosen below every
vertex a face morph target moves and where a collar covers the line. Lone
triangles are then handed to their neighbours, so each cut is one line.

A cut runs along existing edges and both sides keep the vertices on it
with all they carry, normals included: the body shades as one surface
across it and nothing opens when it bends.
"""

import numpy as np

HEAD = "Head"
# The joints whose skin can be head, above the cut.
NECK_JOINTS = ("neck_01", "neck_02", "head")


def weld(positions):
    """Per vertex, a number shared by all vertices at the same place."""
    _, same = np.unique(np.asarray(positions), axis=0, return_inverse=True)
    return same.reshape(-1)


def neighbours(mesh):
    """Per triangle, the triangles across its three edges (-1: none),
    found by place, so a texture seam does not separate two."""
    same = weld(mesh.positions)
    tri = same[mesh.triangles].astype(np.int64)
    edges = np.stack([tri[:, [0, 1]], tri[:, [1, 2]], tri[:, [2, 0]]], axis=1).reshape(-1, 2)
    edges.sort(axis=1)
    key = edges[:, 0] * (int(same.max()) + 1) + edges[:, 1]
    order = np.argsort(key, kind="stable")
    paired = key[order][1:] == key[order][:-1]
    first, second = order[:-1][paired], order[1:][paired]
    out = np.full(len(key), -1, dtype=np.int64)
    out[first] = second // 3
    out[second] = first // 3
    return out.reshape(-1, 3)


def tidy(label, around, rounds=3):
    """Hands a triangle most of whose neighbours are of another part to
    that part."""
    for _ in range(rounds):
        theirs = np.where(around >= 0, label[np.maximum(around, 0)], -1)
        count = (around >= 0).sum(axis=1)
        agree = ((theirs == label[:, None]) & (around >= 0)).sum(axis=1)
        a, b, c = theirs[:, 0], theirs[:, 1], theirs[:, 2]
        most = np.where(a >= 0, a, np.where(b >= 0, b, c))
        most = np.where((b >= 0) & (b == c), b, most)
        change = (count > 0) & (agree * 2 < count) & (most >= 0)
        label = np.where(change, most, label)
    return label


def labels(mesh, skeleton, body_parts, neck_cut):
    """(part names, the part of each triangle)."""
    names = list(body_parts) + [HEAD]
    part_of_joint = np.zeros(len(skeleton.names), dtype=np.int64)
    for index, part in enumerate(body_parts):
        for joint in body_parts[part]:
            part_of_joint[skeleton.index[joint]] = index
    dominant = mesh.dominant_joint()
    vertex_part = part_of_joint[dominant]
    neck = np.isin(dominant, [skeleton.index[joint] for joint in NECK_JOINTS])
    vertex_part[neck & (mesh.positions[:, 1] > neck_cut)] = len(names) - 1
    corners = vertex_part[mesh.triangles]
    label = np.where(corners[:, 1] == corners[:, 2], corners[:, 1], corners[:, 0])
    return names, tidy(label, neighbours(mesh))


def split(mesh, skeleton, body_parts, neck_cut):
    """part name -> the mesh of that part."""
    names, label = labels(mesh, skeleton, body_parts, neck_cut)
    return {name: mesh.faces(label == index) for index, name in enumerate(names) if (label == index).any()}
