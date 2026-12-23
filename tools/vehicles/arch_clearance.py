#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Checks that a vehicle's tyres stay clear of its body through the whole
of their travel and steering (handoff V2).

Usage: python -I tools/vehicles/arch_clearance.py <scene.gltf>
    [--up <m>] [--down <m>] [--lock <degrees>] [--over <m>] [--rim <m>]
    [--roll <m>]

The wheels are the meshes under the `axle_*` nodes named `wheel_*`; the
body is every other mesh outside those nodes. Each tyre is taken as the
solid its own mesh sweeps when it spins. For every pose of an axle (both
wheels up, both down, one up and one down, each also `--over` past the top
of the travel, where the bump stop is squeezed) and of the steering (none,
full lock either way; the outer wheel turns less, as in
`src/vehicle/dynamics/steering.rs`), the body's vertices are looked for
inside the tyres. Vertices nearer the wheel's axis than `--rim` are left
out: inside the rim are the drum and the ends of the axle, and what the
body's own mesh has there (spring seats, shackles) is not the arch.
Prints, for each wheel, the body parts it cuts and how
deep, and otherwise the least clearance and where; and the least distance
from a tyre's side wall to what stands beside it. `--roll` is the most one
wheel of an axle may stand above the other (handoff V3 limits the rear
axle's roll with it): the one-up, one-down poses are held to it. Standard
library only.
"""
import argparse
import array
import json
import math
import struct
from pathlib import Path

COMPONENTS = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
BINS = 24


def local_matrix(node):
    tx, ty, tz = node.get("translation", [0.0, 0.0, 0.0])
    x, y, z, w = node.get("rotation", [0.0, 0.0, 0.0, 1.0])
    sx, sy, sz = node.get("scale", [1.0, 1.0, 1.0])
    return [
        (1 - 2 * (y * y + z * z)) * sx, (2 * (x * y - z * w)) * sy, (2 * (x * z + y * w)) * sz, tx,
        (2 * (x * y + z * w)) * sx, (1 - 2 * (x * x + z * z)) * sy, (2 * (y * z - x * w)) * sz, ty,
        (2 * (x * z - y * w)) * sx, (2 * (y * z + x * w)) * sy, (1 - 2 * (x * x + y * y)) * sz, tz,
        0.0, 0.0, 0.0, 1.0,
    ]  # fmt: skip


def multiply(a, b):
    return [
        sum(a[row * 4 + k] * b[k * 4 + col] for k in range(4))
        for row in range(4)
        for col in range(4)
    ]


def point(m, p):
    x, y, z = p
    return (
        m[0] * x + m[1] * y + m[2] * z + m[3],
        m[4] * x + m[5] * y + m[6] * z + m[7],
        m[8] * x + m[9] * y + m[10] * z + m[11],
    )


class Scene:
    def __init__(self, path):
        self.gltf = json.loads(path.read_text())
        self.buffers = [
            (path.parent / buffer["uri"]).read_bytes() for buffer in self.gltf["buffers"]
        ]
        self.world = {}
        self.parent = {}
        identity = [1.0 if i % 5 == 0 else 0.0 for i in range(16)]
        for root in self.gltf["scenes"][self.gltf.get("scene", 0)]["nodes"]:
            self.place(root, identity)

    def place(self, index, above):
        node = self.gltf["nodes"][index]
        self.world[index] = multiply(above, local_matrix(node))
        for child in node.get("children", []):
            self.parent[child] = index
            self.place(child, self.world[index])

    def name(self, index):
        return self.gltf["nodes"][index].get("name", "")

    def under(self, index, prefix):
        """Whether the node is, or hangs below, one named `prefix...`."""
        while index is not None:
            if self.name(index).startswith(prefix):
                return True
            index = self.parent.get(index)
        return False

    def positions(self, index):
        """A node's own vertices, in the vehicle's frame."""
        node = self.gltf["nodes"][index]
        if "mesh" not in node:
            return []
        found = []
        for primitive in self.gltf["meshes"][node["mesh"]]["primitives"]:
            accessor = self.gltf["accessors"][primitive["attributes"]["POSITION"]]
            view = self.gltf["bufferViews"][accessor["bufferView"]]
            start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
            stride = view.get("byteStride", 12)
            data = self.buffers[view["buffer"]]
            if stride == 12:
                flat = array.array(COMPONENTS[accessor["componentType"]])
                flat.frombytes(data[start : start + 12 * accessor["count"]])
                triples = zip(flat[0::3], flat[1::3], flat[2::3])
            else:
                triples = (
                    struct.unpack_from("<3f", data, start + i * stride)
                    for i in range(accessor["count"])
                )
            found.extend(point(self.world[index], p) for p in triples)
        return found


def profile(points, centre):
    """The tyre's half width, and its radius at each step across it."""
    half = max(abs(p[0] - centre[0]) for p in points)
    radii = [0.0] * BINS
    for p in points:
        across = abs(p[0] - centre[0])
        radius = math.hypot(p[1] - centre[1], p[2] - centre[2])
        step = min(int(across / half * BINS), BINS - 1)
        radii[step] = max(radii[step], radius)
    # A step no vertex fell in is as wide as the one inside it.
    for step in range(1, BINS):
        if radii[step] == 0.0:
            radii[step] = radii[step - 1]
    return half, radii


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("scene", type=Path)
    parser.add_argument("--up", type=float, default=0.10)
    parser.add_argument("--down", type=float, default=0.10)
    parser.add_argument("--lock", type=float, default=28.0)
    parser.add_argument("--over", type=float, default=0.02)
    parser.add_argument("--rim", type=float, default=0.20)
    parser.add_argument("--roll", type=float)
    arguments = parser.parse_args()
    scene = Scene(arguments.scene)
    nodes = range(len(scene.gltf["nodes"]))

    wheels = {}
    for index in nodes:
        if scene.name(index).startswith("wheel_") and scene.under(index, "axle_"):
            points = scene.positions(index)
            m = scene.world[index]
            centre = (m[3], m[7], m[11])
            wheels[scene.name(index)] = (centre, *profile(points, centre))
    body = []
    for index in nodes:
        if scene.under(index, "axle_") or scene.name(index).startswith("wheel_"):
            continue
        body.extend((p, scene.name(index)) for p in scene.positions(index))
    reach = max(max(radii) for _, _, radii in wheels.values()) + arguments.up + arguments.over + 0.2

    axles = {}
    for name, (centre, half, radii) in wheels.items():
        axles.setdefault(round(centre[2], 3), []).append(name)
    front = min(axles)
    wheelbase = max(axles) - front
    # (left lift, right lift) of an axle.
    up, down, over = arguments.up, -arguments.down, arguments.up + arguments.over
    # One wheel up and the other as far below it as the axle may roll.
    roll = up - down if arguments.roll is None else min(arguments.roll, up - down)
    lifts = [(up, up), (down, down), (over, over)]
    for high, low in ((up, up - roll), (down + roll, down), (over, over - roll)):
        lifts += [(high, low), (low, high)]
    beside = {}
    lock = math.radians(arguments.lock)
    worst = {}
    for z, names in axles.items():
        names.sort(key=lambda name: wheels[name][0][0])
        left, right = (wheels[name] for name in names)
        track = right[0][0] - left[0][0]
        middle = ((left[0][0] + right[0][0]) / 2, left[0][1], z)
        # The curvature at full lock, from the inner wheel's angle.
        curve = 1.0 / (wheelbase / math.tan(lock) + track / 2)
        steers = [0.0, curve, -curve] if z == front else [0.0]
        near = [
            (p, part)
            for p, part in body
            if abs(p[2] - z) < reach and abs(p[1] - middle[1]) < reach + 0.1
        ]
        for lift_left, lift_right in lifts:
            roll = math.atan2(lift_right - lift_left, track)
            rise = (lift_left + lift_right) / 2
            cos_roll, sin_roll = math.cos(roll), math.sin(roll)
            for steer in steers:
                for name, (centre, half, radii) in zip(names, (left, right)):
                    # Left is positive: the wheel on the inside of the turn
                    # turns more.
                    side = centre[0] - middle[0]
                    angle = math.atan(wheelbase * steer / (1.0 - steer * -side)) if steer else 0.0
                    cos_steer, sin_steer = math.cos(angle), math.sin(angle)
                    key = (name, f"lift {lift_left:+.2f}/{lift_right:+.2f} m, steer {math.degrees(angle):+.1f} deg")
                    for p, part in near:
                        # Into the axle's frame (it tilts about its middle)...
                        x, y = p[0] - middle[0], p[1] - middle[1] - rise
                        x, y = x * cos_roll + y * sin_roll, -x * sin_roll + y * cos_roll
                        # ...and the wheel's (it turns about its own centre).
                        x, zed = x - side, p[2] - z
                        x, zed = x * cos_steer - zed * sin_steer, x * sin_steer + zed * cos_steer
                        from_axis = math.hypot(y, zed)
                        if from_axis < arguments.rim:
                            continue
                        if abs(x) >= half:
                            # Beside the tyre, level with its side wall.
                            aside = abs(x) - half
                            if from_axis < radii[BINS - 1] and aside < beside.get(key, (1.0,))[0]:
                                beside[key] = (aside, part, p)
                            continue
                        radius = radii[min(int(abs(x) / half * BINS), BINS - 1)]
                        gap = from_axis - radius
                        if gap < 0.0:
                            # Inside: how deep, by the shortest way out.
                            gap = max(gap, abs(x) - half)
                        if gap < worst.get(key, (1.0,))[0]:
                            worst[key] = (gap, part, p)
    for name in sorted(wheels):
        centre, half, radii = wheels[name]
        print(f"{name}: radius {max(radii):.3f} m, width {2 * half:.3f} m")
        poses = sorted((gap, pose, part, p) for (wheel, pose), (gap, part, p) in worst.items() if wheel == name)
        cuts = [pose for pose in poses if pose[0] < 0.0]
        for gap, pose, part, p in cuts:
            print(f"  CUTS {part} by {-gap * 1000:.0f} mm at {pose} (near {p[0]:.2f}, {p[1]:.2f}, {p[2]:.2f})")
        if not cuts and poses:
            gap, pose, part, p = poses[0]
            print(f"  clear: least {gap * 1000:.0f} mm, to {part}, at {pose}")
        sides = sorted((gap, pose, part, p) for (wheel, pose), (gap, part, p) in beside.items() if wheel == name)
        if sides:
            gap, pose, part, p = sides[0]
            print(
                f"  beside: least {gap * 1000:.0f} mm, to {part}, at {pose}"
                f" (near {p[0]:.2f}, {p[1]:.2f}, {p[2]:.2f})"
            )


if __name__ == "__main__":
    main()
