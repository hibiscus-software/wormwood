# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Turns the raw Unreal exports of one MetaHuman into the project's .glb.

Run by `tools/metahuman/run.py convert`, headless:

    blender --background --factory-startup --python convert.py -- \
        <preset.json> <source dir> <repo root>

Reads `assets/source/metahuman/<name>/` (written by the export stage) and
writes

    assets/models/character/<name>/<part>.near.glb   (first level of detail)
    assets/models/character/<name>/<part>.far.glb    (second and third)
    assets/source/metahuman/<name>/textures/*.png
    tools/metahuman/manifest.ron

A character is several files so that the engine can put one together from
data (`assets/data/characters.ron`): `body`, `head`, `hair`, `brows`,
`beard`, `moustache` and `garment`. Each carries the whole skeleton; the
engine binds every part to the body's. The first level of detail is a file
of its own because it holds nearly all the morph data, which a character
far away must not load.

The PNG textures are the sources of the shipped ones: `tools/compress_textures`
turns them into `assets/textures/character/<name>/<map>.<tier>.ktx2`
(`run.py compress`).

The contract the file meets is written out in
`docs/decisions/0009c-metahuman.md` ("The glTF contract"). In short: metres,
glTF axes, feet at the origin; one skeleton of named joints (`JOINTS` in
contract.py); the face animated by the morph targets of expressions.json,
baked from the MetaHuman rig; the body cut into hideable parts; socket nodes;
at most four joint influences; metallic-roughness materials that name their
textures in `extras` instead of linking files (the engine picks the quality
tier); hair as cards; three levels of detail.
"""

import json
import math
import os
import shutil
import struct
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector, kdtree
from mathutils.bvhtree import BVHTree

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import contract  # noqa: E402
import dna as dna_reader  # noqa: E402

CONTROL_PREFIX = "CTRL_expressions."


def log(message):
    print(f"[wormwood] {message}", flush=True)


# --------------------------------------------------------------------------
# Import


def import_fbx(path):
    """Imports one FBX and returns its objects brought to metres.

    Unreal writes centimetres and the importer keeps that as a 0.01 scale on
    an empty above everything. The scale is pushed into the data so that
    every object sits at the origin with an identity transform.
    """
    before = set(bpy.data.objects)
    bpy.ops.import_scene.fbx(filepath=path, use_custom_normals=True)
    bpy.context.view_layer.update()
    created = [o for o in bpy.data.objects if o not in before]
    worlds = {o: o.matrix_world.copy() for o in created}
    armature = None
    meshes = []
    for obj in created:
        if obj.type == "MESH":
            obj.parent = None
            obj.matrix_world = Matrix.Identity(4)
            obj.data.transform(worlds[obj], shape_keys=True)
            meshes.append(obj)
        elif obj.type == "ARMATURE":
            armature = obj
    if armature is not None:
        armature.parent = None
        armature.matrix_world = Matrix.Identity(4)
        armature.data.transform(worlds[armature])
    for obj in created:
        if obj.type == "EMPTY":
            bpy.data.objects.remove(obj)
    bpy.context.view_layer.update()
    return armature, meshes


def lod_of(meshes, lod):
    for obj in meshes:
        if obj.name.split(".")[0].endswith(f"_LOD{lod}"):
            return obj
    raise RuntimeError(f"no LOD{lod} among {[o.name for o in meshes]}")


def remove_objects(objects):
    for obj in objects:
        data = obj.data
        bpy.data.objects.remove(obj)
        if data is not None and data.users == 0:
            if isinstance(data, bpy.types.Mesh):
                bpy.data.meshes.remove(data)


# --------------------------------------------------------------------------
# Mesh helpers


def positions(mesh):
    out = np.empty(len(mesh.vertices) * 3, dtype=np.float32)
    mesh.vertices.foreach_get("co", out)
    return out.reshape(-1, 3)


def key_positions(key):
    out = np.empty(len(key.data) * 3, dtype=np.float32)
    key.data.foreach_get("co", out)
    return out.reshape(-1, 3)


def weights_of(obj):
    """Vertex weights as (group names, index array, weight array)."""
    mesh = obj.data
    width = max((len(v.groups) for v in mesh.vertices), default=1)
    index = np.zeros((len(mesh.vertices), width), dtype=np.int32)
    weight = np.zeros((len(mesh.vertices), width), dtype=np.float32)
    for vertex in mesh.vertices:
        for slot, group in enumerate(vertex.groups):
            index[vertex.index, slot] = group.group
            weight[vertex.index, slot] = group.weight
    return [g.name for g in obj.vertex_groups], index, weight


def set_weights(obj, names, index, weight, target_of, fallback):
    """Replaces the vertex groups by the merged ones, at most four a vertex.

    `target_of` maps every source group to the joint that takes its weight.
    """
    targets = sorted({target_of(name) for name in names} | {fallback})
    column = {name: i for i, name in enumerate(targets)}
    to_column = np.array([column[target_of(name)] for name in names], dtype=np.int32)
    count = len(obj.data.vertices)
    merged = np.zeros((count, len(targets)), dtype=np.float32)
    rows = np.arange(count)
    for slot in range(index.shape[1]):
        np.add.at(merged, (rows, to_column[index[:, slot]]), weight[:, slot])
    top = np.argsort(-merged, axis=1)[:, : contract.MAX_INFLUENCES]
    top_weight = np.take_along_axis(merged, top, axis=1)
    total = top_weight.sum(axis=1)
    empty = total < 1e-6
    top[empty, 0] = column[fallback]
    top_weight[empty, 0] = 1.0
    top_weight /= top_weight.sum(axis=1, keepdims=True)

    obj.vertex_groups.clear()
    groups = [obj.vertex_groups.new(name=name) for name in targets]
    for vertex in range(count):
        for slot in range(top.shape[1]):
            value = float(top_weight[vertex, slot])
            if value > 1e-4:
                groups[top[vertex, slot]].add([vertex], value, "REPLACE")
    for group in list(obj.vertex_groups):
        used = merged[:, column[group.name]].any() or group.name == fallback
        if not used:
            obj.vertex_groups.remove(group)
    dominant = np.array(targets, dtype=object)[top[:, 0]]
    return dominant


def corner_normals(mesh):
    out = np.empty(len(mesh.loops) * 3, dtype=np.float32)
    mesh.corner_normals.foreach_get("vector", out)
    return out.reshape(-1, 3)


def keep_faces(obj, keep, name):
    """A copy of `obj` holding only the faces where `keep` is true.

    Custom normals are stored relative to the automatic normal, which
    changes at a vertex once its neighbours are cut away. They are read
    before the cut and written back after it, so the two sides of a seam
    keep exactly the same normals and shade as one surface.
    """
    source = obj.data
    normals = corner_normals(source)
    tag = source.attributes.new("orig_corner", "INT", "CORNER")
    tag.data.foreach_set("value", np.arange(len(source.loops), dtype=np.int32))

    copy = obj.copy()
    copy.data = source.copy()
    copy.name = name
    copy.data.name = name
    for collection in obj.users_collection:
        collection.objects.link(copy)
    source.attributes.remove(source.attributes["orig_corner"])

    mesh = copy.data
    bm = bmesh.new()
    bm.from_mesh(mesh)
    bm.faces.ensure_lookup_table()
    doomed = [face for face in bm.faces if not keep[face.index]]
    bmesh.ops.delete(bm, geom=doomed, context="FACES")
    bm.to_mesh(mesh)
    bm.free()

    origin = np.empty(len(mesh.loops), dtype=np.int32)
    mesh.attributes["orig_corner"].data.foreach_get("value", origin)
    mesh.attributes.remove(mesh.attributes["orig_corner"])
    mesh.normals_split_custom_set(normals[origin].tolist())
    return copy


def polygon_array(mesh, attribute, dtype=np.int32):
    out = np.empty(len(mesh.polygons), dtype=dtype)
    mesh.polygons.foreach_get(attribute, out)
    return out


def triangle_count(obj):
    obj.data.calc_loop_triangles()
    return len(obj.data.loop_triangles)


# --------------------------------------------------------------------------
# Face expressions: MetaHuman rig -> morph targets


def similarity(source, target):
    """The 4x4 that best maps `source` points onto `target` (Umeyama)."""
    mean_s = source.mean(axis=0)
    mean_t = target.mean(axis=0)
    s = source - mean_s
    t = target - mean_t
    u, d, vt = np.linalg.svd(t.T @ s / len(source))
    sign = np.eye(3)
    if np.linalg.det(u) * np.linalg.det(vt) < 0:
        sign[2, 2] = -1.0
    rotation = u @ sign @ vt
    scale = np.trace(np.diag(d) @ sign) / (s**2).sum(axis=1).mean()
    out = np.eye(4)
    out[:3, :3] = scale * rotation
    out[:3, 3] = mean_t - scale * rotation @ mean_s
    return out


def rotation_xyz(degrees):
    """DNA rotations: degrees, X applied first (R = Rz Ry Rx)."""
    x, y, z = np.radians(degrees)
    cx, sx, cy, sy, cz, sz = np.cos(x), np.sin(x), np.cos(y), np.sin(y), np.cos(z), np.sin(z)
    rx = np.array([[1, 0, 0], [0, cx, -sx], [0, sx, cx]])
    ry = np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]])
    rz = np.array([[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]])
    return rz @ ry @ rx


def joint_matrix(translation, rotation, delta=None):
    """A joint's matrix in its parent's frame, neutral or posed.

    RigLogic outputs deltas: translation is added, rotation is applied
    before the neutral one (neutral * delta, as RigUnit_RigLogic.cpp does
    with quaternions), scale is one plus the delta.
    """
    out = np.eye(4)
    out[:3, :3] = rotation_xyz(rotation)
    out[:3, 3] = translation
    if delta is not None:
        out[:3, 3] += delta[0:3]
        scale = np.diag(1.0 + np.asarray(delta[6:9]))
        out[:3, :3] = out[:3, :3] @ rotation_xyz(delta[3:6]) @ scale
    return out


class FaceRig:
    """Evaluates the head's DNA and skins a head mesh with the result.

    The morph targets that leave Unreal are only small correctives; the
    motion itself is in the DNA's joint behaviour. This poses the 874 face
    joints for a set of raw control weights, skins the mesh the way the
    engine would (linear blend), adds the correctives and returns the
    deformed points, which become one morph target.
    """

    def __init__(self, dna_path, armature):
        self.dna = dna_reader.read(dna_path)
        dna = self.dna
        self.neutral_local = [
            joint_matrix(dna.neutral_translations[j], dna.neutral_rotations[j])
            for j in range(len(dna.joint_names))
        ]
        self.neutral_world = self.world(self.neutral_local)
        # The DNA has its own axes and unit. Find them from the joints both
        # sides know instead of assuming.
        bones = armature.data.bones
        shared = [j for j, name in enumerate(dna.joint_names) if name in bones]
        source = np.array([self.neutral_world[j][:3, 3] for j in shared])
        target = np.array([bones[dna.joint_names[j]].head_local for j in shared])
        self.to_blender = similarity(source, target)
        self.from_blender = np.linalg.inv(self.to_blender)
        fitted = (self.to_blender[:3, :3] @ source.T).T + self.to_blender[:3, 3]
        self.fit_error = float(np.abs(fitted - target).max())
        self.shared = len(shared)
        self.neutral_world_inverse = [np.linalg.inv(m) for m in self.neutral_world]

    def world(self, local):
        dna = self.dna
        out = [None] * len(local)

        def resolve(joint):
            if out[joint] is None:
                parent = dna.joint_parents[joint]
                if parent == joint or parent < 0:
                    out[joint] = local[joint]
                else:
                    out[joint] = resolve(parent) @ local[joint]
            return out[joint]

        for joint in range(len(local)):
            resolve(joint)
        return out

    def deform(self, obj, names, index, weight, base, keys, controls):
        """Points of `obj` under the given raw control weights."""
        dna = self.dna
        pose = dna.evaluate({CONTROL_PREFIX + name: value for name, value in controls.items()})
        local = list(self.neutral_local)
        for joint, delta in pose.joint_deltas.items():
            local[joint] = joint_matrix(
                dna.neutral_translations[joint], dna.neutral_rotations[joint], delta
            )
        world = self.world(local)

        points = base.copy()
        for channel, value in pose.blend_shapes.items():
            for key in keys.get(channel, ()):
                points += value * (key_positions(key) - base)

        joint_of = {name: j for j, name in enumerate(dna.joint_names)}
        transforms = np.tile(np.eye(4), (len(names), 1, 1))
        for group, name in enumerate(names):
            joint = joint_of.get(name)
            if joint is None:
                continue
            transforms[group] = (
                self.to_blender
                @ world[joint]
                @ self.neutral_world_inverse[joint]
                @ self.from_blender
            )
        homogeneous = np.concatenate([points, np.ones((len(points), 1))], axis=1)
        out = np.zeros((len(points), 3))
        total = weight.sum(axis=1)
        total[total < 1e-6] = 1.0
        for slot in range(index.shape[1]):
            moved = np.einsum("nij,nj->ni", transforms[index[:, slot]], homogeneous)
            out += (weight[:, slot] / total)[:, None] * moved[:, :3]
        return out.astype(np.float32)


def corrective_keys(obj, dna):
    """The exported corrective morphs by DNA channel name.

    The FBX holds one morph for every (mesh, channel) pair of the DNA, in
    the DNA's order, named `<mesh>__<channel>`. Blender cuts long names
    short, so they are matched by position; by name only if the counts
    differ.
    """
    keys = {}
    if obj.data.shape_keys is None:
        return keys
    blocks = obj.data.shape_keys.key_blocks[1:]
    lod0 = set(dna.lod_mesh_indices[0])
    pairs = [(m, c) for m, c in dna.mesh_blend_shape_channels if m in lod0]
    if len(pairs) == len(blocks):
        for key, (_, channel) in zip(blocks, pairs):
            keys.setdefault(dna.blend_shape_names[channel], []).append(key)
    else:
        for key in blocks:
            keys.setdefault(key.name.split("__", 1)[-1], []).append(key)
    return keys


def bake_expressions(rig, obj, expressions):
    """Replaces the correctives of `obj` by one morph target an expression."""
    names, index, weight = weights_of(obj)
    base = positions(obj.data)
    keys = corrective_keys(obj, rig.dna)
    baked = {}
    for name, controls in expressions.items():
        baked[name] = rig.deform(obj, names, index, weight, base, keys, controls)
    obj.shape_key_clear()
    if not baked:
        return {}
    obj.shape_key_add(name="Basis", from_mix=False)
    for name, points in baked.items():
        key = obj.shape_key_add(name=name, from_mix=False)
        key.data.foreach_set("co", points.ravel())
    return {name: float(np.linalg.norm(points - base, axis=1).max()) for name, points in baked.items()}


def copy_expressions(source, skin_mask, target, expressions):
    """Gives a groom mesh the face's morph targets.

    Each groom point takes the displacement of the skin points nearest to
    it, so a beard follows the jaw and brows follow the forehead.
    """
    skin = positions(source.data)
    chosen = np.nonzero(skin_mask)[0]
    tree = kdtree.KDTree(len(chosen))
    for i, vertex in enumerate(chosen):
        tree.insert(Vector(skin[vertex]), i)
    tree.balance()
    points = positions(target.data)
    near = np.zeros((len(points), 4), dtype=np.int32)
    share = np.zeros((len(points), 4), dtype=np.float32)
    for i, point in enumerate(points):
        for slot, (_, found, distance) in enumerate(tree.find_n(Vector(point), 4)):
            near[i, slot] = chosen[found]
            share[i, slot] = 1.0 / max(distance, 1e-5)
    share /= share.sum(axis=1, keepdims=True)

    blocks = source.data.shape_keys.key_blocks
    target.shape_key_add(name="Basis", from_mix=False)
    for name in expressions:
        delta = key_positions(blocks[name]) - skin
        moved = points + (delta[near] * share[:, :, None]).sum(axis=1)
        key = target.shape_key_add(name=name, from_mix=False)
        key.data.foreach_set("co", moved.astype(np.float32).ravel())


# A morph target that moves no point of a mesh further than this is left
# out of that mesh. The renderer stores every target for every vertex, moved
# or not, so a beard that carries the brow targets pays for them in full.
MORPH_NEGLIGIBLE_M = 0.0005


def prune_morphs(obj):
    """Drops the morph targets that do not move `obj`; returns the rest."""
    keys = obj.data.shape_keys
    if keys is None:
        return []
    base = key_positions(keys.key_blocks[0])
    kept = []
    for key in list(keys.key_blocks[1:]):
        reach = float(np.linalg.norm(key_positions(key) - base, axis=1).max())
        if reach < MORPH_NEGLIGIBLE_M:
            obj.shape_key_remove(key)
        else:
            kept.append(key.name)
    if not kept:
        obj.shape_key_clear()
    return kept


# --------------------------------------------------------------------------
# Skeleton


def build_skeleton(body_armature, head_armature, name):
    """One armature holding only the joints of the contract.

    Returns it with a function mapping any source joint to the kept joint
    that takes over its weights (itself, or its nearest kept ancestor).
    """
    keep = set(contract.JOINTS)
    parent_of = {}
    for armature in (head_armature, body_armature):
        for bone in armature.data.bones:
            parent_of[bone.name] = bone.parent.name if bone.parent else None

    def target_of(source):
        renamed = contract.FACE_JOINTS.get(source)
        if renamed:
            return renamed
        current = source
        while current is not None and current not in keep:
            current = parent_of.get(current)
        if current is None:
            return "head" if source.startswith("FACIAL_") else contract.ROOT_JOINT
        return current

    face = {}
    for renamed, source in contract.FACE_BONE_SOURCES.items():
        bone = head_armature.data.bones[source]
        face[renamed] = (bone.head_local.copy(), bone.tail_local.copy(), bone.matrix_local.copy())

    bpy.context.view_layer.objects.active = body_armature
    bpy.ops.object.mode_set(mode="EDIT")
    edit = body_armature.data.edit_bones
    for bone in list(edit):
        if bone.name not in keep:
            edit.remove(bone)
    for renamed, (head, tail, matrix) in face.items():
        bone = edit.new(renamed)
        bone.head = head
        bone.tail = tail
        bone.matrix = matrix
        bone.parent = edit["head"]
        bone.use_connect = False
    bpy.ops.object.mode_set(mode="OBJECT")

    missing = [j for j in contract.JOINTS if j not in body_armature.data.bones]
    if missing:
        raise RuntimeError(f"joints of the contract missing from the export: {missing}")
    body_armature.name = name
    body_armature.data.name = name
    return body_armature, target_of


def bind(obj, armature):
    for modifier in list(obj.modifiers):
        if modifier.type == "ARMATURE":
            obj.modifiers.remove(modifier)
    modifier = obj.modifiers.new("Armature", "ARMATURE")
    modifier.object = armature
    obj.parent = armature
    obj.matrix_parent_inverse = Matrix.Identity(4)


# The bind pose is an A-pose. Until the engine animates the body it stands
# in this one: arms hanging, elbows a little bent, fingers a little curled.
# Directions are in the scene's axes (Z up, the character faces -Y, its left
# is +X), for the left side; the right side mirrors X.
STAND_UPPERARM = (0.13, 0.03, -1.0)
STAND_LOWERARM = (0.09, -0.2, -1.0)
STAND_FINGER_CURL_DEG = {"01": 12.0, "02": 16.0, "03": 10.0}
STAND_ACTION = "stand"


def standing_pose(armature):
    """Keys a one-pose action, `stand`, on the skeleton.

    Each arm joint is turned by the shortest way that points it along the
    direction above, so the twist of the bind pose is kept. Fingers curl
    towards the palm, found from the hand's own joints.
    """
    bpy.context.view_layer.objects.active = armature
    bpy.ops.object.mode_set(mode="POSE")
    pose = armature.pose.bones

    def refresh():
        bpy.context.view_layer.update()

    def turn(bone, rotation):
        head = bone.matrix.translation.copy()
        bone.matrix = (
            Matrix.Translation(head) @ rotation.to_matrix().to_4x4() @ Matrix.Translation(-head)
        ) @ bone.matrix
        refresh()

    def aim(name, child, direction):
        bone = pose[name]
        current = (pose[child].matrix.translation - bone.matrix.translation).normalized()
        turn(bone, current.rotation_difference(Vector(direction).normalized()))

    refresh()
    for side, sign in (("l", 1.0), ("r", -1.0)):
        # Fingers first, while the hand is where the bind pose has it: the
        # palm faces down there, which tells its two sides apart.
        hand = pose[f"hand_{side}"].matrix.translation
        across = pose[f"index_01_{side}"].matrix.translation - hand
        along = pose[f"pinky_01_{side}"].matrix.translation - hand
        palm = across.cross(along).normalized()
        if palm.z > 0.0:
            palm = -palm
        for finger in ("index", "middle", "ring", "pinky"):
            for segment, following in (("01", "02"), ("02", "03"), ("03", None)):
                bone = pose[f"{finger}_{segment}_{side}"]
                if following:
                    tip = pose[f"{finger}_{following}_{side}"].matrix.translation
                    direction = (tip - bone.matrix.translation).normalized()
                else:
                    before = pose[f"{finger}_02_{side}"].matrix.translation
                    direction = (bone.matrix.translation - before).normalized()
                axis = direction.cross(palm)
                if axis.length < 1e-6:
                    continue
                angle = math.radians(STAND_FINGER_CURL_DEG[segment])
                turn(bone, Matrix.Rotation(angle, 4, axis.normalized()).to_quaternion())
        mirror = Vector((sign, 1.0, 1.0))
        aim(f"upperarm_{side}", f"lowerarm_{side}", Vector(STAND_UPPERARM) * mirror)
        aim(f"lowerarm_{side}", f"hand_{side}", Vector(STAND_LOWERARM) * mirror)

    scene = bpy.context.scene
    scene.frame_start, scene.frame_end = 1, 2
    for bone in pose:
        bone.rotation_mode = "QUATERNION"
        for frame in (1, 2):
            bone.keyframe_insert("rotation_quaternion", frame=frame)
            bone.keyframe_insert("location", frame=frame)
    armature.animation_data.action.name = STAND_ACTION
    scene.frame_set(1)
    bpy.ops.object.mode_set(mode="OBJECT")
    refresh()


# --------------------------------------------------------------------------
# Body parts and sockets


def split_body(obj, dominant, lod, hidden=None):
    """Cuts the body into the hideable parts of the contract.

    Every face goes to the part most of its corners are weighted to, then
    lone faces are handed to their neighbours so the cut is one clean line.
    The cut follows existing edges, so both sides keep the same points.

    `hidden` marks the faces a worn garment covers. They go to parts of
    their own, `<Part>_under`, so the body stays whole and what a garment
    hides can be switched off with it.
    """
    mesh = obj.data
    part_names = list(contract.BODY_PARTS)
    part_of_joint = {
        joint: index for index, part in enumerate(part_names) for joint in contract.BODY_PARTS[part]
    }
    vertex_part = np.array([part_of_joint[j] for j in dominant], dtype=np.int32)

    label = np.zeros(len(mesh.polygons), dtype=np.int32)
    for polygon in mesh.polygons:
        votes = np.bincount(vertex_part[list(polygon.vertices)], minlength=len(part_names))
        label[polygon.index] = int(votes.argmax())

    bm = bmesh.new()
    bm.from_mesh(mesh)
    bm.faces.ensure_lookup_table()
    neighbours = [
        [other.index for edge in face.edges for other in edge.link_faces if other is not face]
        for face in bm.faces
    ]
    bm.free()
    for _ in range(3):
        updated = label.copy()
        for face, around in enumerate(neighbours):
            if not around:
                continue
            votes = np.bincount(label[around], minlength=len(part_names))
            if votes[label[face]] * 2 < len(around):
                updated[face] = int(votes.argmax())
        label = updated

    parts = {}
    for index, part in enumerate(part_names):
        keep = label == index
        if hidden is not None:
            under = keep & hidden
            keep = keep & ~hidden
            if under.any():
                parts[f"{part}_under"] = keep_faces(obj, under, f"{part}_under_LOD{lod}")
        if keep.any():
            parts[part] = keep_faces(obj, keep, f"{part}_LOD{lod}")
    return parts


# --------------------------------------------------------------------------
# Garments (docs/decisions/0009d, "Clothing")

# Unreal colours its garment by material parameter; no colour map is baked.
OUTFIT_COLOURS = {"outfit_shirt": (0.2, 0.22, 0.2), "outfit_shorts": (0.05, 0.055, 0.07)}


def body_file(source, name, preset):
    """The body mesh to convert.

    The build cuts away the body faces a garment covers
    (`SKM_<name>_BodyMesh`). A character built with a garment therefore
    takes its body from the geometry export, which is always whole.
    """
    if preset.get("outfits"):
        return os.path.join(source, "built", "Export", "Geometry", f"{name}_Body.fbx")
    return os.path.join(source, "built", name, "Body", f"SKM_{name}_BodyMesh.fbx")


def first_tile(obj):
    """Moves texture coordinates that sit in another tile back to 0..1.

    The geometry export has the body's layout one tile to the right (u from
    1 to 2); the built mesh and the textures use the first tile.
    """
    layer = obj.data.uv_layers[0].data
    uv = np.empty(len(layer) * 2, dtype=np.float32)
    layer.foreach_get("uv", uv)
    uv = uv.reshape(-1, 2)
    uv -= np.floor(uv.min(axis=0) + 1e-4)
    layer.foreach_set("uv", uv.ravel())


def face_centres(mesh):
    out = np.empty(len(mesh.polygons) * 3, dtype=np.float32)
    mesh.polygons.foreach_get("center", out)
    return out.reshape(-1, 3)


def hidden_faces(whole, cut):
    """Per face of `whole`: true where the cut body has no such face."""
    centres = face_centres(cut.data)
    tree = kdtree.KDTree(len(centres))
    for index, centre in enumerate(centres):
        tree.insert(centre, index)
    tree.balance()
    hidden = np.zeros(len(whole.data.polygons), dtype=bool)
    for index, centre in enumerate(face_centres(whole.data)):
        hidden[index] = tree.find(centre)[2] > 1e-3
    return hidden


def paint_faces(obj, faces, size):
    """A square mask of the marked faces in the object's texture layout."""
    mesh = obj.data
    uv = np.empty(len(mesh.loops) * 2, dtype=np.float32)
    mesh.uv_layers[0].data.foreach_get("uv", uv)
    uv = uv.reshape(-1, 2) * size
    mask = np.zeros((size, size), dtype=np.float32)
    mesh.calc_loop_triangles()
    for triangle in mesh.loop_triangles:
        if not faces[triangle.polygon_index]:
            continue
        a, b, c = (uv[i] for i in triangle.loops)
        low = np.floor(np.minimum(np.minimum(a, b), c)).astype(int).clip(0, size - 1)
        high = np.ceil(np.maximum(np.maximum(a, b), c)).astype(int).clip(0, size - 1)
        ys, xs = np.mgrid[low[1] : high[1] + 1, low[0] : high[0] + 1]
        px, py = xs + 0.5, ys + 0.5
        area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        if abs(area) < 1e-9:
            continue
        wa = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) / area
        wb = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) / area
        inside = (wa >= -0.02) & (wb >= -0.02) & (wa + wb <= 1.02)
        mask[low[1] : high[1] + 1, low[0] : high[0] + 1][inside] = 1.0
    return mask


def import_outfit(source, name, lod, target_of, materials):
    """The garment at one level of detail, on the joints of the contract.

    Unreal skins it to its helper joints (up to twelve a vertex); their
    weight moves to the nearest joint the contract keeps and the four
    largest stay. Returns the object and what was found on the way.
    """
    armature, meshes = import_fbx(
        os.path.join(source, "built", name, "Clothing", f"{name}_Outfits.fbx")
    )
    obj = lod_of(meshes, lod)
    names, index, weight = weights_of(obj)
    used = sorted({names[i] for i in np.unique(index[weight > 0.0])})
    kept = set(contract.JOINTS)
    moved = float(
        sum(weight[index == i].sum() for i, n in enumerate(names) if n not in kept) / weight.sum()
    )
    found = {
        "source_joints": len(used),
        "source_joints_outside_contract": sorted(n for n in used if n not in kept),
        "source_most_influences": int((weight > 0.0).sum(axis=1).max()),
        "weight_moved_to_contract_joints": round(moved, 3),
        "source_materials": [slot.name for slot in obj.material_slots],
        "source_uv_layers": [layer.name for layer in obj.data.uv_layers],
    }
    set_weights(obj, names, index, weight, target_of, contract.ROOT_JOINT)

    slot_of = np.array(
        [0 if "shirt" in slot.name.lower() else 1 for slot in obj.material_slots], dtype=np.int32
    )
    material_index = slot_of[polygon_array(obj.data, "material_index")]
    obj.data.materials.clear()
    obj.data.materials.append(materials["outfit_shirt"])
    obj.data.materials.append(materials["outfit_shorts"])
    obj.data.polygons.foreach_set("material_index", material_index)
    for layer in list(obj.data.uv_layers)[1:]:
        obj.data.uv_layers.remove(layer)
    remove_objects([mesh for mesh in meshes if mesh is not obj] + [armature])
    obj.name = obj.data.name = f"Outfit_LOD{lod}"
    return obj, found


def surface_point(obj, origin, direction, fallback):
    hit, location, _, _ = obj.ray_cast(Vector(origin) + Vector(direction) * 1.0, -Vector(direction))
    return location if hit else Vector(origin) + Vector(direction) * fallback


def add_sockets(armature, body, head):
    """Empty nodes on joints, where things are attached to the character.

    The character faces -Y in Blender (+Z in glTF) with its left hand at +X.
    Positions are found on the mesh so they follow any body shape.
    """
    bones = armature.data.bones
    at = {name: bones[name].head_local.copy() for name in bones.keys()}
    front, back = (0.0, -1.0, 0.0), (0.0, 1.0, 0.0)
    crown = max(v.co.z for v in head.data.vertices)
    thigh = {}
    for side, outward in (("l", (1.0, 0.0, 0.0)), ("r", (-1.0, 0.0, 0.0))):
        along = at[f"thigh_{side}"].lerp(at[f"calf_{side}"], 0.35)
        thigh[side] = surface_point(body, along, outward, 0.09)
    palm = {
        side: at[f"hand_{side}"].lerp(at[f"middle_01_{side}"], 0.6) for side in ("l", "r")
    }
    upper_back = surface_point(body, at["spine_04"], back, 0.12)
    sockets = {
        "socket_head": ("head", Vector((0.0, at["head"].y, crown))),
        "socket_back": ("spine_04", upper_back),
        "socket_chest": ("spine_04", surface_point(body, at["spine_04"], front, 0.12)),
        "socket_belt": ("pelvis", surface_point(body, at["pelvis"], front, 0.12)),
        "socket_hand_l": ("hand_l", palm["l"]),
        "socket_hand_r": ("hand_r", palm["r"]),
        "socket_thigh_l": ("thigh_l", thigh["l"]),
        "socket_thigh_r": ("thigh_r", thigh["r"]),
        # The mount of the BB-102 backpack scenes: a child of `spine_03`, on
        # the upper back where `socket_back` is. The fitted pack scenes were
        # made for the earlier MakeHuman body and need refitting to this one;
        # their offsets are not matched here.
        "BB102_Socket": ("spine_03", upper_back),
    }
    made = {}
    for name, (joint, position) in sockets.items():
        empty = bpy.data.objects.new(name, None)
        empty.empty_display_size = 0.03
        bpy.context.scene.collection.objects.link(empty)
        empty.parent = armature
        empty.parent_type = "BONE"
        empty.parent_bone = joint
        bpy.context.view_layer.update()
        empty.matrix_world = Matrix.Translation(position)
        made[name] = {"joint": joint, "position": [round(c, 4) for c in position]}
    return made


# --------------------------------------------------------------------------
# Textures and materials


def read_pixels(path):
    image = bpy.data.images.load(path)
    image.colorspace_settings.name = "Non-Color"
    width, height = image.size
    out = np.empty(width * height * 4, dtype=np.float32)
    image.pixels.foreach_get(out)
    bpy.data.images.remove(image)
    return out.reshape(height, width, 4)


def write_pixels(pixels, path):
    height, width, _ = pixels.shape
    image = bpy.data.images.new("out", width, height, alpha=True)
    image.pixels.foreach_set(np.ascontiguousarray(pixels, dtype=np.float32).ravel())
    image.filepath_raw = path
    image.file_format = "PNG"
    image.save()
    bpy.data.images.remove(image)


def opengl_normal(source, target):
    """Unreal normal maps point green down; glTF wants it up."""
    pixels = read_pixels(source)
    pixels[..., 1] = 1.0 - pixels[..., 1]
    if pixels[..., 2].mean() < 0.3:  # two-channel map: rebuild blue
        xy = pixels[..., :2] * 2.0 - 1.0
        pixels[..., 2] = np.sqrt(np.clip(1.0 - (xy**2).sum(axis=-1), 0.0, 1.0)) * 0.5 + 0.5
    pixels[..., 3] = 1.0
    write_pixels(pixels, target)


def orm_from_srmf(source, target):
    """Occlusion, roughness, metallic from Unreal's packed skin map.

    The source holds specular in red and roughness in green. Skin has no
    metal, and the export carries no occlusion, so those are constants.
    """
    pixels = read_pixels(source)
    out = np.ones_like(pixels)
    out[..., 1] = pixels[..., 1]
    out[..., 2] = 0.0
    write_pixels(out, target)


def card_colour(source, target, shaded):
    """Base colour and alpha of hair cards from the groom's attribute atlas.

    Red holds strand coverage in every atlas. The atlas has no colour: the
    engine's hair material computes it, so the colour stays a factor on the
    material and this writes a grey map with coverage as alpha. In the head
    hair's atlas green runs from root to tip and blue differs from strand to
    strand; those give the grey a little variation (`shaded`). The facial
    atlases use green and blue differently and get a flat grey.
    """
    pixels = read_pixels(source)
    coverage, along, seed = pixels[..., 0], pixels[..., 1], pixels[..., 2]
    shade = (0.7 + 0.3 * along) * (0.8 + 0.4 * seed) if shaded else np.full_like(coverage, 0.9)
    out = np.empty_like(pixels)
    out[..., 0] = out[..., 1] = out[..., 2] = np.clip(shade, 0.0, 1.0)
    out[..., 3] = coverage
    write_pixels(out, target)


def blur(image, radius):
    """Three box blurs of `radius` texels, close to a Gaussian."""
    out = image.astype(np.float32)
    for _ in range(3):
        for axis in (0, 1):
            padded = np.concatenate(
                [np.repeat(out.take([0], axis=axis), radius, axis=axis), out,
                 np.repeat(out.take([-1], axis=axis), radius, axis=axis)],
                axis=axis,
            )
            total = np.cumsum(padded, axis=axis, dtype=np.float64)
            zero = np.zeros_like(total.take([0], axis=axis))
            total = np.concatenate([zero, total], axis=axis)
            size = out.shape[axis]
            upper = total.take(range(2 * radius + 1, 2 * radius + 1 + size), axis=axis)
            lower = total.take(range(0, size), axis=axis)
            out = ((upper - lower) / (2 * radius + 1)).astype(np.float32)
    return out


def srgb(linear):
    linear = np.clip(np.asarray(linear, dtype=np.float32), 0.0, 1.0)
    return np.where(linear <= 0.0031308, linear * 12.92, 1.055 * linear ** (1 / 2.4) - 0.055)


def soften_lips(path, look):
    """Takes the even pink out of the lips of a head colour map, in place.

    Epic's lip colour is finished by its skin shader (a roughness and
    colour layer this pipeline does not have), so the baked lips come out
    flat and too pink. The lips lie in a fixed place of the head layout
    (`contract.LIPS_UV`); inside it they are found by how much redder than
    the skin around them they are, pulled towards grey and towards that
    skin, and the mask is blurred so the edge fades instead of ending.
    """
    pixels = read_pixels(path)
    height, width, _ = pixels.shape
    u0, v0, u1, v1 = contract.LIPS_UV
    x0, x1 = int(u0 * width), int(u1 * width)
    y0, y1 = int(v0 * height), int(v1 * height)
    area = pixels[y0:y1, x0:x1, :3]
    red = area[..., 0] - area[..., 1]
    edge = np.concatenate([area[0], area[-1], area[:, 0], area[:, -1]])
    skin = edge.mean(axis=0)
    excess = red - float(np.median(edge[:, 0] - edge[:, 1]))
    mask = np.clip((excess - 0.03) / 0.08, 0.0, 1.0)
    mask = mask * mask * (3.0 - 2.0 * mask)
    mask = blur(mask, max(2, width // 256))[..., None]
    grey = (area * np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)).sum(axis=-1, keepdims=True)
    toned = grey + (area - grey) * look["lip_saturation"]
    toned = toned * (1.0 - look["lip_skin_blend"]) + skin * look["lip_skin_blend"]
    pixels[y0:y1, x0:x1, :3] = area * (1.0 - mask) + toned * mask
    write_pixels(pixels, path)


def scalp_under_colour(head, hair, path, colour, look):
    """Tints the scalp of a head colour map towards the hair colour, in place.

    Cards cannot be as dense as hair, and where they thin out (the crown,
    the back of the head) bare pale scalp shows between them as light
    patches. Skin that lies under the cards is darkened towards the hair
    colour, the way a scalp reads under real hair. "Under" is measured, not
    read from the groom: rays leave each skin point around its normal, and
    the share that meets a card within reach is how covered the point is.
    (The atlas' root-to-tip channel is no help: card corners sit on texels
    without coverage, where it holds nothing.)
    """
    mesh = hair.data
    cards = BVHTree.FromPolygons(
        [tuple(v.co) for v in mesh.vertices], [tuple(p.vertices) for p in mesh.polygons]
    )
    chosen = np.nonzero(skin_vertices(head))[0]
    covered = np.zeros(len(head.data.vertices), dtype=np.float32)
    tilt = math.tan(math.radians(30.0))
    for vertex in chosen:
        point = head.data.vertices[vertex]
        normal = point.normal
        side = normal.orthogonal().normalized()
        other = normal.cross(side)
        rays = [normal] + [
            (normal + tilt * (math.cos(a) * side + math.sin(a) * other)).normalized()
            for a in (k * math.pi / 3.0 for k in range(6))
        ]
        origin = point.co + normal * 0.0005
        hits = sum(
            cards.ray_cast(origin, ray, look["scalp_reach_m"])[0] is not None for ray in rays
        )
        covered[vertex] = hits / len(rays)

    # Paint the covered skin triangles into the head's texture layout.
    size = 1024
    mask = np.zeros((size, size), dtype=np.float32)
    head_mesh = head.data
    head_mesh.calc_loop_triangles()
    head_uv = np.empty(len(head_mesh.loops) * 2, dtype=np.float32)
    head_mesh.uv_layers[0].data.foreach_get("uv", head_uv)
    head_uv = head_uv.reshape(-1, 2) * size
    for triangle in head_mesh.loop_triangles:
        if triangle.material_index != contract.HEAD_SKIN_SLOT:
            continue
        value = covered[list(triangle.vertices)]
        if not value.any():
            continue
        a, b, c = (head_uv[i] for i in triangle.loops)
        low = np.floor(np.minimum(np.minimum(a, b), c)).astype(int)
        high = np.ceil(np.maximum(np.maximum(a, b), c)).astype(int) + 1
        low, high = np.clip(low, 0, size), np.clip(high, 0, size)
        if (high <= low).any():
            continue
        px, py = np.meshgrid(np.arange(low[0], high[0]) + 0.5, np.arange(low[1], high[1]) + 0.5)
        det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1])
        if abs(det) < 1e-9:
            continue
        wa = ((b[1] - c[1]) * (px - c[0]) + (c[0] - b[0]) * (py - c[1])) / det
        wb = ((c[1] - a[1]) * (px - c[0]) + (a[0] - c[0]) * (py - c[1])) / det
        wc = 1.0 - wa - wb
        inside = (wa >= -0.02) & (wb >= -0.02) & (wc >= -0.02)
        painted = wa * value[0] + wb * value[1] + wc * value[2]
        window = mask[low[1] : high[1], low[0] : high[0]]
        window[inside] = np.maximum(window[inside], painted[inside])
    # Blurred and then cut off below the middle, the tint keeps clear of
    # the hairline and fades in behind it: a tint that reached the hairline
    # would show as a stain on the forehead and the nape.
    mask = np.clip((blur(mask, 14) - 0.5) / 0.5, 0.0, 1.0)
    mask = mask * mask * (3.0 - 2.0 * mask)

    pixels = read_pixels(path)
    height, width, _ = pixels.shape
    mask = np.repeat(np.repeat(mask, height // size, axis=0), width // size, axis=1)
    mask = (np.clip(mask, 0.0, 1.0) * look["scalp"])[..., None]
    pixels[..., :3] = pixels[..., :3] * (1.0 - mask) + srgb(colour) * mask
    write_pixels(pixels, path)
    return float((covered > 0.5).sum()) / max(len(chosen), 1)


# The iris in the eye colour map: radii from the map's centre, in texture
# space (measured in 0009d). The engine's eye material knows the same two.
IRIS_PUPIL, IRIS_EDGE = 0.04, 0.155


def linear(stored):
    stored = np.clip(np.asarray(stored, dtype=np.float64), 0.0, 1.0)
    return np.where(stored <= 0.04045, stored / 12.92, ((stored + 0.055) / 1.055) ** 2.4)


def grey_iris(path):
    """Takes the colour out of the iris of an eye colour map, in place.

    Eye colour is a parameter of the eye material: one grey iris pattern,
    shared by every character, times a colour that runs from the pupil's
    edge to the rim. Returns that colour for this character's own iris
    (linear, the mean of each half of the iris over its grey), so the
    material can give back what Unreal baked.
    """
    pixels = read_pixels(path)
    height, width, _ = pixels.shape
    rows, columns = np.mgrid[0:height, 0:width]
    radius = np.hypot((rows + 0.5) / height - 0.5, (columns + 0.5) / width - 0.5)
    colour = linear(pixels[..., :3])
    grey = colour.mean(axis=-1)
    middle = 0.5 * (IRIS_PUPIL + IRIS_EDGE)
    found = {}
    for zone, low, high in (("inner", IRIS_PUPIL, middle), ("outer", middle, IRIS_EDGE)):
        ring = (radius > low) & (radius < high)
        found[zone] = [
            round(float(colour[..., c][ring].sum() / max(grey[ring].sum(), 1e-9)), 4)
            for c in range(3)
        ]
    # Grey inside the rim, fading back to the map's own colour just past it.
    share = np.clip((IRIS_EDGE * 1.06 - radius) / (IRIS_EDGE * 0.06), 0.0, 1.0)[..., None]
    mixed = colour * (1.0 - share) + grey[..., None] * share
    pixels[..., :3] = srgb(mixed)
    write_pixels(pixels, path)
    return found


def tint_mask(body, dominant, armature, path, size=1024):
    """Where a skin tint must not reach: palms, soles and nails.

    A body is tinted to go with a head's skin tone (0009d); these stay
    lighter than a tint of the rest makes them. There is no such map in the
    export, so the faces are found on the mesh: hand faces that look the
    way the palm does, foot faces that look down, and the far half of the
    back of each last finger and toe joint. The layout is shared by every
    body, so one mask serves them all.
    """
    mesh = body.data
    bones = armature.data.bones
    at = {name: np.array(bones[name].head_local) for name in bones.keys()}
    normals = np.empty(len(mesh.polygons) * 3, dtype=np.float32)
    mesh.polygons.foreach_get("normal", normals)
    normals = normals.reshape(-1, 3)
    centres = face_centres(mesh)
    joint = np.array(
        [
            max(set(dominant[list(p.vertices)]), key=list(dominant[list(p.vertices)]).count)
            for p in mesh.polygons
        ],
        dtype=object,
    )
    marked = np.zeros(len(mesh.polygons), dtype=bool)

    foot = np.isin(joint, contract.BODY_PARTS["Feet"])
    marked |= foot & (normals[:, 2] < -0.6)
    for side in ("l", "r"):
        hand = at[f"hand_{side}"]
        palm = np.cross(at[f"index_01_{side}"] - hand, at[f"pinky_01_{side}"] - hand)
        palm /= np.linalg.norm(palm)
        if palm[2] > 0.0:
            palm = -palm
        of_hand = np.isin(joint, [j for j in contract.BODY_PARTS["Hands"] if j.endswith(f"_{side}")])
        facing = normals @ palm
        marked |= of_hand & (facing > 0.35)
        for finger in ("index", "middle", "ring", "pinky", "thumb"):
            last, before = at[f"{finger}_03_{side}"], at[f"{finger}_02_{side}"]
            length = np.linalg.norm(last - before)
            along = (centres - last) @ ((last - before) / length)
            nail = (joint == f"{finger}_03_{side}") & (facing < -0.5) & (along > 0.35 * length)
            marked |= nail
        for toe in ("big", "index", "middle", "ring", "little"):
            last, before = at[f"{toe}toe_02_{side}"], at[f"{toe}toe_01_{side}"]
            length = np.linalg.norm(last - before)
            along = (centres - last) @ ((last - before) / length)
            nail = (joint == f"{toe}toe_02_{side}") & (normals[:, 2] > 0.5) & (along > 0.2 * length)
            marked |= nail
    mask = np.clip(blur(paint_faces(body, marked, size), 2), 0.0, 1.0)
    picture = np.repeat(mask[..., None], 4, axis=2)
    picture[..., 3] = 1.0
    write_pixels(picture, path)
    return float(marked.mean())


def hair_colour(melanin, redness):
    """A hair base colour for Unreal's melanin and redness values.

    The usual two-pigment model (d'Eon and others): absorption from
    eumelanin and pheomelanin, turned into a surface colour. An
    approximation of Epic's material, good enough to keep colour a
    parameter; stage 14 owns the real hair shading.
    """
    eumelanin = np.array([0.419, 0.697, 1.37])
    pheomelanin = np.array([0.187, 0.4, 1.05])
    amount = -np.log(max(1.0 - melanin, 1e-4))
    absorption = amount * (eumelanin * (1.0 - redness) + pheomelanin * redness)
    return [float(c) for c in np.exp(-3.2 * np.sqrt(absorption))]


def occlusion_group():
    """The node group the glTF exporter reads occlusion from."""
    name = "glTF Material Output"
    group = bpy.data.node_groups.get(name)
    if group is None:
        group = bpy.data.node_groups.new(name, "ShaderNodeTree")
        group.interface.new_socket(name="Occlusion", in_out="INPUT", socket_type="NodeSocketFloat")
        group.nodes.new("NodeGroupInput")
    return group


def image_node(nodes, path, colour):
    node = nodes.new("ShaderNodeTexImage")
    node.image = bpy.data.images.load(path, check_existing=True)
    node.image.colorspace_settings.name = "sRGB" if colour else "Non-Color"
    return node


def make_material(name, base=None, normal=None, orm=None, factor=None, roughness=0.5, alpha=False):
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    nodes, links = material.node_tree.nodes, material.node_tree.links
    shader = nodes["Principled BSDF"]
    shader.inputs["Roughness"].default_value = roughness
    shader.inputs["Metallic"].default_value = 0.0
    if base:
        texture = image_node(nodes, base, True)
        if factor:
            mix = nodes.new("ShaderNodeMix")
            mix.data_type = "RGBA"
            mix.blend_type = "MULTIPLY"
            mix.inputs["Factor"].default_value = 1.0
            mix.inputs["B"].default_value = (*factor, 1.0)
            links.new(texture.outputs["Color"], mix.inputs["A"])
            links.new(mix.outputs["Result"], shader.inputs["Base Color"])
        else:
            links.new(texture.outputs["Color"], shader.inputs["Base Color"])
        if alpha:
            links.new(texture.outputs["Alpha"], shader.inputs["Alpha"])
    elif factor:
        shader.inputs["Base Color"].default_value = (*factor, 1.0)
    if normal:
        texture = image_node(nodes, normal, False)
        bump = nodes.new("ShaderNodeNormalMap")
        links.new(texture.outputs["Color"], bump.inputs["Color"])
        links.new(bump.outputs["Normal"], shader.inputs["Normal"])
    if orm:
        texture = image_node(nodes, orm, False)
        split = nodes.new("ShaderNodeSeparateColor")
        links.new(texture.outputs["Color"], split.inputs["Color"])
        links.new(split.outputs["Green"], shader.inputs["Roughness"])
        links.new(split.outputs["Blue"], shader.inputs["Metallic"])
        output = nodes.new("ShaderNodeGroup")
        output.node_tree = occlusion_group()
        links.new(split.outputs["Red"], output.inputs["Occlusion"])
    material.use_backface_culling = not alpha
    if alpha:
        material.surface_render_method = "DITHERED"
    return material


def model_folder(root, preset):
    """Where a character's .glb files go.

    A game character goes to `assets/models/character/<name>/`. A preset
    marked `"test": true` answers a question about the pipeline and is not
    shipped: its model stays with its raw exports and it is left out of the
    manifest.
    """
    name = preset["name"]
    if preset.get("test"):
        return os.path.join(root, "assets", "source", "metahuman", name, "model")
    return os.path.join(root, "assets", "models", "character", name)


def groom_parts(preset):
    """Wardrobe slot -> part name for the grooms this character has.

    A character without a beard has no `Beard` part and no `beard`
    material; the parts it does have are named and built alike for all.
    """
    return {
        slot: part for slot, part in contract.GROOM_PARTS.items() if slot in preset["grooms"]
    }


def look_of(preset):
    """The preset's corrections to the look, over the defaults."""
    return {**contract.LOOK, **preset.get("convert", {}).get("look", {})}


def build_textures(preset, source, out_dir):
    """Writes every texture of the character and returns their paths."""
    os.makedirs(out_dir, exist_ok=True)
    name = preset["name"]
    built = os.path.join(source, "built", name)
    maps = os.path.join(source, "dcc", name, "Maps")

    def out(file):
        return os.path.join(out_dir, file)

    def copy(src, file):
        shutil.copyfile(src, out(file))
        return out(file)

    def normal(src, file):
        opengl_normal(src, out(file))
        return out(file)

    def orm(src, file):
        orm_from_srmf(src, out(file))
        return out(file)

    body = os.path.join(built, "Body", "Baked")
    face = os.path.join(built, "Face", "Baked")
    textures = {
        "body": {
            "base": copy(os.path.join(body, "T_Body_BC_VT.png"), "body_BaseColor.png"),
            "normal": normal(os.path.join(body, "T_Body_N_VT.png"), "body_Normal.png"),
            "orm": orm(os.path.join(body, "T_Body_SRMF_VT.png"), "body_ORM.png"),
            "scatter": copy(os.path.join(body, "T_Body_Scatter_VT.png"), "body_Scatter.png"),
        },
        "head": {
            "base": copy(os.path.join(face, "T_Head_LOD1_BC_VT.png"), "head_BaseColor.png"),
            "normal": normal(os.path.join(face, "T_Head_LOD1_N_VT.png"), "head_Normal.png"),
            "orm": orm(os.path.join(face, "T_Head_LOD1_SRMF_VT.png"), "head_ORM.png"),
            "scatter": copy(os.path.join(face, "T_Head_LOD1_Scatter_VT.png"), "head_Scatter.png"),
        },
        "eye": {
            "base": copy(os.path.join(maps, "Eyes_Color.png"), "eye_BaseColor.png"),
            "normal": normal(os.path.join(maps, "Eyes_Normal.png"), "eye_Normal.png"),
        },
        "teeth": {
            "base": copy(os.path.join(maps, "Teeth_Color.png"), "teeth_BaseColor.png"),
            "normal": normal(os.path.join(maps, "Teeth_Normal.png"), "teeth_Normal.png"),
        },
        "lashes": {
            "base": copy(os.path.join(maps, "Eyelashes_Color.png"), "lashes_BaseColor.png"),
        },
    }
    soften_lips(textures["head"]["base"], look_of(preset))
    textures["eye"]["iris"] = grey_iris(textures["eye"]["base"])
    for slot, part in groom_parts(preset).items():
        folder = os.path.join(source, "grooms", slot)
        atlas = [f for f in os.listdir(folder) if f.endswith("CardsAtlas_Attribute.png")]
        if not atlas:
            raise RuntimeError(f"no card attribute atlas in {folder}")
        file = f"{part.lower()}_BaseColor.png"
        card_colour(os.path.join(folder, atlas[0]), out(file), shaded=part == "Hair")
        textures[part.lower()] = {"base": out(file)}
    return textures


def build_materials(preset, textures):
    materials = {
        "skin_body": make_material("skin_body", **only(textures["body"])),
        "skin_head": make_material("skin_head", **only(textures["head"])),
        "eye": make_material("eye", **only(textures["eye"]), roughness=0.08),
        "teeth": make_material("teeth", **only(textures["teeth"]), roughness=0.3),
        "lashes": make_material("lashes", base=textures["lashes"]["base"], alpha=True, roughness=0.6),
    }
    colours = {}
    for slot, part in groom_parts(preset).items():
        parameters = preset["grooms"][slot].get("parameters", {})
        colour = hair_colour(parameters.get("Melanin", 0.8), parameters.get("Redness", 0.3))
        colours[part.lower()] = colour
        materials[part.lower()] = make_material(
            part.lower(),
            base=textures[part.lower()]["base"],
            factor=colour,
            alpha=True,
            roughness=0.55,
        )
    return materials, colours


def only(maps):
    return {key: maps[key] for key in ("base", "normal", "orm") if key in maps}


def assign(obj, material):
    obj.data.materials.clear()
    obj.data.materials.append(material)
    obj.data.polygons.foreach_set("material_index", np.zeros(len(obj.data.polygons), dtype=np.int32))


# --------------------------------------------------------------------------
# Head and grooms


def build_head(obj, materials, lod):
    """Keeps skin, teeth, eyes and lashes; drops Unreal's shader-only shells."""
    mesh = obj.data
    slots = polygon_array(mesh, "material_index")
    keep = np.isin(slots, list(contract.HEAD_SLOTS))
    head = keep_faces(obj, keep, f"Head_LOD{lod}")
    kept_slots = polygon_array(head.data, "material_index")
    order = []
    for slot, material in contract.HEAD_SLOTS.items():
        if material not in order:
            order.append(material)
    head.data.materials.clear()
    for material in order:
        head.data.materials.append(materials[material])
    remap = np.zeros(max(contract.HEAD_SLOTS) + 1, dtype=np.int32)
    for slot, material in contract.HEAD_SLOTS.items():
        remap[slot] = order.index(material)
    head.data.polygons.foreach_set("material_index", remap[kept_slots])
    return head


def skin_vertices(obj):
    """True for the vertices used by skin faces of an untouched head mesh."""
    mesh = obj.data
    mask = np.zeros(len(mesh.vertices), dtype=bool)
    for polygon in mesh.polygons:
        if polygon.material_index == contract.HEAD_SKIN_SLOT:
            mask[list(polygon.vertices)] = True
    return mask


def import_groom(source, name, slot, lod):
    folder = os.path.join(source, "built", name, "Grooms")
    files = [f for f in os.listdir(folder) if f.endswith(f"_CardsMesh_Group0_LOD{lod}.fbx")]
    prefix = contract.GROOM_FILE_PREFIX[slot]
    files = [f for f in files if f.startswith(prefix)]
    if not files:
        raise RuntimeError(f"no built {slot} cards for LOD{lod} in {folder}")
    if len(files) > 1:
        # Left over from a base character whose slot was not replaced.
        raise RuntimeError(f"more than one built {slot} groom for LOD{lod} in {folder}: {files}")
    _, meshes = import_fbx(os.path.join(folder, files[0]))
    obj = meshes[0]
    # Two layers: the card atlas first, then a lightmap layout the cards do
    # not use. The names are no guide (beard and moustache have them the
    # other way round from hair), the order is.
    for layer in list(obj.data.uv_layers)[1:]:
        obj.data.uv_layers.remove(layer)
    return obj


# --------------------------------------------------------------------------
# Export


def export_glb(objects, path, texture_stems, pose=False):
    """Exports to .gltf beside the target, then packs a .glb around it.

    With `pose` the skeleton's `stand` action goes into the file as its one
    animation (two equal keys: a clip needs a length).

    The shipped textures are tiered KTX2 files the engine picks from by
    quality, so the file must not link any image: a glTF loader would load
    whatever it links. The exporter writes a separate .gltf that points at
    the PNG sources; here each material's links are replaced by the names of
    its maps in `extras` (`base_color`, `normal`, `orm`, `scatter`,
    `tint_mask`: file stems under `textures/character/<name>/`), and the JSON
    and the buffer are packed into one .glb. The eye material's `extras`
    also give the iris radii (`iris_pupil`, `iris_edge`).
    """
    folder = os.path.dirname(path)
    os.makedirs(folder, exist_ok=True)
    stem = os.path.splitext(os.path.basename(path))[0]
    temporary = os.path.join(folder, f"{stem}.tmp.gltf")
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=temporary,
        export_format="GLTF_SEPARATE",
        use_selection=True,
        export_keep_originals=True,
        export_yup=True,
        export_apply=False,
        export_normals=True,
        export_tangents=True,
        export_texcoords=True,
        export_materials="EXPORT",
        export_skins=True,
        export_all_influences=False,
        export_morph=True,
        export_morph_normal=True,
        export_morph_tangent=False,
        export_animations=pose,
        export_animation_mode="ACTIONS",
        export_force_sampling=True,
        export_frame_range=True,
        export_anim_single_armature=True,
        export_optimize_animation_size=False,
        export_morph_animation=False,
        export_cameras=False,
        export_lights=False,
        export_extras=False,
    )
    with open(temporary, encoding="utf-8") as handle:
        document = json.load(handle)
    binary = os.path.join(folder, document["buffers"][0]["uri"])
    with open(binary, "rb") as handle:
        buffer = handle.read()
    del document["buffers"][0]["uri"]

    for material in document.get("materials", []):
        if material["name"] in contract.CARD_MATERIALS:
            material["alphaMode"] = "MASK"
            material["alphaCutoff"] = contract.CARD_ALPHA_CUTOFF
            material["doubleSided"] = True
    stems = [
        os.path.splitext(os.path.basename(image["uri"].replace("\\", "/")))[0]
        for image in document.get("images", [])
    ]

    def stem_of(link):
        return stems[document["textures"][link["index"]]["source"]]

    for material in document.get("materials", []):
        maps = {}
        pbr = material.get("pbrMetallicRoughness", {})
        if "baseColorTexture" in pbr:
            maps["base_color"] = stem_of(pbr.pop("baseColorTexture"))
        if "metallicRoughnessTexture" in pbr:
            maps["orm"] = stem_of(pbr.pop("metallicRoughnessTexture"))
        if "normalTexture" in material:
            maps["normal"] = stem_of(material.pop("normalTexture"))
        material.pop("occlusionTexture", None)
        # Nothing on a character is metal. Without this the factor defaults
        # to 1 once the texture link is gone, and a tool that does not bind
        # the `orm` map (whose blue channel is 0) would shade the skin as
        # metal.
        material.setdefault("pbrMetallicRoughness", pbr)["metallicFactor"] = 0.0
        scatter = maps.get("base_color", "").replace("_BaseColor", "_Scatter")
        if material["name"] in contract.SKIN_MATERIALS and scatter in texture_stems:
            maps["scatter"] = scatter
        if material["name"] == contract.TINTED_MATERIAL and contract.TINT_MASK in texture_stems:
            maps["tint_mask"] = contract.TINT_MASK
        if material["name"] == contract.EYE_MATERIAL:
            maps["iris_pupil"] = str(IRIS_PUPIL)
            maps["iris_edge"] = str(IRIS_EDGE)
        material["extras"] = maps
    for key in ("textures", "images", "samplers"):
        document.pop(key, None)

    text = json.dumps(document, separators=(",", ":")).encode("utf-8")
    text += b" " * (-len(text) % 4)
    buffer += b"\0" * (-len(buffer) % 4)
    total = 12 + 8 + len(text) + 8 + len(buffer)
    with open(path, "wb") as handle:
        handle.write(struct.pack("<4sII", b"glTF", 2, total))
        handle.write(struct.pack("<I4s", len(text), b"JSON"))
        handle.write(text)
        handle.write(struct.pack("<I4s", len(buffer), b"BIN\0"))
        handle.write(buffer)
    os.remove(temporary)
    os.remove(binary)
    return document


def ron(value, indent=0):
    """Just enough RON for the manifest: maps, lists, strings, numbers."""
    pad = "    " * (indent + 1)
    end = "    " * indent
    if isinstance(value, dict):
        rows = [f'{pad}"{key}": {ron(item, indent + 1)},' for key, item in value.items()]
        return "{\n" + "\n".join(rows) + f"\n{end}}}" if rows else "{}"
    if isinstance(value, (list, tuple)):
        if all(not isinstance(item, (dict, list, tuple)) for item in value):
            return "[" + ", ".join(ron(item) for item in value) + "]"
        rows = [f"{pad}{ron(item, indent + 1)}," for item in value]
        return "[\n" + "\n".join(rows) + f"\n{end}]"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, str):
        return json.dumps(value)
    if isinstance(value, float):
        return repr(round(value, 5))
    return str(value)


# --------------------------------------------------------------------------


def write_manifest(path, name, manifest):
    """Puts this character's entry into the manifest, keeping the others.

    The file is one map of character name to entry, written only here, so
    the other entries are found by their first and last lines.
    """
    entries = {}
    if os.path.exists(path):
        with open(path, encoding="utf-8") as handle:
            lines = handle.read().splitlines()
        current = None
        for line in lines:
            if current is None and line.startswith('    "') and line.endswith('": {'):
                current = line[5:-4]
                entries[current] = [line]
            elif current is not None:
                entries[current].append(line)
                if line == "    },":
                    current = None
    entries[name] = f'    "{name}": {ron(manifest, 1)},'.splitlines()
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("// Written by tools/metahuman/blender/convert.py. Do not edit.\n{\n")
        for key in sorted(entries):
            handle.write("\n".join(entries[key]) + "\n")
        handle.write("}\n")


def engine_version(source):
    """The Unreal version the export stage recorded, or an empty string."""
    try:
        with open(os.path.join(source, "export_report.json"), encoding="utf-8") as handle:
            return json.load(handle).get("engine", "")
    except (OSError, ValueError):
        return ""


def main():
    arguments = sys.argv[sys.argv.index("--") + 1 :]
    preset_path, source, root = arguments[:3]
    with open(preset_path, encoding="utf-8") as handle:
        preset = json.load(handle)
    with open(os.path.join(HERE, "expressions.json"), encoding="utf-8") as handle:
        expressions = json.load(handle)["expressions"]
    if len(expressions) > contract.MAX_MORPHS:
        raise RuntimeError(f"{len(expressions)} expressions, contract allows {contract.MAX_MORPHS}")
    name = preset["name"]
    lods = preset["convert"]["lods"]
    model_dir = model_folder(root, preset)
    texture_dir = os.path.join(source, "textures")
    # What a garment hides, as a mask and as numbers: local, beside the
    # raw exports.
    garment_dir = os.path.join(source, "garment")

    bpy.ops.wm.read_factory_settings(use_empty=True)

    log("textures")
    textures = build_textures(preset, source, texture_dir)
    materials, colours = build_materials(preset, textures)

    log("import")
    body_armature, body_meshes = import_fbx(body_file(source, name, preset))
    worn = bool(preset.get("outfits"))
    cut_meshes = []
    outfit_report = {"lods": []}
    if worn:
        # The body as the build cut it, only to learn what the garment hides.
        cut_armature, cut_meshes = import_fbx(
            os.path.join(source, "built", name, "Body", f"SKM_{name}_BodyMesh.fbx")
        )
        remove_objects([cut_armature])
        for mesh in body_meshes:
            first_tile(mesh)
        for material, colour in OUTFIT_COLOURS.items():
            materials[material] = make_material(material, factor=colour, roughness=0.85)
    head_armature, head_meshes = import_fbx(
        os.path.join(source, "built", "Export", "Geometry", f"{name}_Head.fbx")
    )

    log("face rig")
    rig = FaceRig(os.path.join(source, "dna", f"{name}_Head.dna"), head_armature)
    log(f"  DNA to scene fit over {rig.shared} joints, worst {rig.fit_error * 1000:.3f} mm")
    if rig.fit_error > 0.002:
        raise RuntimeError("the DNA joints do not line up with the exported skeleton")

    report = {"lods": [], "morph_reach_m": {}, "morphs": []}
    # What goes into each file: (part file, "near" or "far") -> objects.
    files_of = {}
    skeleton = None
    target_of = None
    sockets = None
    for lod, choice in enumerate(lods):
        log(f"LOD{lod}: body {choice['body']}, head {choice['head']}, grooms {choice['groom']}")
        body_source = lod_of(body_meshes, choice["body"])
        head_source = lod_of(head_meshes, choice["head"])

        kept = contract.LOD_MORPHS[lod]
        kept = expressions if kept is None else {key: expressions[key] for key in kept}
        reach = bake_expressions(rig, head_source, kept)
        if lod == 0:
            report["morph_reach_m"] = {key: round(value, 4) for key, value in reach.items()}
        skin_mask = skin_vertices(head_source)

        grooms = {}
        morphs = {}
        for slot, part in groom_parts(preset).items():
            groom = import_groom(source, name, slot, choice["groom"])
            groom.name = groom.data.name = f"{part}_LOD{lod}"
            if part in contract.GROOMS_WITH_MORPHS and kept:
                copy_expressions(head_source, skin_mask, groom, kept)
            morphs[part] = prune_morphs(groom)
            assign(groom, materials[part.lower()])
            grooms[part] = groom
        if lod == 0:
            share = scalp_under_colour(
                head_source,
                grooms["Hair"],
                textures["head"]["base"],
                colours["hair"],
                look_of(preset),
            )
            log(f"  scalp under-colour on {share * 100:.0f}% of the head skin")

        if skeleton is None:
            skeleton, target_of = build_skeleton(body_armature, head_armature, name)

        names, index, weight = weights_of(head_source)
        set_weights(head_source, names, index, weight, target_of, "head")
        head = build_head(head_source, materials, lod)
        morphs["Head"] = prune_morphs(head)
        report["morphs"].append({part: names for part, names in morphs.items() if names})

        names, index, weight = weights_of(body_source)
        dominant = set_weights(body_source, names, index, weight, target_of, contract.ROOT_JOINT)
        assign(body_source, materials["skin_body"])
        if sockets is None:
            sockets = add_sockets(skeleton, body_source, head)
            share = tint_mask(
                body_source,
                dominant,
                skeleton,
                os.path.join(texture_dir, f"{contract.TINT_MASK}.png"),
            )
            log(f"  tint mask keeps {share * 100:.1f}% of the body's faces out of the tint")
        hidden = None
        if worn:
            hidden = hidden_faces(body_source, lod_of(cut_meshes, choice["body"]))
            if lod == 0:
                os.makedirs(garment_dir, exist_ok=True)
                mask = paint_faces(body_source, hidden, 1024)
                picture = np.repeat(mask[..., None], 4, axis=2)
                picture[..., 3] = 1.0
                write_pixels(picture, os.path.join(garment_dir, "outfit_hidden.png"))
        parts = split_body(body_source, dominant, lod, hidden)
        if worn:
            outfit, found = import_outfit(source, name, choice["body"], target_of, materials)
            outfit.name = outfit.data.name = f"Outfit_LOD{lod}"
            parts["Outfit"] = outfit
            found["lod"] = lod
            found["triangles"] = triangle_count(outfit)
            found["body_triangles_hidden"] = {
                part[: -len("_under")]: triangle_count(obj)
                for part, obj in parts.items()
                if part.endswith("_under")
            }
            found["body_triangles_shown"] = {
                part: triangle_count(obj)
                for part, obj in parts.items()
                if part in contract.BODY_PARTS
            }
            outfit_report["lods"].append(found)

        for groom in grooms.values():
            groom.vertex_groups.clear()
            group = groom.vertex_groups.new(name="head")
            group.add(list(range(len(groom.data.vertices))), 1.0, "REPLACE")

        level = {"Head": head, **parts, **grooms}
        for part, obj in level.items():
            bind(obj, skeleton)
            # Unreal's vertex colours are masks for its own materials.
            for attribute in list(obj.data.color_attributes):
                obj.data.color_attributes.remove(attribute)
            if part == "Outfit":
                file = "garment"
            elif part in grooms or part == "Head":
                file = part.lower()
            else:
                file = "body"
            files_of.setdefault((file, "near" if lod == 0 else "far"), []).append(obj)
        report["lods"].append(
            {"lod": lod, "triangles": {part: triangle_count(obj) for part, obj in level.items()}}
        )

    remove_objects(body_meshes + head_meshes + cut_meshes + [head_armature])
    lowest = min(v.co.z for objs in files_of.values() for obj in objs for v in obj.data.vertices)
    standing_pose(skeleton)

    log("export")
    files = sorted(os.listdir(texture_dir))
    stems = {os.path.splitext(f)[0] for f in files}
    shown_dir = (
        f"assets/source/metahuman/{name}/model"
        if preset.get("test")
        else f"assets/models/character/{name}"
    )
    models, documents, total_bytes = {}, {}, 0
    for (file, reach), objects in files_of.items():
        path = os.path.join(model_dir, f"{file}.{reach}.glb")
        # The body files carry the sockets and the standing pose.
        body = file == "body"
        extra = [bpy.data.objects[s] for s in sockets] if body else []
        documents[(file, reach)] = export_glb([skeleton, *objects, *extra], path, stems, pose=body)
        models.setdefault(file, {})[reach] = f"{shown_dir}/{file}.{reach}.glb"
        total_bytes += os.path.getsize(path)
        log(f"  {file}.{reach}.glb {os.path.getsize(path) / 1e6:.1f} MB")
    document = documents[("body", "near")]
    materials_used = {}
    for found in documents.values():
        for material in found.get("materials", []):
            materials_used[material["name"]] = material["extras"]
    manifest = {
        "name": name,
        "preset": f"tools/metahuman/presets/{name}.json",
        "models": models,
        "model_bytes": total_bytes,
        "engine": engine_version(source),
        "blender": bpy.app.version_string,
        "joints": [j for j in contract.JOINTS],
        "morph_targets": list(expressions),
        "lod_morph_targets": [
            list(expressions) if kept is None else list(kept) for kept in contract.LOD_MORPHS
        ],
        # What each part keeps of them at each level: a target that does not
        # move a part is left out of it.
        "part_morph_targets": report["morphs"],
        "standing_pose": STAND_ACTION,
        "iris": textures["eye"]["iris"],
        "sockets": sockets,
        "lods": report["lods"],
        "lowest_point_m": round(float(lowest), 4),
        "hair_colours": colours,
        "textures": [os.path.splitext(file)[0] for file in files],
        "gltf": {
            "skins": len(document.get("skins", [])),
            "skin_joints": len(document["skins"][0]["joints"]) if document.get("skins") else 0,
            "meshes": sum(len(found.get("meshes", [])) for found in documents.values()),
            "animations": [a.get("name", "") for a in document.get("animations", [])],
            "materials": materials_used,
        },
        "morph_reach_m": report["morph_reach_m"],
    }
    if worn:
        manifest["garment"] = {
            # The body parts the garment hides (`<Part>_under_LOD<n>` nodes).
            "hides": sorted({part for found in outfit_report["lods"] for part in found["body_triangles_hidden"]}),
            "colours": {key: list(value) for key, value in OUTFIT_COLOURS.items()},
        }
        with open(os.path.join(garment_dir, "outfit.json"), "w", encoding="utf-8") as handle:
            json.dump(outfit_report, handle, indent=2)
    if not preset.get("test"):
        write_manifest(os.path.join(root, "tools", "metahuman", "manifest.ron"), name, manifest)
    log(f"wrote {len(documents)} files to {model_dir} ({total_bytes / 1e6:.1f} MB)")


if __name__ == "__main__":
    main()
