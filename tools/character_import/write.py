# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes one part file of a character to the engine's glTF contract.

The contract is in `docs/decisions/0009c-metahuman.md`, as changed by
0009d and 0020: a root node named after the character; under it the whole
skeleton (`pelvis` first) and one node `<Part>_LOD<n>` for each mesh, all
skinned to the one skin; one primitive a material; materials that link no
image and name their maps in `extras`; the body files also carry the
sockets and the two-key clip `stand`.
"""

import numpy as np

import glb as gltf

GENERATOR = "wormwood tools/character_import"
STAND = "stand"
# The two keys of `stand`, seconds (a clip needs a length).
STAND_KEYS = (1.0 / 24.0, 2.0 / 24.0)


def _material(name, material):
    pbr = {"metallicFactor": float(material.get("metallic", 0.0))}
    if "roughness" in material:
        pbr["roughnessFactor"] = float(material["roughness"])
    if "colour" in material:
        colour = [float(v) for v in material["colour"]]
        pbr["baseColorFactor"] = colour + [1.0] * (4 - len(colour))
    out = {"name": name, "pbrMetallicRoughness": pbr, "extras": dict(material.get("maps", {}))}
    if material.get("alpha"):
        out["alphaMode"] = material["alpha"]
        if material["alpha"] == "MASK":
            out["alphaCutoff"] = float(material.get("cutoff", 0.5))
    if material.get("double_sided"):
        out["doubleSided"] = True
    if "clearcoat" in material:
        factor, roughness = material["clearcoat"]
        out["extensions"] = {
            "KHR_materials_clearcoat": {
                "clearcoatFactor": float(factor),
                "clearcoatRoughnessFactor": float(roughness),
            }
        }
    return out


def _primitive(writer, mesh, material, target_names):
    attributes = {
        "POSITION": writer.accessor(mesh.positions, "VEC3", target=gltf.ARRAY_BUFFER, bounds=True),
        "NORMAL": writer.accessor(mesh.normals, "VEC3", target=gltf.ARRAY_BUFFER),
        "JOINTS_0": writer.accessor(mesh.joints, "VEC4", dtype="u1", target=gltf.ARRAY_BUFFER),
        "WEIGHTS_0": writer.accessor(mesh.weights, "VEC4", target=gltf.ARRAY_BUFFER),
    }
    if mesh.uv is not None:
        attributes["TEXCOORD_0"] = writer.accessor(mesh.uv, "VEC2", target=gltf.ARRAY_BUFFER)
        attributes["TANGENT"] = writer.accessor(mesh.tangents, "VEC4", target=gltf.ARRAY_BUFFER)
    if mesh.colour is not None:
        attributes["COLOR_0"] = writer.accessor(mesh.colour, "VEC4", target=gltf.ARRAY_BUFFER)
    primitive = {
        "attributes": attributes,
        "indices": writer.accessor(
            mesh.triangles.reshape(-1, 1), "SCALAR", dtype="<u4", target=gltf.ELEMENT_ARRAY_BUFFER
        ),
        "material": material,
        "mode": 4,
    }
    if target_names:
        empty = (np.zeros(0, dtype=np.uint32), np.zeros((0, 3)), np.zeros((0, 3)))
        primitive["targets"] = []
        for name in target_names:
            where, moved, turned = mesh.morphs.get(name, empty)
            primitive["targets"].append(
                {
                    "POSITION": writer.sparse(len(mesh), where, moved, "VEC3", bounds=True),
                    "NORMAL": writer.sparse(len(mesh), where, turned, "VEC3"),
                }
            )
    return primitive


def write_part(path, name, skeleton, nodes, materials, sockets=None, stand=None):
    """Writes a part file.

    `nodes`: [(node name, [(material name, Mesh), ...]), ...]; the meshes
    of one node list the same morph targets. `materials`: name -> what
    `_material` reads. `sockets`: name -> (joint name, world position).
    `stand`: joint name -> local rotation, for the body files.
    """
    writer = gltf.Writer(GENERATOR)
    doc = writer.doc
    doc["materials"], doc["meshes"] = [], []

    joint_nodes = []
    for i, joint in enumerate(skeleton.names):
        joint_nodes.append(
            writer.node(
                {
                    "name": joint,
                    "translation": [float(v) for v in skeleton.translations[i]],
                    "rotation": [float(v) for v in skeleton.rotations[i]],
                }
            )
        )
    for i, parent in enumerate(skeleton.parents):
        if parent >= 0:
            doc["nodes"][joint_nodes[parent]].setdefault("children", []).append(joint_nodes[i])
    for socket, (joint, position) in (sockets or {}).items():
        # Unrotated against the body, at `position`.
        local = skeleton.inverse_bind[skeleton.index[joint]] @ gltf.compose(position, (0, 0, 0, 1))
        node = writer.node(
            {
                "name": socket,
                "translation": [float(v) for v in local[:3, 3]],
                "rotation": [float(v) for v in gltf.matrix_quaternion(local)],
            }
        )
        doc["nodes"][joint_nodes[skeleton.index[joint]]].setdefault("children", []).append(node)

    inverse = skeleton.inverse_bind.transpose(0, 2, 1).reshape(-1, 16)
    doc["skins"] = [
        {
            "name": name,
            "joints": joint_nodes,
            "inverseBindMatrices": writer.accessor(inverse, "MAT4"),
        }
    ]

    material_index = {}
    children = [joint_nodes[skeleton.index["pelvis"]]]
    for node_name, primitives in nodes:
        target_names = sorted({target for _, mesh in primitives for target in mesh.morphs})
        mesh = {"name": node_name, "primitives": []}
        for material_name, part in primitives:
            if material_name not in material_index:
                material_index[material_name] = len(doc["materials"])
                doc["materials"].append(_material(material_name, materials[material_name]))
            mesh["primitives"].append(
                _primitive(writer, part, material_index[material_name], target_names)
            )
        if target_names:
            mesh["weights"] = [0.0] * len(target_names)
            mesh["extras"] = {"targetNames": target_names}
        doc["meshes"].append(mesh)
        children.append(writer.node({"name": node_name, "mesh": len(doc["meshes"]) - 1, "skin": 0}))

    if any("extensions" in material for material in doc["materials"]):
        doc["extensionsUsed"] = ["KHR_materials_clearcoat"]
    root = writer.node({"name": name, "children": children})
    doc["scenes"][0]["nodes"] = [root]

    if stand is not None:
        times = writer.accessor(np.array(STAND_KEYS).reshape(-1, 1), "SCALAR", bounds=True)
        samplers, channels = [], []
        for i, joint in enumerate(skeleton.names):
            rotation = np.tile(np.asarray(stand[joint], dtype=np.float32), (2, 1))
            samplers.append(
                {"input": times, "output": writer.accessor(rotation, "VEC4"), "interpolation": "LINEAR"}
            )
            channels.append(
                {"sampler": len(samplers) - 1, "target": {"node": joint_nodes[i], "path": "rotation"}}
            )
        doc["animations"] = [{"name": STAND, "samplers": samplers, "channels": channels}]

    return writer.save(path), doc
