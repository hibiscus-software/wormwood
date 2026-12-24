# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Fewer triangles: the lower levels of detail and the meshes that arrive
heavier than the engine's budgets.

Blender's collapse decimator does the reducing, on the surface welded to
one skin (a vertex split by a texture seam is one point to it) with the
texture layout and the vertex colours along. Everything else the reduced
mesh carries (normals, joint weights, morph targets) is read off the
original at the nearest point of its surface, so the reduced mesh shades,
bends and moves like the one it stands in for.

Runs inside Blender (bpy); the meshes in and out are `mesh.Mesh`.
"""

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

import mesh as meshes
import parts


class Surface:
    """A mesh to read values off at the nearest point of its surface."""

    def __init__(self, mesh):
        self.mesh = mesh
        self.tree = BVHTree.FromPolygons(
            [Vector(p) for p in mesh.positions.astype(float).tolist()], mesh.triangles.tolist()
        )

    def nearest(self, points):
        """Per point: the triangle nearest to it, the weights of its three
        corners at the nearest point, and how far that is."""
        face = np.zeros(len(points), dtype=np.int64)
        at = np.zeros((len(points), 3))
        distance = np.zeros(len(points))
        for row, point in enumerate(np.asarray(points, dtype=float).tolist()):
            location, _normal, index, far = self.tree.find_nearest(Vector(point))
            face[row], at[row], distance[row] = index, location, far
        a, b, c = (self.mesh.positions[self.mesh.triangles[face, k]].astype(np.float64) for k in range(3))
        v0, v1, v2 = b - a, c - a, at - a
        d00, d01, d11 = (v0 * v0).sum(1), (v0 * v1).sum(1), (v1 * v1).sum(1)
        d20, d21 = (v2 * v0).sum(1), (v2 * v1).sum(1)
        det = d00 * d11 - d01 * d01
        det = np.where(np.abs(det) > 1e-30, det, 1.0)
        v = np.clip((d11 * d20 - d01 * d21) / det, 0.0, 1.0)
        w = np.clip((d00 * d21 - d01 * d20) / det, 0.0, 1.0)
        u = np.clip(1.0 - v - w, 0.0, 1.0)
        share = np.stack([u, v, w], axis=1)
        share /= np.maximum(share.sum(axis=1, keepdims=True), 1e-12)
        return face, share, distance

    def carry(self, target, normals=True, weights=True, morphs=False, limit=4):
        """Gives `target` what this surface has where each of its vertices
        lies. Returns the distances."""
        source = self.mesh
        face, share, distance = self.nearest(target.positions)
        corners = source.triangles[face]
        if normals:
            normal = (source.normals[corners].astype(np.float64) * share[:, :, None]).sum(axis=1)
            normal /= np.maximum(np.linalg.norm(normal, axis=1, keepdims=True), 1e-12)
            target.normals = normal.astype(np.float32)
        if weights:
            joints = source.joints[corners].reshape(len(target), -1)
            weight = (source.weights[corners].astype(np.float64) * share[:, :, None]).reshape(len(target), -1)
            target.joints, target.weights = meshes.merge_weights(joints, weight, limit)
        if morphs:
            for name, (where, moved, turned) in source.morphs.items():
                dense = np.zeros((len(source), 6), dtype=np.float32)
                dense[where, :3], dense[where, 3:] = moved, turned
                value = (dense[corners].astype(np.float64) * share[:, :, None]).sum(axis=1)
                rows = np.nonzero(np.abs(value).max(axis=1) > 0.0)[0].astype(np.uint32)
                target.morphs[name] = (
                    rows,
                    value[rows, :3].astype(np.float32),
                    value[rows, 3:].astype(np.float32),
                )
        return distance


def _to_blender(mesh):
    same = parts.weld(mesh.positions)
    points = np.zeros((int(same.max()) + 1, 3), dtype=np.float32)
    points[same] = mesh.positions
    tri = same[mesh.triangles]
    whole = (tri[:, 0] != tri[:, 1]) & (tri[:, 1] != tri[:, 2]) & (tri[:, 0] != tri[:, 2])
    tri, corners = tri[whole], mesh.triangles[whole]
    data = bpy.data.meshes.new("reduce")
    data.vertices.add(len(points))
    data.vertices.foreach_set("co", points.ravel())
    data.loops.add(len(tri) * 3)
    data.loops.foreach_set("vertex_index", tri.ravel().astype(np.int32))
    data.polygons.add(len(tri))
    data.polygons.foreach_set("loop_start", np.arange(len(tri), dtype=np.int32) * 3)
    data.polygons.foreach_set("loop_total", np.full(len(tri), 3, dtype=np.int32))
    if mesh.uv is not None:
        layer = data.uv_layers.new(name="uv")
        layer.data.foreach_set("uv", mesh.uv[corners.ravel()].astype(np.float32).ravel())
    if mesh.colour is not None:
        layer = data.color_attributes.new("colour", "FLOAT_COLOR", "CORNER")
        layer.data.foreach_set("color", mesh.colour[corners.ravel()].astype(np.float32).ravel())
    data.update(calc_edges=True)
    return data


def _from_blender(data, like):
    data.calc_loop_triangles()
    count = len(data.loop_triangles)
    loops = np.zeros(count * 3, dtype=np.int32)
    data.loop_triangles.foreach_get("loops", loops)
    vertex = np.zeros(len(data.loops), dtype=np.int32)
    data.loops.foreach_get("vertex_index", vertex)
    points = np.zeros(len(data.vertices) * 3, dtype=np.float32)
    data.vertices.foreach_get("co", points)
    points = points.reshape(-1, 3)
    columns = [vertex[loops].astype(np.float64)[:, None]]
    if like.uv is not None:
        uv = np.zeros(len(data.loops) * 2, dtype=np.float32)
        data.uv_layers[0].data.foreach_get("uv", uv)
        columns.append(uv.reshape(-1, 2)[loops].astype(np.float64))
    if like.colour is not None:
        colour = np.zeros(len(data.loops) * 4, dtype=np.float32)
        data.color_attributes[0].data.foreach_get("color", colour)
        columns.append(colour.reshape(-1, 4)[loops].astype(np.float64))
    # One vertex for every different (point, layout place, colour) a corner has.
    rows, first, corner = np.unique(
        np.round(np.concatenate(columns, axis=1), 6), axis=0, return_index=True, return_inverse=True
    )
    out = meshes.Mesh(points[rows[:, 0].astype(np.int64)], corner.reshape(-1, 3))
    at = 1
    if like.uv is not None:
        out.uv = rows[:, at : at + 2].astype(np.float32)
        at += 2
    if like.colour is not None:
        out.colour = rows[:, at : at + 4].astype(np.float32)
    return out


def decimate(mesh, triangles, surface=None, morphs=False):
    """`mesh` at about `triangles` triangles. `surface` is what normals,
    weights and (with `morphs`) morph targets are read off; `mesh` itself
    by default."""
    data = _to_blender(mesh)
    obj = bpy.data.objects.new("reduce", data)
    bpy.context.scene.collection.objects.link(obj)
    modifier = obj.modifiers.new("decimate", "DECIMATE")
    modifier.decimate_type = "COLLAPSE"
    modifier.ratio = min(1.0, triangles / max(len(data.polygons), 1))
    modifier.use_collapse_triangulate = True
    evaluated = obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    reduced = evaluated.to_mesh()
    out = _from_blender(reduced, mesh)
    evaluated.to_mesh_clear()
    bpy.data.objects.remove(obj)
    bpy.data.meshes.remove(data)
    (surface or Surface(mesh)).carry(out, weights=mesh.joints is not None, morphs=morphs)
    return out.finish()


def islands(mesh):
    """Per triangle, the number of the connected piece it belongs to."""
    same = parts.weld(mesh.positions)
    tri = same[mesh.triangles].astype(np.int64)
    label = np.arange(int(same.max()) + 1, dtype=np.int64)
    while True:
        low = label[tri].min(axis=1)
        updated = label.copy()
        for corner in range(3):
            np.minimum.at(updated, tri[:, corner], low)
        updated = updated[updated]
        if np.array_equal(updated, label):
            break
        label = updated
    _, piece = np.unique(label[tri[:, 0]], return_inverse=True)
    return piece.reshape(-1)


def thin(mesh, triangles):
    """A mesh of separate strands (brow fibres, lashes) at about
    `triangles` triangles: whole strands are left out, evenly, and the
    ones kept are untouched. Collapsing strands would shred them."""
    piece = islands(mesh)
    count = int(piece.max()) + 1
    keep = min(1.0, triangles / max(mesh.triangle_count, 1))
    # The strands in their order of appearance, every so-many-th kept.
    kept = np.floor(np.arange(count + 1) * keep)
    chosen = (kept[1:] - kept[:-1]) > 0
    return mesh.faces(chosen[piece])
