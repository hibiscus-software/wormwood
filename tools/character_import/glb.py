# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Reading and writing .glb files with numpy.

The sources are read here and not through Blender's importer, and the
character files are written here and not through its exporter: a vertex of
the source keeps its index all the way, which is what lets morph targets
and weights be carried from one file to another by index, and nothing
between the source and the engine reorders, welds or splits it.

Matrices are 4x4, column vectors (point' = M @ point); quaternions are
x, y, z, w as glTF stores them.
"""

import json
import struct

import numpy as np

_WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
_DTYPE = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
_CODE = {"i1": 5120, "u1": 5121, "<i2": 5122, "<u2": 5123, "<u4": 5125, "<f4": 5126}
_NORMALISED = {"u1": 255.0, "<u2": 65535.0, "i1": 127.0, "<i2": 32767.0}
ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER = 34962, 34963


def quaternion_matrix(q):
    x, y, z, w = (float(v) for v in q)
    return np.array(
        [
            [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
            [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
            [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
        ]
    )


def matrix_quaternion(m):
    """The rotation of a 3x3 (or the upper 3x3 of a 4x4) as x, y, z, w."""
    m = np.asarray(m, dtype=np.float64)[:3, :3]
    trace = m[0, 0] + m[1, 1] + m[2, 2]
    if trace > 0.0:
        s = 2.0 * np.sqrt(trace + 1.0)
        q = [(m[2, 1] - m[1, 2]) / s, (m[0, 2] - m[2, 0]) / s, (m[1, 0] - m[0, 1]) / s, 0.25 * s]
    elif m[0, 0] > m[1, 1] and m[0, 0] > m[2, 2]:
        s = 2.0 * np.sqrt(1.0 + m[0, 0] - m[1, 1] - m[2, 2])
        q = [0.25 * s, (m[0, 1] + m[1, 0]) / s, (m[0, 2] + m[2, 0]) / s, (m[2, 1] - m[1, 2]) / s]
    elif m[1, 1] > m[2, 2]:
        s = 2.0 * np.sqrt(1.0 + m[1, 1] - m[0, 0] - m[2, 2])
        q = [(m[0, 1] + m[1, 0]) / s, 0.25 * s, (m[1, 2] + m[2, 1]) / s, (m[0, 2] - m[2, 0]) / s]
    else:
        s = 2.0 * np.sqrt(1.0 + m[2, 2] - m[0, 0] - m[1, 1])
        q = [(m[0, 2] + m[2, 0]) / s, (m[1, 2] + m[2, 1]) / s, 0.25 * s, (m[1, 0] - m[0, 1]) / s]
    q = np.array(q)
    return q / np.linalg.norm(q)


def compose(translation, rotation):
    """A 4x4 from a translation and a quaternion."""
    out = np.eye(4)
    out[:3, :3] = quaternion_matrix(rotation)
    out[:3, 3] = translation
    return out


class Glb:
    """A .glb file: its JSON document and its binary chunk, read on demand."""

    def __init__(self, path):
        self.path = path
        with open(path, "rb") as handle:
            magic, _version, _length = struct.unpack("<4sII", handle.read(12))
            if magic != b"glTF":
                raise SystemExit(f"{path}: not a .glb file")
            size, _kind = struct.unpack("<II", handle.read(8))
            self.doc = json.loads(handle.read(size))
            _size, _kind = struct.unpack("<II", handle.read(8))
            offset = handle.tell()
        self.data = np.memmap(path, dtype=np.uint8, mode="r", offset=offset)
        self.nodes = self.doc["nodes"]
        self.parent = {}
        for index, node in enumerate(self.nodes):
            for child in node.get("children", []):
                self.parent[child] = index
        self.by_name = {}
        for index, node in enumerate(self.nodes):
            self.by_name.setdefault(node.get("name"), index)

    def _view(self, view_index, extra, dtype, count, width):
        view = self.doc["bufferViews"][view_index]
        offset = view.get("byteOffset", 0) + extra
        size = width * dtype.itemsize
        stride = view.get("byteStride", 0) or size
        if stride == size:
            return np.frombuffer(self.data, dtype=dtype, count=count * width, offset=offset).reshape(
                count, width
            )
        raw = np.lib.stride_tricks.as_strided(
            self.data[offset:], shape=(count, size), strides=(stride, 1)
        )
        return np.ascontiguousarray(raw).view(dtype).reshape(count, width)

    def accessor(self, index):
        """An accessor as an array of (count, width); normalised integers
        come back as floats in 0..1, sparse accessors filled in."""
        accessor = self.doc["accessors"][index]
        width = _WIDTH[accessor["type"]]
        kind = _DTYPE[accessor["componentType"]]
        dtype = np.dtype(kind)
        count = accessor["count"]
        if "bufferView" in accessor:
            out = np.array(
                self._view(accessor["bufferView"], accessor.get("byteOffset", 0), dtype, count, width)
            )
        else:
            out = np.zeros((count, width), dtype=dtype)
        if "sparse" in accessor:
            sparse = accessor["sparse"]
            where = self._view(
                sparse["indices"]["bufferView"],
                sparse["indices"].get("byteOffset", 0),
                np.dtype(_DTYPE[sparse["indices"]["componentType"]]),
                sparse["count"],
                1,
            )[:, 0]
            out[where] = self._view(
                sparse["values"]["bufferView"],
                sparse["values"].get("byteOffset", 0),
                dtype,
                sparse["count"],
                width,
            )
        if accessor.get("normalized"):
            out = out.astype(np.float32) / _NORMALISED[kind]
        return out

    def local(self, index):
        node = self.nodes[index]
        if "matrix" in node:
            return np.array(node["matrix"], dtype=np.float64).reshape(4, 4).T
        out = compose(node.get("translation", (0, 0, 0)), node.get("rotation", (0, 0, 0, 1)))
        out[:3, :3] = out[:3, :3] * np.array(node.get("scale", (1, 1, 1)), dtype=np.float64)
        return out

    def world(self, index):
        out = self.local(index)
        while index in self.parent:
            index = self.parent[index]
            out = self.local(index) @ out
        return out

    def mesh_node(self, name):
        """(node index, node, mesh) of the node of that name."""
        if name not in self.by_name:
            raise SystemExit(f"{self.path}: no node {name!r}")
        index = self.by_name[name]
        node = self.nodes[index]
        if "mesh" not in node:
            raise SystemExit(f"{self.path}: {name!r} has no mesh")
        return index, node, self.doc["meshes"][node["mesh"]]

    def skin(self, node):
        """(joint names, inverse bind matrices) of a skinned node."""
        skin = self.doc["skins"][node["skin"]]
        names = [self.nodes[joint].get("name") for joint in skin["joints"]]
        inverse = self.accessor(skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
        return names, inverse.astype(np.float64)

    def image(self, texture_index):
        """(bytes, mime type) of the image a texture points at."""
        image = self.doc["images"][self.doc["textures"][texture_index]["source"]]
        view = self.doc["bufferViews"][image["bufferView"]]
        start = view.get("byteOffset", 0)
        return bytes(self.data[start : start + view["byteLength"]]), image["mimeType"]


class Writer:
    """Builds a .glb: add accessors, fill `doc`, then `save`."""

    def __init__(self, generator):
        self.doc = {
            "asset": {"version": "2.0", "generator": generator},
            "scene": 0,
            "scenes": [{"name": "Scene", "nodes": []}],
            "nodes": [],
            "accessors": [],
            "bufferViews": [],
            "buffers": [{}],
        }
        self.chunks = []
        self.size = 0

    def _view(self, data, target=None):
        blob = data.tobytes()
        self.chunks.append(blob)
        view = {"buffer": 0, "byteOffset": self.size, "byteLength": len(blob)}
        if target is not None:
            view["target"] = target
        self.size += len(blob)
        pad = -self.size % 4
        if pad:
            self.chunks.append(b"\0" * pad)
            self.size += pad
        self.doc["bufferViews"].append(view)
        return len(self.doc["bufferViews"]) - 1

    def accessor(self, array, kind, dtype="<f4", target=None, bounds=False):
        """A dense accessor of `array` (count, width)."""
        data = np.ascontiguousarray(array, dtype=np.dtype(dtype)).reshape(len(array), _WIDTH[kind])
        accessor = {
            "bufferView": self._view(data, target),
            "componentType": _CODE[dtype],
            "count": int(len(data)),
            "type": kind,
        }
        if bounds:
            accessor["min"] = [float(v) for v in data.min(axis=0)]
            accessor["max"] = [float(v) for v in data.max(axis=0)]
        self.doc["accessors"].append(accessor)
        return len(self.doc["accessors"]) - 1

    def sparse(self, count, where, values, kind, bounds=False):
        """An accessor of `count` zero rows with `values` at rows `where`."""
        values = np.ascontiguousarray(values, dtype=np.float32).reshape(len(where), _WIDTH[kind])
        if not len(where):
            # An accessor with neither a view nor sparse rows is legal but
            # read differently by different loaders: one zero row is not.
            where, values = np.zeros(1), np.zeros((1, _WIDTH[kind]), dtype=np.float32)
        accessor = {
            "componentType": 5126,
            "count": int(count),
            "type": kind,
            "sparse": {
                "count": int(len(where)),
                "indices": {
                    "bufferView": self._view(np.ascontiguousarray(where, dtype="<u4")),
                    "componentType": 5125,
                },
                "values": {"bufferView": self._view(values)},
            },
        }
        if bounds:
            accessor["min"] = [float(v) for v in np.minimum(values.min(axis=0), 0.0)]
            accessor["max"] = [float(v) for v in np.maximum(values.max(axis=0), 0.0)]
        self.doc["accessors"].append(accessor)
        return len(self.doc["accessors"]) - 1

    def node(self, node):
        self.doc["nodes"].append(node)
        return len(self.doc["nodes"]) - 1

    def save(self, path):
        self.doc["buffers"][0]["byteLength"] = self.size
        document = {key: value for key, value in self.doc.items() if value not in ([], {})}
        text = json.dumps(document, separators=(",", ":")).encode("utf-8")
        text += b" " * (-len(text) % 4)
        total = 12 + 8 + len(text) + 8 + self.size
        with open(path, "wb") as handle:
            handle.write(struct.pack("<4sII", b"glTF", 2, total))
            handle.write(struct.pack("<I4s", len(text), b"JSON"))
            handle.write(text)
            handle.write(struct.pack("<I4s", self.size, b"BIN\0"))
            for chunk in self.chunks:
                handle.write(chunk)
        return total
