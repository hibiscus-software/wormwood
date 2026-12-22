# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Checks whether two characters share one topology, head and body.

Run headless:

    blender --background --factory-startup --python topology.py -- \
        <name a> <name b> <repo root> <output dir>

Reads the two characters' DNA files (`assets/source/metahuman/<name>/dna/`),
which hold Epic's meshes as authored. The FBX files of the same meshes are
no use for this: Unreal's FBX export merges points that lie close together,
so their counts drift by a vertex or two with the shape and every index
after the first merge shifts.

For every mesh of the head and the body, at every level of detail, it
compares:

  count   points, texture coordinates, corners and faces;
  order   the corners of every face, the point and the texture coordinate
          of every corner, and the texture coordinates themselves: if all
          agree, point i of one mesh is point i of the other;
  blend   the mesh half way between the two: edges that collapse or
          stretch and faces that turn over would show that the indices only
          look alike.

If the first level matches, the difference is kept as one morph target
(`topology/<a>_to_<b>.glb` under `assets/source/metahuman/`) and the blend
is rendered at 0, 50 and 100 percent to `<output dir>/topology_blend.png`.
The findings go to `topology_report.json` beside the morph file and to the
log.
"""

import json
import os
import sys

import bpy
import numpy as np
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import convert  # noqa: E402
import dna as dna_reader  # noqa: E402
import review  # noqa: E402

TILE = 1024
SAMPLES = 96
# The meshes shown in the blend picture (first level of detail).
SHOWN = {
    "head": ("head_lod0_mesh", "teeth_lod0_mesh", "eyeLeft_lod0_mesh", "eyeRight_lod0_mesh"),
    "body": ("body_lod0_mesh",),
}


def log(message):
    print(f"[wormwood] {message}", flush=True)


def points_of(mesh):
    """DNA points (cm; +X left, +Y up, +Z front) as Blender metres."""
    points = np.array(mesh.positions, dtype=np.float64).reshape(-1, 3)
    return np.stack([points[:, 0], -points[:, 2], points[:, 1]], axis=1) * 0.01


def corners_of(mesh):
    """Per face corner: the point it uses, and the faces as corner runs."""
    layout = np.array(mesh.layout_positions, dtype=np.int64)
    sizes = np.array([len(face) for face in mesh.faces], dtype=np.int64)
    flat = np.concatenate([np.array(face, dtype=np.int64) for face in mesh.faces])
    return layout[flat], sizes


def edge_lengths(points, corners, sizes):
    starts = np.concatenate([[0], np.cumsum(sizes)[:-1]])
    following = np.arange(len(corners)) + 1
    last = starts + sizes - 1
    following[last] = starts
    return np.linalg.norm(points[corners] - points[corners[following]], axis=1)


def face_normals(points, corners, sizes):
    starts = np.concatenate([[0], np.cumsum(sizes)[:-1]])
    a, b, c = (points[corners[starts + k]] for k in range(3))
    return np.cross(b - a, c - a)


def compare(a, b):
    """What two DNA meshes have in common, as plain numbers."""
    counts = lambda m: [len(m.positions), len(m.uvs), len(m.layout_positions), len(m.faces)]
    result = {"points_uvs_corners_faces": [counts(a), counts(b)]}
    same_count = counts(a) == counts(b) and [len(f) for f in a.faces] == [len(f) for f in b.faces]
    result["same_count"] = same_count
    if not same_count:
        result["same_order"] = False
        return result
    same_faces = all(x == y for x, y in zip(a.faces, b.faces))
    same_layout = a.layout_positions == b.layout_positions and a.layout_uvs == b.layout_uvs
    uv = float(np.abs(np.array(a.uvs) - np.array(b.uvs)).max()) if a.uvs else 0.0
    result.update(
        {
            "same_faces": same_faces,
            "same_corners": same_layout,
            "largest_uv_difference": round(uv, 6),
        }
    )
    pa, pb = points_of(a), points_of(b)
    middle = 0.5 * (pa + pb)
    corners, sizes = corners_of(a)
    la, lb, lm = (edge_lengths(p, corners, sizes) for p in (pa, pb, middle))
    expected = 0.5 * (la + lb)
    usable = expected > 1e-6
    ratio = lm[usable] / expected[usable]
    na, nb, nm = (face_normals(p, corners, sizes) for p in (pa, pb, middle))
    agree = (na * nb).sum(axis=1) > 0.0
    turned = int(((nm * na).sum(axis=1) < 0.0)[agree].sum())
    result.update(
        {
            "blend_edge_ratio": {
                "smallest": round(float(ratio.min()), 3),
                "1st_percentile": round(float(np.percentile(ratio, 1)), 3),
                "median": round(float(np.median(ratio)), 3),
            },
            "blend_faces_turned_over": turned,
            "largest_move_m": round(float(np.linalg.norm(pb - pa, axis=1).max()), 4),
        }
    )
    result["same_order"] = bool(
        same_faces and same_layout and uv < 1e-4 and turned == 0 and ratio.min() > 0.2
    )
    return result


def build(mesh, name):
    """A DNA mesh as a Blender object, point for point."""
    data = bpy.data.meshes.new(name)
    layout = mesh.layout_positions
    faces = [[layout[corner] for corner in face] for face in mesh.faces]
    data.from_pydata(points_of(mesh).tolist(), [], faces)
    data.update()
    for polygon in data.polygons:
        polygon.use_smooth = True
    obj = bpy.data.objects.new(name, data)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def join(objects, name):
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = objects[0]
    if len(objects) > 1:
        bpy.ops.object.join()
    joined = bpy.context.view_layer.objects.active
    joined.name = joined.data.name = name
    return joined


def clay(obj):
    grey = bpy.data.materials.new("clay")
    grey.use_nodes = True
    shader = grey.node_tree.nodes["Principled BSDF"]
    shader.inputs["Base Color"].default_value = (0.3, 0.285, 0.275, 1.0)
    shader.inputs["Roughness"].default_value = 0.6
    obj.data.materials.clear()
    obj.data.materials.append(grey)


def add_blend(obj, target, name):
    """Leaves `obj` with one morph target: the positions of `target`."""
    obj.shape_key_clear()
    obj.shape_key_add(name="Basis", from_mix=False)
    key = obj.shape_key_add(name=name, from_mix=False)
    key.data.foreach_set("co", convert.positions(target.data).ravel())
    return key


def render_tiles(obj, key, view, folder, stem):
    """Renders `obj` at 0, 50 and 100 percent of `key`; returns the files."""
    files = []
    for value in (0.0, 0.5, 1.0):
        key.value = value
        bpy.context.view_layer.update()
        points = convert.positions(obj.data)
        blended = points + value * (convert.key_positions(key) - points)
        centre = Vector(0.5 * (blended.min(axis=0) + blended.max(axis=0)).astype(float))
        size = float((blended.max(axis=0) - blended.min(axis=0)).max())
        camera = review.camera_at(
            centre + Vector(view) * size, centre, 85 if size < 0.6 else 60
        )
        path = os.path.join(folder, f"{stem}_{int(value * 100):03d}.png")
        bpy.context.scene.render.filepath = path
        bpy.ops.render.render(write_still=True)
        bpy.data.objects.remove(camera)
        files.append(path)
    return files


def main():
    arguments = sys.argv[sys.argv.index("--") + 1 :]
    name_a, name_b, root, out_dir = arguments[:4]
    work = os.path.join(root, "assets", "source", "metahuman", "topology")
    os.makedirs(work, exist_ok=True)
    os.makedirs(out_dir, exist_ok=True)

    def load(name, part):
        folder = os.path.join(root, "assets", "source", "metahuman", name, "dna")
        return dna_reader.read(os.path.join(folder, f"{name}_{part}.dna"), geometry=True)

    report = {"a": name_a, "b": name_b, "head": {}, "body": {}}
    files = {}
    for part in ("head", "body"):
        a, b = load(name_a, part.capitalize()), load(name_b, part.capitalize())
        files[part] = (a, b)
        if [m.name for m in a.meshes] != [m.name for m in b.meshes]:
            report[part] = {"same_order": False, "meshes": "the two files name different meshes"}
            continue
        for first, second in zip(a.meshes, b.meshes):
            report[part][first.name] = compare(first, second)
        matching = sum(found["same_order"] for found in report[part].values())
        log(f"{part}: {matching} of {len(a.meshes)} meshes match point for point")
        for name in SHOWN[part]:
            log(f"  {name}: {json.dumps(report[part][name])}")
    shared = all(
        found["same_order"] for part in ("head", "body") for found in report[part].values()
    )
    report["shared_topology"] = bool(shared)
    log(f"shared topology: {shared}")

    first_level = all(
        report[part].get(name, {}).get("same_order") for part in SHOWN for name in SHOWN[part]
    )
    if first_level:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        review.SIZE = TILE
        review.SAMPLES = SAMPLES
        review.setup_render()
        review.setup_light(root)
        subjects = {}
        for part, view in (("head", (0.45, -1.9, 0.1)), ("body", (0.3, -1.9, 0.05))):
            a, b = files[part]
            by_name = lambda file: {m.name: m for m in file.meshes}
            subject = join([build(by_name(a)[n], n) for n in SHOWN[part]], f"{part}_{name_a}")
            target = join([build(by_name(b)[n], n) for n in SHOWN[part]], f"{part}_{name_b}")
            key = add_blend(subject, target, f"{name_a}_to_{name_b}")
            bpy.data.objects.remove(target)
            clay(subject)
            subjects[part] = (subject, key, view)

        # The difference as a morph target, for anything that wants to try it.
        bpy.ops.object.select_all(action="DESELECT")
        for subject, _, _ in subjects.values():
            subject.select_set(True)
        morph_file = os.path.join(work, f"{name_a}_to_{name_b}.glb")
        bpy.ops.export_scene.gltf(
            filepath=morph_file,
            export_format="GLB",
            use_selection=True,
            export_morph=True,
            export_morph_normal=False,
            export_skins=False,
            export_animations=False,
            export_materials="NONE",
        )
        report["morph_file"] = os.path.relpath(morph_file, root).replace("\\", "/")
        report["morph_file_bytes"] = os.path.getsize(morph_file)

        rows = []
        for part, (subject, key, view) in subjects.items():
            for other, _, _ in subjects.values():
                other.hide_render = other is not subject
            files_of = render_tiles(subject, key, view, work, f"blend_{part}")
            rows.append(np.concatenate([convert.read_pixels(f) for f in files_of], axis=1))
        # Rows of an image run bottom up: the head row goes on top.
        sheet = np.concatenate(rows[::-1], axis=0)
        convert.write_pixels(sheet, os.path.join(out_dir, "topology_blend.png"))
        log("rendered topology_blend.png")

    with open(os.path.join(work, "topology_report.json"), "w", encoding="utf-8") as handle:
        json.dump(report, handle, indent=2)


if __name__ == "__main__":
    main()
