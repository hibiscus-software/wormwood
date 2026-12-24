#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""How a body's skin behaves at the joints that bend most, in numbers.

Usage: python tools/character_import/review.py <body.near.glb> [<body.near.glb> ...]

A garment's file can be given as well: its cloth is looked at the same
way, round the joints it reaches.

Plays every clip of `assets/animations/character/locomotion.glb` on each
body given (eight poses a clip) and looks at the skin round the shoulders,
elbows, wrists, hips and knees: how much each triangle there shrinks or
stretches against its size at rest. A skin that collapses at a joint (the
candy-wrapper twist, the pinched elbow) shows as triangles that lose most
of their area; one that tears shows as triangles that gain it.

Printed per joint and body:

  p01     the area ratio the worst hundredth of the triangles falls below
  p99     the ratio the most stretched hundredth exceeds
  <0.5    the share of triangle-poses that lost more than half their area

Two bodies side by side are comparable where their meshes are about as
dense; the numbers are for the first level of detail.
"""

import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)

import glb as gltf  # noqa: E402

CLIPS = os.path.join(ROOT, "assets", "animations", "character", "locomotion.glb")
POSES_A_CLIP = 8
# Joint -> how far round it (metres, at rest) the skin is looked at.
JOINTS = {
    "shoulder": ("upperarm", 0.13),
    "elbow": ("lowerarm", 0.09),
    "wrist": ("hand", 0.06),
    "hip": ("thigh", 0.15),
    "knee": ("calf", 0.11),
}


class Body:
    def __init__(self, path):
        self.path = path
        file = gltf.Glb(path)
        self.file = file
        skinned = [node for node in file.nodes if "mesh" in node and "LOD0" in node.get("name", "")]
        self.names, self.inverse_bind = file.skin(skinned[0])
        self.index = {name: i for i, name in enumerate(self.names)}
        joints = file.doc["skins"][skinned[0]["skin"]]["joints"]
        at = {node: i for i, node in enumerate(joints)}
        self.parents = [at.get(file.parent.get(node), -1) for node in joints]
        self.translations = np.array([file.nodes[n].get("translation", (0, 0, 0)) for n in joints])
        self.rest = np.array([file.nodes[n].get("rotation", (0, 0, 0, 1)) for n in joints])
        # The matrix above the first joint (the file's root node).
        top = joints[self.parents.index(-1)]
        self.above = file.world(file.parent[top]) if top in file.parent else np.eye(4)
        points, joint, weight, triangles = [], [], [], []
        count = 0
        for node in skinned:
            for primitive in file.doc["meshes"][node["mesh"]]["primitives"]:
                attributes = primitive["attributes"]
                position = file.accessor(attributes["POSITION"]).astype(np.float64)
                points.append(position)
                joint.append(file.accessor(attributes["JOINTS_0"]).astype(np.int64))
                weight.append(file.accessor(attributes["WEIGHTS_0"]).astype(np.float64))
                triangles.append(file.accessor(primitive["indices"]).reshape(-1, 3).astype(np.int64) + count)
                count += len(position)
        self.points = np.concatenate(points)
        self.joints = np.concatenate(joint)
        self.weights = np.concatenate(weight)
        self.triangles = np.concatenate(triangles)

    def world(self, rotations, pelvis=None):
        out = np.zeros((len(self.names), 4, 4))
        for i, parent in enumerate(self.parents):
            translation = self.translations[i] if parent >= 0 or pelvis is None else pelvis
            local = gltf.compose(translation, rotations[i])
            out[i] = self.above @ local if parent < 0 else out[parent] @ local
        return out

    def skinned(self, world):
        moves = world @ self.inverse_bind
        points = np.concatenate([self.points, np.ones((len(self.points), 1))], axis=1)
        out = np.zeros((len(points), 3))
        for slot in range(4):
            moved = np.einsum("nij,nj->ni", moves[self.joints[:, slot]], points)
            out += self.weights[:, slot : slot + 1] * moved[:, :3]
        return out

    def areas(self, points):
        a, b, c = (points[self.triangles[:, k]] for k in range(3))
        return 0.5 * np.linalg.norm(np.cross(b - a, c - a), axis=1)

    def region(self, joint, radius):
        """Triangles within `radius` of either side's `joint` at rest."""
        rest = self.world(self.rest)
        centres = self.points[self.triangles].mean(axis=1)
        keep = np.zeros(len(self.triangles), dtype=bool)
        for side in ("l", "r"):
            at = rest[self.index[f"{joint}_{side}"]][:3, 3]
            keep |= np.linalg.norm(centres - at, axis=1) < radius
        return keep


def poses(body):
    """Local rotations of the body's joints at the poses looked at."""
    clips = gltf.Glb(CLIPS)
    out = []
    for animation in clips.doc["animations"]:
        tracks = {}
        length = 0.0
        for channel in animation["channels"]:
            if channel["target"]["path"] != "rotation":
                continue
            sampler = animation["samplers"][channel["sampler"]]
            times = clips.accessor(sampler["input"])[:, 0]
            tracks[clips.nodes[channel["target"]["node"]]["name"]] = (times, clips.accessor(sampler["output"]))
            length = max(length, float(times[-1]))
        for step in range(POSES_A_CLIP):
            when = length * step / POSES_A_CLIP
            rotations = body.rest.copy()
            for name, (times, values) in tracks.items():
                if name in body.index:
                    rotations[body.index[name]] = values[min(np.searchsorted(times, when), len(times) - 1)]
            out.append(rotations)
    return out


def review(path):
    body = Body(path)
    rest = body.areas(body.skinned(body.world(body.rest)))
    regions = {name: body.region(joint, radius) for name, (joint, radius) in JOINTS.items()}
    ratios = {name: [] for name in JOINTS}
    for rotations in poses(body):
        posed = body.areas(body.skinned(body.world(rotations)))
        for name, keep in regions.items():
            ratios[name].append(posed[keep] / np.maximum(rest[keep], 1e-12))
    out = {}
    for name, found in ratios.items():
        found = np.concatenate(found)
        if not len(found):
            # A garment does not reach every joint.
            continue
        out[name] = (
            int(regions[name].sum()),
            float(np.percentile(found, 1)),
            float(np.percentile(found, 99)),
            float((found < 0.5).mean()),
        )
    return out


def main():
    paths = sys.argv[1:]
    if not paths:
        sys.exit(__doc__)
    for path in paths:
        print(os.path.relpath(path, ROOT).replace("\\", "/"))
        print(f"  {'joint':<10}{'triangles':>10}{'p01':>8}{'p99':>8}{'<0.5':>9}")
        for name, (count, low, high, lost) in review(path).items():
            print(f"  {name:<10}{count:>10}{low:>8.2f}{high:>8.2f}{lost * 100:>8.2f}%")


if __name__ == "__main__":
    main()
