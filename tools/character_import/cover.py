# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Which skin a worn garment covers.

The engine does not draw skin that is under cloth: it would show through
the cloth wherever the two bend differently, and costs triangles nobody
sees. The covered skin of each body part goes to nodes of its own, named
`<Part>_under_<slot>...` after the garments that cover it, and a garment
lists the nodes to hide while it is worn (`hides` in `characters.ron`).

Skin is covered by a garment when it cannot be seen with that garment on:
of a spread of rays from it next to none gets away (one or two may, by
the slit between two layers of cloth), each ending on the garment or on
the body itself, and the garment stops at least a quarter of them (skin
the body alone hides, between the fingers, is not covered by anything). So the
skin inside a cuff, a collar or a hem, which can be looked at, stays, and
the skin behind a pocket's slit does not matter either way.

The clothes are cut for a body they press in (`garments.Refit`): the
belly stands up to three centimetres out of the sweater worn over it, and
is covered by it all the same. Skin that has the garment close behind it
is therefore covered without more asking: worn, the garment would press
it under the cloth.

Runs inside Blender (bpy).
"""

import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

import parts

RAYS = 48
# The rays that may get away from covered skin, and the fewest the garment
# itself must stop.
STRAY = 2
FEWEST_STOPPED = RAYS // 4
# The rays spread this far from the skin's normal.
SPREAD_DEG = 80.0
# Skin further than this from a garment is not asked about.
NEAR_M = 0.15
# A ray is stopped by what it meets within this distance: the length of a
# sleeve or a trouser leg, down which a ray can run a long way before it
# ends on the cloth or leaves by the cuff.
REACH_M = 1.0
# How far behind the skin a garment may lie and still press it in: this
# far, or less where the body is thin (a wrist by a cuff), a share of the
# way through.
INSIDE_M = 0.05
INSIDE_SHARE = 0.4
# The fewest triangles of skin that are a node of their own for being
# under several garments at once.
FEWEST = 200
SCRAP = 16
# Where the rays to the body start, over it.
OUTSIDE_M = 0.002


def _tree(mesh):
    return BVHTree.FromPolygons(
        [Vector(point) for point in mesh.positions.astype(float).tolist()], mesh.triangles.tolist()
    )


def _spread():
    """Directions about +Z, evenly over a cap of the sphere."""
    lowest = np.cos(np.radians(SPREAD_DEG))
    index = np.arange(RAYS) + 0.5
    z = 1.0 - index / RAYS * (1.0 - lowest)
    around = index * np.pi * (3.0 - np.sqrt(5.0))
    flat = np.sqrt(np.maximum(1.0 - z * z, 0.0))
    return np.stack([flat * np.cos(around), flat * np.sin(around), z], axis=1)


class Cover:
    def __init__(self, body, worn):
        """`body`: the whole skin. `worn`: [(slot, Mesh), ...], the
        garments as they are drawn up close."""
        self.body = _tree(body)
        self.slots = [slot for slot, _ in worn]
        self.worn = [_tree(mesh) for _, mesh in worn]
        self.spread = _spread()

    def of(self, mesh):
        """Per vertex of a piece of skin and per garment, whether the
        garment covers it."""
        covered = np.zeros((len(mesh), len(self.worn)), dtype=bool)
        points = mesh.positions.astype(np.float64)
        normals = mesh.normals.astype(np.float64)
        normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1e-12)
        aside = np.cross(normals, np.where(np.abs(normals[:, :1]) < 0.9, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]))
        aside /= np.maximum(np.linalg.norm(aside, axis=1, keepdims=True), 1e-12)
        other = np.cross(normals, aside)
        for row in range(len(mesh)):
            point, normal = points[row], normals[row]
            near = [
                tree.find_nearest(Vector(point), NEAR_M)[0] is not None for tree in self.worn
            ]
            if not any(near):
                continue
            rays = self.spread[:, :1] * aside[row] + self.spread[:, 1:2] * other[row] + self.spread[:, 2:] * normal
            outside = Vector(point + normal * OUTSIDE_M)
            inward = Vector(-normal)
            through = self.body.ray_cast(Vector(point - normal * OUTSIDE_M), inward, 1.0)[3]
            depth = INSIDE_M if through is None else min(INSIDE_M, through * INSIDE_SHARE)
            by_body = {}
            for number, tree in enumerate(self.worn):
                if not near[number]:
                    continue
                if tree.ray_cast(outside, inward, depth)[0] is not None:
                    covered[row, number] = True
                    continue
                stopped, away = 0, 0
                for index, ray in enumerate(rays):
                    ray = Vector(ray)
                    if tree.ray_cast(outside, ray, REACH_M)[0] is not None:
                        stopped += 1
                        continue
                    if index not in by_body:
                        by_body[index] = self.body.ray_cast(outside, ray, REACH_M)[0] is not None
                    if by_body[index]:
                        continue
                    away += 1
                    if away > STRAY:
                        break
                covered[row, number] = away <= STRAY and stopped >= FEWEST_STOPPED
        return covered

    def split(self, part, mesh):
        """A body part as the nodes it is drawn in: [(name, Mesh), ...],
        the skin that always shows under the part's own name."""
        if not self.worn:
            return [(part, mesh)]
        covered = self.of(mesh)[mesh.triangles].all(axis=1)
        label = (covered * (1 << np.arange(len(self.worn)))).sum(axis=1)
        label = parts.tidy(label, parts.neighbours(mesh))
        # A scrap that several garments cover is not worth a node: it goes
        # with the first of them, and is merely drawn under the others.
        for value in np.unique(label):
            if value & (value - 1) and (label == value).sum() < FEWEST:
                label[label == value] = value & -value
        # And a few covered triangles are not worth one either: drawn.
        for value in np.unique(label):
            if value and (label == value).sum() < SCRAP:
                label[label == value] = 0
        nodes = []
        for value in np.unique(label):
            name = part
            if value:
                name += "_under_" + "_".join(
                    slot for number, slot in enumerate(self.slots) if value >> number & 1
                )
            nodes.append((name, mesh.faces(label == value)))
        return nodes
