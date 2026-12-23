#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Measures vehicle glTF files for an asset inventory.

Usage: python -I tools/vehicles/inspect_gltf.py <out.json> <scene.gltf>...

For every scene: nodes, meshes, primitives, triangles (as drawn, every
instance counted, and unique), bounds of the drawn geometry in the scene's
frame, materials, images (with the PNG's size), animations, morph targets,
and the nodes a vehicle's code cares about (wheels, collision, sockets,
lights). Nothing is written but the report. Standard library only.
"""
import array
import json
import math
import struct
import sys
from pathlib import Path

IDENTITY = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
COMPONENTS = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


def multiply(a: list[float], b: list[float]) -> list[float]:
    """Row-major 4 x 4 product a * b."""
    return [
        sum(a[row * 4 + k] * b[k * 4 + col] for k in range(4))
        for row in range(4)
        for col in range(4)
    ]


def local_matrix(node: dict) -> list[float]:
    if "matrix" in node:
        m = node["matrix"]  # column-major in the file
        return [m[col * 4 + row] for row in range(4) for col in range(4)]
    tx, ty, tz = node.get("translation", [0.0, 0.0, 0.0])
    x, y, z, w = node.get("rotation", [0.0, 0.0, 0.0, 1.0])
    sx, sy, sz = node.get("scale", [1.0, 1.0, 1.0])
    return [
        (1 - 2 * (y * y + z * z)) * sx, (2 * (x * y - z * w)) * sy, (2 * (x * z + y * w)) * sz, tx,
        (2 * (x * y + z * w)) * sx, (1 - 2 * (x * x + z * z)) * sy, (2 * (y * z - x * w)) * sz, ty,
        (2 * (x * z - y * w)) * sx, (2 * (y * z + x * w)) * sy, (1 - 2 * (x * x + y * y)) * sz, tz,
        0.0, 0.0, 0.0, 1.0,
    ]  # fmt: skip


def point(m: list[float], p) -> tuple[float, float, float]:
    x, y, z = p
    return (
        m[0] * x + m[1] * y + m[2] * z + m[3],
        m[4] * x + m[5] * y + m[6] * z + m[7],
        m[8] * x + m[9] * y + m[10] * z + m[11],
    )


class Scene:
    def __init__(self, path: Path):
        self.path = path
        self.gltf = json.loads(path.read_text(encoding="utf-8"))
        self.buffers = [
            (path.parent / buffer["uri"]).read_bytes() for buffer in self.gltf.get("buffers", [])
        ]
        self.positions: dict[int, array.array] = {}

    def accessor(self, index: int) -> array.array:
        accessor = self.gltf["accessors"][index]
        view = self.gltf["bufferViews"][accessor["bufferView"]]
        code = COMPONENTS[accessor["componentType"]]
        width = WIDTH[accessor["type"]]
        size = struct.calcsize(code) * width
        stride = view.get("byteStride", size)
        start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        data = self.buffers[view["buffer"]]
        out = array.array(code)
        if stride == size:
            out.frombytes(data[start : start + size * accessor["count"]])
        else:
            for i in range(accessor["count"]):
                out.frombytes(data[start + i * stride : start + i * stride + size])
        return out

    def mesh_positions(self, accessor: int) -> array.array:
        if accessor not in self.positions:
            self.positions[accessor] = self.accessor(accessor)
        return self.positions[accessor]


def png_size(path: Path):
    if not path.is_file():
        return None
    with path.open("rb") as f:
        head = f.read(26)
    if head[:8] != b"\x89PNG\r\n\x1a\n":
        return None
    width, height, depth, colour = struct.unpack(">IIBB", head[16:26])
    return {"width": width, "height": height, "bit_depth": depth, "colour_type": colour}


def triangles_of(scene: Scene, primitive: dict) -> int:
    if primitive.get("mode", 4) != 4:
        return 0
    if "indices" in primitive:
        return scene.gltf["accessors"][primitive["indices"]]["count"] // 3
    return scene.gltf["accessors"][primitive["attributes"]["POSITION"]]["count"] // 3


def inspect(path: Path) -> dict:
    scene = Scene(path)
    gltf = scene.gltf
    nodes = gltf.get("nodes", [])
    meshes = gltf.get("meshes", [])
    parent = {}
    world = {}
    stack = [(root, IDENTITY) for root in gltf["scenes"][gltf.get("scene", 0)]["nodes"]]
    while stack:
        index, above = stack.pop()
        world[index] = multiply(above, local_matrix(nodes[index]))
        for child in nodes[index].get("children", []):
            parent[child] = index
            stack.append((child, world[index]))

    low = [math.inf] * 3
    high = [-math.inf] * 3
    drawn = 0
    instances = 0
    node_bounds = {}
    for index, matrix in world.items():
        node = nodes[index]
        if "mesh" not in node:
            continue
        instances += 1
        n_low = [math.inf] * 3
        n_high = [-math.inf] * 3
        for primitive in meshes[node["mesh"]]["primitives"]:
            drawn += triangles_of(scene, primitive)
            data = scene.mesh_positions(primitive["attributes"]["POSITION"])
            for i in range(0, len(data), 3):
                p = point(matrix, data[i : i + 3])
                for axis in range(3):
                    if p[axis] < n_low[axis]:
                        n_low[axis] = p[axis]
                    if p[axis] > n_high[axis]:
                        n_high[axis] = p[axis]
        node_bounds[node.get("name", str(index))] = (n_low, n_high)
        for axis in range(3):
            low[axis] = min(low[axis], n_low[axis])
            high[axis] = max(high[axis], n_high[axis])

    unique = sum(triangles_of(scene, p) for mesh in meshes for p in mesh["primitives"])
    primitives = sum(len(mesh["primitives"]) for mesh in meshes)
    morph_meshes = {
        mesh.get("name", str(i)): len(mesh["primitives"][0].get("targets", []))
        for i, mesh in enumerate(meshes)
        if mesh["primitives"][0].get("targets")
    }

    def texture_uri(reference):
        if reference is None:
            return None
        return gltf["images"][gltf["textures"][reference["index"]]["source"]]["uri"]

    materials = []
    for material in gltf.get("materials", []):
        pbr = material.get("pbrMetallicRoughness", {})
        materials.append(
            {
                "name": material.get("name"),
                "alpha_mode": material.get("alphaMode", "OPAQUE"),
                "alpha_cutoff": material.get("alphaCutoff"),
                "double_sided": material.get("doubleSided", False),
                "base_color_factor": pbr.get("baseColorFactor"),
                "metallic_factor": pbr.get("metallicFactor"),
                "roughness_factor": pbr.get("roughnessFactor"),
                "emissive_factor": material.get("emissiveFactor"),
                "base_color": texture_uri(pbr.get("baseColorTexture")),
                "orm": texture_uri(pbr.get("metallicRoughnessTexture")),
                "occlusion": texture_uri(material.get("occlusionTexture")),
                "normal": texture_uri(material.get("normalTexture")),
                "emissive": texture_uri(material.get("emissiveTexture")),
                "extensions": sorted(material.get("extensions", {})),
            }
        )

    images = []
    for image in gltf.get("images", []):
        file = path.parent / image["uri"]
        images.append(
            {"uri": image["uri"], "exists": file.is_file(), "png": png_size(file),
             "bytes": file.stat().st_size if file.is_file() else None}
        )  # fmt: skip

    animations = []
    for animation in gltf.get("animations", []):
        end = 0.0
        channels = []
        for channel in animation["channels"]:
            sampler = animation["samplers"][channel["sampler"]]
            end = max(end, gltf["accessors"][sampler["input"]]["max"][0])
            channels.append(
                f'{nodes[channel["target"]["node"]].get("name")}.{channel["target"]["path"]}'
            )
        animations.append({"name": animation.get("name"), "seconds": end, "channels": channels})

    def described(index: int) -> dict:
        node = nodes[index]
        matrix = world[index]
        extras = node.get("extras", {})
        out = {
            "name": node.get("name"),
            "parent": nodes[parent[index]].get("name") if index in parent else None,
            "world": [round(matrix[3], 6), round(matrix[7], 6), round(matrix[11], 6)],
            "mesh": node.get("mesh"),
            "role": extras.get("role"),
        }
        if extras.get("role") == "collision":
            points = extras.get("points", [])
            half = extras.get("halfExtents")
            if not points and half:
                points = [
                    [sx * half[0], sy * half[1], sz * half[2]]
                    for sx in (-1, 1) for sy in (-1, 1) for sz in (-1, 1)
                ]  # fmt: skip
            placed = [point(matrix, p) for p in points]
            out.update(
                shape=extras.get("shape"),
                points=len(extras.get("points", [])),
                half_extents=half,
                world_min=[round(min(p[a] for p in placed), 4) for a in range(3)] if placed else None,
                world_max=[round(max(p[a] for p in placed), 4) for a in range(3)] if placed else None,
                extras_keys=sorted(extras),
            )
        return out

    named = {node.get("name"): i for i, node in enumerate(nodes) if i in world}
    groups = {
        "wheels": [n for n in named if n and n.startswith("wheel_")],
        "hubs": [n for n in named if n and (n.startswith("hub_") or n.startswith("axle_"))],
        "collision": [n for n in named if n and n.startswith("col_")],
        "sockets": [n for n in named if n and n.startswith("socket_")],
        "lights": [n for n in named if n and n.startswith("light_")],
    }
    wheel_sizes = {}
    for name in groups["wheels"]:
        if name in node_bounds:
            n_low, n_high = node_bounds[name]
            wheel_sizes[name] = [round(n_high[a] - n_low[a], 4) for a in range(3)]

    return {
        "file": path.as_posix(),
        "generator": gltf["asset"].get("generator"),
        "copyright": gltf["asset"].get("copyright"),
        "extensions_used": gltf.get("extensionsUsed", []),
        "extensions_required": gltf.get("extensionsRequired", []),
        "root": {
            "name": nodes[gltf["scenes"][0]["nodes"][0]].get("name"),
            "extras": nodes[gltf["scenes"][0]["nodes"][0]].get("extras"),
        },
        "nodes": len(nodes),
        "nodes_in_scene": len(world),
        "meshes": len(meshes),
        "mesh_instances": instances,
        "primitives": primitives,
        "triangles": drawn,
        "triangles_unique": unique,
        "bounds_min": [round(v, 4) for v in low],
        "bounds_max": [round(v, 4) for v in high],
        "size": [round(high[a] - low[a], 4) for a in range(3)],
        "buffers": [
            {"uri": b["uri"], "bytes": b["byteLength"]} for b in gltf.get("buffers", [])
        ],
        "skins": len(gltf.get("skins", [])),
        "cameras": len(gltf.get("cameras", [])),
        "morph_meshes": morph_meshes,
        "materials": materials,
        "images": images,
        "animations": animations,
        "node_names": sorted(n for n in named if n),
        "mesh_node_bounds": {
            name: [[round(v, 4) for v in n_low], [round(v, 4) for v in n_high]]
            for name, (n_low, n_high) in sorted(node_bounds.items())
        },
        "groups": {
            key: [described(named[n]) for n in sorted(names)] for key, names in groups.items()
        },
        "wheel_mesh_sizes": wheel_sizes,
        "empty_mesh_collision": [
            n for n in groups["collision"] if nodes[named[n]].get("mesh") is not None
        ],
    }


def main() -> None:
    if len(sys.argv) < 3:
        raise SystemExit(__doc__)
    report = [inspect(Path(scene)) for scene in sys.argv[2:]]
    Path(sys.argv[1]).write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8")
    for entry in report:
        print(
            f'{entry["file"]}: {entry["nodes"]} nodes, {entry["triangles"]} triangles, '
            f'size {entry["size"]}'
        )


if __name__ == "__main__":
    main()
