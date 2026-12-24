# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Turns a character delivered as .glb files into the engine's part files.

Run by `tools/character_import/run.py convert`, headless:

    blender --background --factory-startup --python convert.py -- \
        <characters/name.json> <repo root>

Reads the untouched sources in `assets/source/characters/<name>/` and
writes

    assets/models/characters/<name>/<part>.near.glb   first level of detail
    assets/models/characters/<name>/<part>.far.glb    second and third
    assets/source/characters/<name>/report.json       what was found (local)

to the same contract as the MetaHuman pipeline's files (`write.py`), so the
engine reads them through `assets/data/characters.ron` like any other.

The source comes as two files that complete each other. The look file has
the surface as it is meant to look, its textures and its face morph
targets, on 52 joints. The fit reference has the same surface, vertex for
vertex, on the 342 joints of Unreal's skeleton with Unreal's weights. The
character made here is the look file's surface with the fit reference's
weights, on the contract's 101 joints (`skeleton.py`).
"""

import json
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "metahuman", "blender"))

import briefs  # noqa: E402
import contract  # noqa: E402
import cover as covers  # noqa: E402
import garments  # noqa: E402
import glb as gltf  # noqa: E402
import mesh as meshes  # noqa: E402
import parts  # noqa: E402
import reduce  # noqa: E402
import skeleton as skeletons  # noqa: E402
import textures  # noqa: E402
import write  # noqa: E402


def log(message):
    print(f"[character_import] {message}", flush=True)


def percentiles(values):
    values = np.asarray(values, dtype=np.float64) * 1000.0
    return {
        "median_mm": round(float(np.median(values)), 2),
        "p99_mm": round(float(np.percentile(values, 99)), 2),
        "max_mm": round(float(values.max()), 2),
    }


# --------------------------------------------------------------------------
# Skeleton and skin (handoff 11b, step 1)


def same_surface(look, fit, node):
    """Proves that `node` is the same mesh in both files, vertex for
    vertex: the same triangles over the same indices and the same texture
    coordinates at every index, in every layout."""
    _, _, look_mesh = look.mesh_node(node)
    _, _, fit_mesh = fit.mesh_node(node)
    a, b = look_mesh["primitives"][0], fit_mesh["primitives"][0]
    found = {
        "vertices": [
            int(look.doc["accessors"][a["attributes"]["POSITION"]]["count"]),
            int(fit.doc["accessors"][b["attributes"]["POSITION"]]["count"]),
        ],
        "triangles_equal": bool(np.array_equal(look.accessor(a["indices"]), fit.accessor(b["indices"]))),
    }
    for layout in ("TEXCOORD_0", "TEXCOORD_1"):
        if layout in a["attributes"] and layout in b["attributes"]:
            first = look.accessor(a["attributes"][layout])
            second = fit.accessor(b["attributes"][layout])
            found[layout.lower() + "_max_difference"] = (
                float(np.abs(first - second).max()) if first.shape == second.shape else None
            )
    same = (
        found["vertices"][0] == found["vertices"][1]
        and found["triangles_equal"]
        and all(value == 0.0 for key, value in found.items() if key.endswith("_max_difference"))
    )
    return same, found


def eye_centre(look, node):
    index, _, mesh = look.mesh_node(node)
    part = meshes.read_primitive(look, index, mesh["primitives"][0])
    return (part.positions.min(axis=0) + part.positions.max(axis=0)).astype(np.float64) * 0.5


def fit_pose(fit, node, skeleton, fold):
    """The fit reference's own rest (arms straight out) as world matrices
    of the contract joints, and its surface with the contract's weights."""
    index, source_node, mesh = fit.mesh_node(node)
    part = meshes.read_primitive(fit, index, mesh["primitives"][0], fold)
    names, inverse = fit.skin(source_node)
    world = np.array(
        [np.linalg.inv(inverse[names.index(name)]) if name in names else np.eye(4) for name in skeleton.names]
    )
    return part, world


def surface_point(body, origin, direction, fallback):
    """Where a ray from outside the body towards `origin` first meets it."""
    origin, direction = np.asarray(origin, dtype=np.float64), np.asarray(direction, dtype=np.float64)
    hits = meshes.ray_hits(body, origin + direction, -direction)
    return origin + direction * (1.0 - hits[0]) if len(hits) else origin + direction * fallback


def sockets_of(skeleton, body, crown):
    """Where things are attached, as the MetaHuman converter places them
    (`add_sockets` in tools/metahuman/blender/convert.py): found on the
    surface, so they follow the body's shape. +X is the character's left,
    +Y up, +Z forward."""
    at = skeleton.position
    front, back = (0.0, 0.0, 1.0), (0.0, 0.0, -1.0)
    upper_back = surface_point(body, at("spine_04"), back, 0.12)
    sockets = {
        "socket_head": ("head", np.array([0.0, crown, at("head")[2]])),
        "socket_back": ("spine_04", upper_back),
        "socket_chest": ("spine_04", surface_point(body, at("spine_04"), front, 0.12)),
        "socket_belt": ("pelvis", surface_point(body, at("pelvis"), front, 0.12)),
        # The mount of the worn packs: on `spine_03`, where `socket_back` is.
        "BB102_Socket": ("spine_03", upper_back),
    }
    for side, outward in (("l", (1.0, 0.0, 0.0)), ("r", (-1.0, 0.0, 0.0))):
        hand, knuckle = at(f"hand_{side}"), at(f"middle_01_{side}")
        sockets[f"socket_hand_{side}"] = (f"hand_{side}", hand + (knuckle - hand) * 0.6)
        thigh, calf = at(f"thigh_{side}"), at(f"calf_{side}")
        along = thigh + (calf - thigh) * 0.35
        sockets[f"socket_thigh_{side}"] = (f"thigh_{side}", surface_point(body, along, outward, 0.09))
    if sorted(sockets) != sorted(contract.SOCKETS):
        raise SystemExit("the sockets made are not the contract's")
    return sockets


def build_skin(spec, look, fit, report):
    """The skeleton and the whole body skinned to it."""
    node = spec["body"]
    same, found = same_surface(look, fit, node)
    report["vertex_order"] = {"same": same, **found}
    if not same:
        raise SystemExit(
            f"{node!r} is not the same mesh in the look file and the fit reference: {found}"
        )
    log(f"vertex order: {node!r} is the same mesh in both files ({found['vertices'][0]} vertices)")

    index, source_node, source_mesh = look.mesh_node(node)
    look_names, look_inverse = look.skin(source_node)
    pelvis_at = np.linalg.inv(look_inverse[look_names.index("mixamorig:Hips")])[:3, 3]
    centres = [eye_centre(look, spec["eyes"][side]) for side in ("l", "r")]
    skeleton, found = skeletons.build(list(contract.JOINTS), fit, centres, pelvis_at)
    report["skeleton"] = found
    distance, joint = skeletons.check_against_look(skeleton, look_names, look_inverse)
    report["skeleton"]["furthest_from_look_joint_mm"] = [round(distance * 1000, 3), joint]
    log(
        f"skeleton: {found['source_joints']} joints reduced to {len(skeleton.names)}; in the "
        f"contract's pose every joint is within {distance * 1000:.2f} mm of the look file's"
    )
    differs = [(angle, name) for angle, name in found["rest_rotation_differs_deg"] if angle > 3.0]
    log(
        f"  the fit reference itself rests otherwise: {len(differs)} joints differ from the "
        f"contract by more than 3 degrees, most {differs[0][1]} by {differs[0][0]:.1f}"
    )

    fold = skeletons.fold(skeleton, fit)
    body = meshes.read_primitive(
        look, index, source_mesh["primitives"][0], None, source_mesh.get("extras", {}).get("targetNames")
    )
    posed, fit_world = fit_pose(fit, node, skeleton, fold)
    before = int((posed.weights > 0.0).sum(axis=1).max())
    body.joints, body.weights = meshes.merge_weights(posed.joints, posed.weights, contract.MAX_INFLUENCES)
    helpers = sum(1 for name in fold if name not in skeleton.index)
    report["weights"] = {
        "helper_joints_folded": helpers,
        "most_influences_in_source": before,
        "most_influences_after": int((body.weights > 0.0).sum(axis=1).max()),
    }

    # The fit reference's surface carried from its own rest into the
    # contract's pose by these weights, against the look file's surface.
    posed.joints, posed.weights = body.joints, body.weights
    rest = skeletons.Skeleton(skeleton.names, skeleton.parents, skeleton.rotations, skeleton.translations)
    rest.inverse_bind = np.linalg.inv(fit_world)
    carried = rest.skin(posed, skeleton.world)
    gap = np.linalg.norm(carried - body.positions, axis=1)
    dominant = np.array(skeleton.names, dtype=object)[body.dominant_joint()]
    report["look_against_skinned_fit"] = {"all": percentiles(gap)}
    for part, joints in contract.BODY_PARTS.items():
        report["look_against_skinned_fit"][part] = percentiles(gap[np.isin(dominant, joints)])
    log(
        "  look surface against the fit surface skinned into the pose: median "
        f"{np.median(gap) * 1000:.2f} mm, worst {gap.max() * 1000:.1f} mm "
        f"(at {dominant[gap.argmax()]})"
    )
    return skeleton, body


# --------------------------------------------------------------------------
# Face morph targets (step 2)


def kept_targets(part, floor, report, name):
    """Leaves a mesh the targets that move it, and notes which."""
    before = sorted(part.morphs)
    reach = part.prune_morphs(floor)
    report.setdefault("morph_targets", {})[name] = {
        "kept": {target: round(far * 1000, 2) for target, far in sorted(reach.items())},
        "dropped": [target for target in before if target not in reach],
    }
    log(f"morph targets: {name} keeps {len(reach)} of {len(before)}")
    return part


def rigid_part(look, node, joint, floor, report, name):
    """A mesh of the look file that hangs on one joint (the eyes, teeth,
    lashes and brows all do), with the targets that move it."""
    index, _, mesh = look.mesh_node(node)
    names = mesh.get("extras", {}).get("targetNames")
    if len(mesh["primitives"]) != 1:
        raise SystemExit(f"{node!r} has {len(mesh['primitives'])} primitives, one was expected")
    part = meshes.read_primitive(look, index, mesh["primitives"][0], None, names)
    part.bind_to(joint)
    return kept_targets(part, floor, report, name).finish()


# --------------------------------------------------------------------------
# Parts (step 3)


def split_body(body, skeleton, spec, floor, report):
    """The body cut into the head and the contract's parts. The face's
    morph targets must all end up in the head."""
    found = parts.split(body, skeleton, contract.BODY_PARTS, spec["neck_cut_m"])
    counts = {}
    for part, mesh in found.items():
        reach = mesh.prune_morphs(floor)
        if part != parts.HEAD and reach:
            target, far = max(reach.items(), key=lambda item: item[1])
            raise SystemExit(
                f"the neck cut at {spec['neck_cut_m']} m is too high: {target} moves the "
                f"{part} below it by {far * 1000:.2f} mm"
            )
        counts[part] = {"vertices": len(mesh), "triangles": mesh.triangle_count}
    if sum(count["triangles"] for count in counts.values()) != body.triangle_count:
        raise SystemExit("the body's parts do not add up to the body")
    report["parts"] = counts
    log("parts: " + ", ".join(f"{part} {count['triangles']}" for part, count in counts.items()))
    return found


# --------------------------------------------------------------------------
# Materials and maps (step 5)


def source_material(look, node):
    _, _, mesh = look.mesh_node(node)
    return look.doc["materials"][mesh["primitives"][0]["material"]]


def build_materials(spec, look, texture_dir, report):
    """The materials of the part files, and their maps written out as
    PNG. A material names its maps by file stem (`extras`); the engine
    loads `<stem>.<tier>.ktx2` from the character's texture folder."""
    os.makedirs(texture_dir, exist_ok=True)
    maps = {}

    def out(stem):
        maps[stem] = os.path.join(texture_dir, f"{stem}.png")
        return maps[stem]

    def pbr(material, prefix, normal_scale=True):
        """Copies out what a source material links and names it."""
        found = {}
        colour = material["pbrMetallicRoughness"].get("baseColorTexture")
        if colour:
            textures.copy(look, colour["index"], out(f"{prefix}_BaseColor"))
            found["base_color"] = f"{prefix}_BaseColor"
        packed = material["pbrMetallicRoughness"].get("metallicRoughnessTexture")
        if packed:
            # glTF packs occlusion, roughness and metallic in R, G and B,
            # which is the engine's `_ORM` as it stands.
            textures.copy(look, packed["index"], out(f"{prefix}_ORM"))
            found["orm"] = f"{prefix}_ORM"
        normal = material.get("normalTexture")
        if normal:
            scale = normal.get("scale", 1.0)
            if scale == 1.0:
                textures.copy(look, normal["index"], out(f"{prefix}_Normal"))
            else:
                textures.flattened_normal(look, normal["index"], scale, out(f"{prefix}_Normal"))
            found["normal"] = f"{prefix}_Normal"
        return found

    def factors(material):
        rough = material["pbrMetallicRoughness"].get("roughnessFactor", 1.0)
        found = {"roughness": rough}
        if material.get("alphaMode"):
            found["alpha"] = material["alphaMode"]
            found["cutoff"] = material.get("alphaCutoff", 0.5)
        if material.get("doubleSided"):
            found["double_sided"] = True
        coat = material.get("extensions", {}).get("KHR_materials_clearcoat")
        if coat:
            found["clearcoat"] = (coat.get("clearcoatFactor", 0.0), coat.get("clearcoatRoughnessFactor", 0.0))
        return found

    skin = source_material(look, spec["body"])
    skin_maps = pbr(skin, "body")
    # The skin tint reaches all of the skin: nothing is kept out of it.
    textures.flat(0.0, out("body_TintMask"))
    skin_maps["tint_mask"] = "body_TintMask"
    materials = {
        # Head and body are one surface with one set of maps.
        "skin_body": {**factors(skin), "maps": skin_maps},
        "skin_head": {**factors(skin), "maps": skin_maps},
    }
    for side in ("l", "r"):
        eye = source_material(look, spec["eyes"][side])
        materials[f"eye_{side}"] = {**factors(eye), "maps": pbr(eye, f"eye_{side}")}
    for part, node in list(spec["face"].items()) + [("Brows", spec["brows"]), ("Hair", spec["hair"])]:
        material = source_material(look, node)
        materials[part.lower()] = {**factors(material), "maps": pbr(material, part.lower())}
    # The cards are blended in the source. A head of blended cards is
    # drawn in no sure order, so they are cut out instead, as the engine's
    # hair is: their vertices' alpha fades each card out at its tip.
    materials["hair"].update(alpha="MASK", cutoff=spec["hair_cutoff"])
    materials["briefs"] = {
        "roughness": spec["briefs"]["roughness"],
        "colour": spec["briefs"]["colour"],
        "maps": {},
    }
    report["maps"] = sorted(maps)
    log(f"maps: {len(maps)} written to {texture_dir}")
    return materials


# --------------------------------------------------------------------------
# Levels of detail (step 4)


# The parts of the face that have a file of their own; the rest go in
# the head's.
OWN_FILE = {"Brows": "brows", "Hair": "hair"}


def build_levels(spec, skeleton, body, eyes, face, floor, cover, report):  # noqa: C901
    """Per level of detail, the nodes of each file: {"body": [...],
    "head": [...], "brows": [...]}, each a list of (node name without the
    level, [(material, mesh), ...]).

    The skin of a body part that a garment covers goes to nodes of its
    own (`cover.py`).

    The skin is reduced whole and cut into its parts afterwards, so the
    parts of a level meet along the same vertices. Morph targets stay on
    the first level only.
    """
    budget = spec["levels"]
    surfaces = {}

    def reduced(key, mesh, triangles, lod):
        if triangles is None:
            return mesh
        if triangles == 0:
            return None
        if key in spec["strands"]:
            out = reduce.thin(mesh, triangles)
        else:
            if key not in surfaces:
                surfaces[key] = reduce.Surface(mesh)
            out = reduce.decimate(mesh, triangles, surfaces[key], morphs=lod == 0)
        if lod == 0:
            out.prune_morphs(floor)
        else:
            out.morphs = {}
        return out

    levels = []
    report["levels"] = []
    waist, leg = briefs.lines(skeleton, body, spec["briefs"])
    report["briefs"] = {"waist_m": round(waist, 4), "leg_m": round(leg, 4)}
    for lod in range(3):
        skin = reduced("skin", body, budget["skin"][lod], lod)
        found = split_body(skin, skeleton, spec, floor, report if lod == 0 else {})
        files = {"head": [("Head", [("skin_head", found.pop(parts.HEAD))])], "brows": [], "hair": []}
        files["body"] = [
            (node, [("skin_body", piece)])
            for part, mesh in found.items()
            for node, piece in cover.split(part, mesh)
        ]
        files["body"].append(("Briefs", [("briefs", briefs.build(skin, skeleton, waist, leg, spec["briefs"]))]))
        pair = [
            (f"eye_{side}", reduced(f"eye_{side}", eyes[side], budget["Eyes"][lod] and budget["Eyes"][lod] // 2, lod))
            for side in ("l", "r")
        ]
        files["head"].append(("Eyes", pair))
        for part, mesh in face.items():
            less = reduced(part, mesh, budget[part][lod], lod)
            if less is not None:
                files[OWN_FILE.get(part, "head")].append((part, [(part.lower(), less)]))
        count = {
            node: sum(mesh.triangle_count for _, mesh in primitives)
            for nodes in files.values()
            for node, primitives in nodes
        }
        count["all"] = sum(count.values())
        report["levels"].append(count)
        log(f"level {lod}: {count['all']} triangles (" + ", ".join(f"{k} {v}" for k, v in count.items() if k != "all") + ")")
        levels.append(files)
    return levels


# --------------------------------------------------------------------------


def main():
    arguments = sys.argv[sys.argv.index("--") + 1 :]
    spec_path, root = arguments[:2]
    with open(spec_path, encoding="utf-8") as handle:
        spec = json.load(handle)
    name = spec["name"]
    source_dir = os.path.join(root, "assets", "source", "characters", name)
    model_dir = os.path.join(root, "assets", "models", "characters", name)
    sources = {}
    for key, file in spec["sources"].items():
        path = os.path.join(source_dir, file)
        if not os.path.isfile(path):
            raise SystemExit(f"{path} is missing: copy the character's files there")
        sources[key] = gltf.Glb(path)
    look, fit = sources["look"], sources["fit"]
    os.makedirs(model_dir, exist_ok=True)
    report = {"name": name}

    floor = spec["morph_floor_mm"] / 1000.0
    skeleton, body = build_skin(spec, look, fit, report)
    kept_targets(body, floor, report, "body").finish()
    head = skeleton.index["head"]
    eyes = {
        side: rigid_part(look, spec["eyes"][side], skeleton.index[f"eye_{side}"], floor, report, f"eye_{side}")
        for side in ("l", "r")
    }
    face = {part: rigid_part(look, node, head, floor, report, part.lower()) for part, node in spec["face"].items()}
    face["Brows"] = rigid_part(look, spec["brows"], head, floor, report, "brows")
    # The studio's baked cards, which the look file carries on the head.
    face["Hair"] = rigid_part(look, spec["hair"], head, floor, report, "hair")
    crown = float(body.positions[:, 1].max())
    sockets = sockets_of(skeleton, body, crown)
    report["sockets"] = {
        socket: {"joint": joint, "position": [round(float(v), 4) for v in position]}
        for socket, (joint, position) in sockets.items()
    }
    stand = {joint: pose["stand"] for joint, pose in skeletons.contract_pose().items()}
    materials = build_materials(spec, look, os.path.join(source_dir, "textures"), report)
    worn = garments.build(
        spec,
        sources["worn"],
        look,
        skeleton,
        body,
        os.path.join(source_dir, "textures"),
        os.path.join(source_dir, "cache"),
        report,
        log,
    )
    for key, garment in worn.items():
        materials[key] = garment["material"]
    cover = covers.Cover(body, [(garment["entry"]["slot"], garment["levels"][0]) for garment in worn.values()])
    levels = build_levels(spec, skeleton, body, eyes, face, floor, cover, report)
    # What each garment hides: the nodes of skin it covers, and what the
    # character's entry says besides (the briefs under the trousers).
    for key, garment in worn.items():
        slot = garment["entry"]["slot"]
        hidden = {
            node
            for node, _ in levels[0]["body"]
            if "_under_" in node and slot in node.split("_under_")[1].split("_")
        }
        report["garments"][key]["hides"] = sorted(hidden | set(garment["entry"].get("hides", [])))

    def save(file, nodes, body_file=False):
        size, _ = write.write_part(
            os.path.join(model_dir, file),
            name,
            skeleton,
            nodes,
            materials,
            sockets if body_file else None,
            stand if body_file else None,
        )
        log(f"{file} {size / 1e6:.1f} MB")

    for reach, lods in (("near", (0,)), ("far", (1, 2))):
        for part in ("body", "head", "brows", "hair"):
            nodes = [
                (f"{node}_LOD{lod}", primitives) for lod in lods for node, primitives in levels[lod][part]
            ]
            save(f"{part}.{reach}.glb", nodes, part == "body")

    for key, garment in worn.items():
        file, node = garment["entry"]["file"], garment["entry"]["part"]
        for reach, lods in (("near", (0,)), ("far", (1, 2))):
            save(f"{file}.{reach}.glb", [(f"{node}_LOD{lod}", [(key, garment["levels"][lod])]) for lod in lods])

    with open(os.path.join(source_dir, "report.json"), "w", encoding="utf-8") as handle:
        json.dump(report, handle, indent=1)
    log(f"report: {os.path.join(source_dir, 'report.json')}")


if __name__ == "__main__":
    main()
