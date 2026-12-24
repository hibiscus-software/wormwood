# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Reading skeletons and clips out of .glb files, and writing a clip file.

Rotations are quaternions as glTF stores them: x, y, z, w.
"""

import json
import struct

import numpy as np

_COMPONENTS = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}
_FLOAT = 5126


class Glb:
    """A .glb file: its JSON document and its one binary buffer."""

    def __init__(self, path):
        with open(path, "rb") as handle:
            magic, _version, _length = struct.unpack("<III", handle.read(12))
            if magic != 0x46546C67:
                raise SystemExit(f"{path}: not a .glb file")
            size, _kind = struct.unpack("<II", handle.read(8))
            self.document = json.loads(handle.read(size))
            size, _kind = struct.unpack("<II", handle.read(8))
            self.buffer = handle.read(size)
        self.path = path
        nodes = self.document["nodes"]
        self.parent = {}
        for index, node in enumerate(nodes):
            for child in node.get("children", []):
                self.parent[child] = index
        self.index_of = {node.get("name", str(index)): index for index, node in enumerate(nodes)}

    def floats(self, accessor_index):
        accessor = self.document["accessors"][accessor_index]
        if accessor["componentType"] != _FLOAT:
            raise SystemExit(f"{self.path}: accessor {accessor_index} is not float")
        view = self.document["bufferViews"][accessor["bufferView"]]
        width = _COMPONENTS[accessor["type"]]
        if view.get("byteStride", width * 4) != width * 4:
            raise SystemExit(f"{self.path}: interleaved accessor {accessor_index}")
        offset = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        data = np.frombuffer(self.buffer, dtype="<f4", count=accessor["count"] * width, offset=offset)
        return data.reshape(accessor["count"], width).astype(np.float64)

    def animation_names(self):
        return [animation["name"] for animation in self.document.get("animations", [])]


class Skeleton:
    """Joints by name, parents before children, with their rest transforms."""

    def __init__(self, glb, joint_names):
        nodes = glb.document["nodes"]
        missing = [name for name in joint_names if name not in glb.index_of]
        if missing:
            raise SystemExit(f"{glb.path}: no joint {', '.join(missing)}")
        wanted = {glb.index_of[name] for name in joint_names}

        def depth(index):
            steps = 0
            while index in glb.parent:
                index = glb.parent[index]
                steps += 1
            return steps

        order = sorted(wanted, key=lambda index: (depth(index), nodes[index]["name"]))
        self.names = [nodes[index]["name"] for index in order]
        self.index = {name: i for i, name in enumerate(self.names)}
        self.node = dict(zip(self.names, order))
        # The parent among the wanted joints; what lies between or above is
        # folded into the joint's rest transform.
        self.parents = []
        count = len(self.names)
        self.rest_translation = np.zeros((count, 3))
        self.rest_rotation = np.zeros((count, 4))
        for i, index in enumerate(order):
            translation = np.zeros(3)
            rotation = np.array([0.0, 0.0, 0.0, 1.0])
            at = index
            first = True
            parent = -1
            while True:
                if not first and at in wanted:
                    parent = self.index[nodes[at]["name"]]
                    break
                node = nodes[at]
                if "matrix" in node:
                    raise SystemExit(f"{glb.path}: {node.get('name')} has a matrix")
                local_t = np.array(node.get("translation", (0.0, 0.0, 0.0)), dtype=np.float64)
                local_r = np.array(node.get("rotation", (0.0, 0.0, 0.0, 1.0)), dtype=np.float64)
                translation = local_t + rotate(local_r, translation)
                rotation = multiply(local_r, rotation)
                first = False
                if at not in glb.parent:
                    break
                at = glb.parent[at]
            self.parents.append(parent)
            self.rest_translation[i] = translation
            self.rest_rotation[i] = normalise(rotation)

    def world(self, rotations, translations=None):
        """World rotations and positions from local ones.

        `rotations` is (frames, joints, 4); `translations` (frames, joints,
        3) or None for the rest translations.
        """
        frames = rotations.shape[0]
        if translations is None:
            translations = np.broadcast_to(self.rest_translation, (frames,) + self.rest_translation.shape)
        world_r = np.zeros_like(rotations)
        world_p = np.zeros((frames, len(self.names), 3))
        for i, parent in enumerate(self.parents):
            if parent < 0:
                world_r[:, i] = rotations[:, i]
                world_p[:, i] = translations[:, i]
            else:
                world_r[:, i] = multiply(world_r[:, parent], rotations[:, i])
                world_p[:, i] = world_p[:, parent] + rotate(world_r[:, parent], translations[:, i])
        return world_r, world_p

    def rest_world(self):
        rotations, positions = self.world(self.rest_rotation[None])
        return rotations[0], positions[0]


def read_clip(glb, skeleton, name, rate):
    """Samples a clip at `rate` frames a second.

    Returns local rotations (frames, joints, 4), local translations
    (frames, joints, 3) and the duration. Joints the clip does not move
    keep their rest values.
    """
    animations = {animation["name"]: animation for animation in glb.document["animations"]}
    if name not in animations:
        raise SystemExit(f"{glb.path}: no clip {name}")
    animation = animations[name]
    node_to_joint = {node: skeleton.index[joint] for joint, node in skeleton.node.items()}
    channels = []
    start, end = np.inf, -np.inf
    for channel in animation["channels"]:
        target = channel["target"]
        if target["node"] not in node_to_joint or target["path"] not in ("rotation", "translation"):
            continue
        sampler = animation["samplers"][channel["sampler"]]
        if sampler.get("interpolation", "LINEAR") == "CUBICSPLINE":
            raise SystemExit(f"{glb.path}: {name} uses cubic keys")
        times = glb.floats(sampler["input"])[:, 0]
        values = glb.floats(sampler["output"])
        start, end = min(start, times[0]), max(end, times[-1])
        channels.append((node_to_joint[target["node"]], target["path"], times, values))
    duration = end - start
    frames = int(round(duration * rate)) + 1
    grid = start + np.arange(frames) / rate
    rotations = np.broadcast_to(skeleton.rest_rotation, (frames,) + skeleton.rest_rotation.shape).copy()
    translations = np.broadcast_to(
        skeleton.rest_translation, (frames,) + skeleton.rest_translation.shape
    ).copy()
    for joint, path, times, values in channels:
        if skeleton.node[skeleton.names[joint]] in glb.parent and _folded(glb, skeleton, joint):
            raise SystemExit(f"{glb.path}: {skeleton.names[joint]} hangs from a joint left out")
        if path == "translation":
            translations[:, joint] = _sample(times, values, grid)
        else:
            rotations[:, joint] = normalise(_sample(times, continuous(values), grid))
    return rotations, translations, duration


def _folded(glb, skeleton, joint):
    """True if nodes between a joint and its parent joint were folded in
    and are not at the identity (their motion would be lost)."""
    nodes = glb.document["nodes"]
    wanted = set(skeleton.node.values())
    at = glb.parent.get(skeleton.node[skeleton.names[joint]])
    while at is not None and at not in wanted:
        node = nodes[at]
        moved = any(abs(v) > 1e-6 for v in node.get("translation", (0, 0, 0)))
        turned = abs(abs(node.get("rotation", (0, 0, 0, 1))[3]) - 1.0) > 1e-6
        if moved or turned:
            return True
        at = glb.parent.get(at)
    return False


def _sample(times, values, grid):
    if len(times) == 1:
        return np.repeat(values, len(grid), axis=0)
    return np.stack([np.interp(grid, times, values[:, c]) for c in range(values.shape[1])], axis=1)


# --------------------------------------------------------------------------
# Quaternions (x, y, z, w), broadcasting over leading axes


def normalise(q):
    return q / np.linalg.norm(q, axis=-1, keepdims=True)


def multiply(a, b):
    ax, ay, az, aw = np.moveaxis(a, -1, 0)
    bx, by, bz, bw = np.moveaxis(b, -1, 0)
    return np.stack(
        [
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ],
        axis=-1,
    )


def conjugate(q):
    return q * np.array([-1.0, -1.0, -1.0, 1.0])


def rotate(q, v):
    xyz = q[..., :3]
    w = q[..., 3:4]
    t = 2.0 * np.cross(xyz, v)
    return v + w * t + np.cross(xyz, t)


def from_to(a, b):
    """The shortest turn that takes direction `a` to direction `b`."""
    a = a / np.linalg.norm(a)
    b = b / np.linalg.norm(b)
    axis = np.cross(a, b)
    w = 1.0 + float(np.dot(a, b))
    if w < 1e-9:
        raise SystemExit("retarget: opposite directions have no shortest turn")
    return normalise(np.array([axis[0], axis[1], axis[2], w]))


def from_frame(x, y):
    """The rotation whose X axis is along `x` and whose Y axis is `y` made
    square to it."""
    x = x / np.linalg.norm(x)
    y = y - x * np.dot(x, y)
    y = y / np.linalg.norm(y)
    z = np.cross(x, y)
    m = np.stack([x, y, z], axis=1)
    trace = m[0, 0] + m[1, 1] + m[2, 2]
    if trace > 0.0:
        s = np.sqrt(trace + 1.0) * 2.0
        q = [(m[2, 1] - m[1, 2]) / s, (m[0, 2] - m[2, 0]) / s, (m[1, 0] - m[0, 1]) / s, 0.25 * s]
    elif m[0, 0] > m[1, 1] and m[0, 0] > m[2, 2]:
        s = np.sqrt(1.0 + m[0, 0] - m[1, 1] - m[2, 2]) * 2.0
        q = [0.25 * s, (m[0, 1] + m[1, 0]) / s, (m[0, 2] + m[2, 0]) / s, (m[2, 1] - m[1, 2]) / s]
    elif m[1, 1] > m[2, 2]:
        s = np.sqrt(1.0 + m[1, 1] - m[0, 0] - m[2, 2]) * 2.0
        q = [(m[0, 1] + m[1, 0]) / s, 0.25 * s, (m[1, 2] + m[2, 1]) / s, (m[0, 2] - m[2, 0]) / s]
    else:
        s = np.sqrt(1.0 + m[2, 2] - m[0, 0] - m[1, 1]) * 2.0
        q = [(m[0, 2] + m[2, 0]) / s, (m[1, 2] + m[2, 1]) / s, 0.25 * s, (m[1, 0] - m[0, 1]) / s]
    return normalise(np.array(q))


def continuous(q):
    """Flips signs along the first axis so neighbours are on one side."""
    q = np.array(q, dtype=np.float64)
    dots = np.sum(q[1:] * q[:-1], axis=-1)
    signs = np.cumprod(np.where(dots < 0.0, -1.0, 1.0), axis=0)
    q[1:] *= signs[..., None]
    return q


def nlerp(a, b, t):
    """Blend of two rotations, `t` of the way from `a` to `b`."""
    dot = np.sum(a * b, axis=-1, keepdims=True)
    b = np.where(dot < 0.0, -b, b)
    return normalise(a + (b - a) * t)


def twist_x(q):
    """The angle of the part of `q` that turns about the X axis."""
    return 2.0 * np.arctan2(q[..., 0], q[..., 3])


def about_x(angle):
    half = np.asarray(angle) * 0.5
    zero = np.zeros_like(half)
    return np.stack([np.sin(half), zero, zero, np.cos(half)], axis=-1)


# --------------------------------------------------------------------------
# Writing


def write_clips(path, skeleton, clips, rate):
    """Writes one .glb holding the skeleton and every clip.

    `clips` is a list of (name, rotations, root translations): local
    rotations of every joint (frames, joints, 4) and the translation of
    the first joint (frames, 3). The joints are the file's only nodes, so
    an animation target is named by its path from the root joint. A clip
    whose frames are not `rate` a second apart gives their times as a
    fourth item.
    """
    chunks = []
    views = []
    accessors = []
    offset = 0

    def add(array, kind, bounds=False):
        nonlocal offset
        data = np.ascontiguousarray(array, dtype="<f4").tobytes()
        views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(data)})
        accessor = {
            "bufferView": len(views) - 1,
            "componentType": _FLOAT,
            "count": int(array.shape[0]),
            "type": kind,
        }
        if bounds:
            accessor["min"] = [float(np.min(array))]
            accessor["max"] = [float(np.max(array))]
        accessors.append(accessor)
        chunks.append(data)
        offset += len(data)
        return len(accessors) - 1

    nodes = []
    for i, name in enumerate(skeleton.names):
        node = {
            "name": name,
            "translation": [float(v) for v in skeleton.rest_translation[i]],
            "rotation": [float(v) for v in skeleton.rest_rotation[i]],
        }
        children = [j for j, parent in enumerate(skeleton.parents) if parent == i]
        if children:
            node["children"] = children
        nodes.append(node)
    roots = [i for i, parent in enumerate(skeleton.parents) if parent < 0]
    if roots != [0]:
        raise SystemExit("retarget: the skeleton must have one root, first")

    animations = []
    times_of = {}
    for name, rotations, root_translations, *own_times in clips:
        frames = rotations.shape[0]
        stamps = np.asarray(own_times[0] if own_times else np.arange(frames) / rate)
        key = np.ascontiguousarray(stamps, dtype="<f4").tobytes()
        if key not in times_of:
            times_of[key] = add(stamps.reshape(-1, 1), "SCALAR", bounds=True)
        times = times_of[key]
        samplers = [
            {"input": times, "interpolation": "LINEAR", "output": add(root_translations, "VEC3")}
        ]
        channels = [{"sampler": 0, "target": {"node": 0, "path": "translation"}}]
        for joint in range(len(skeleton.names)):
            samplers.append(
                {
                    "input": times,
                    "interpolation": "LINEAR",
                    "output": add(continuous(rotations[:, joint]), "VEC4"),
                }
            )
            channels.append(
                {"sampler": len(samplers) - 1, "target": {"node": joint, "path": "rotation"}}
            )
        animations.append({"name": name, "samplers": samplers, "channels": channels})

    buffer = b"".join(chunks)
    document = {
        "asset": {"version": "2.0", "generator": "wormwood tools/retarget_animation"},
        "scene": 0,
        "scenes": [{"name": "clips", "nodes": [0]}],
        "nodes": nodes,
        "animations": animations,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(buffer)}],
    }
    text = json.dumps(document, separators=(",", ":")).encode("utf-8")
    text += b" " * (-len(text) % 4)
    buffer += b"\0" * (-len(buffer) % 4)
    with open(path, "wb") as handle:
        handle.write(struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(text) + 8 + len(buffer)))
        handle.write(struct.pack("<II", len(text), 0x4E4F534A))
        handle.write(text)
        handle.write(struct.pack("<II", len(buffer), 0x004E4942))
        handle.write(buffer)
