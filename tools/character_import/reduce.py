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


def _shares(a, b, c, at):
    """How much of each corner of the triangles a, b, c the points `at`
    on them are (barycentric coordinates), (count, 3)."""
    v0, v1, v2 = b - a, c - a, at - a
    d00, d01, d11 = (v0 * v0).sum(1), (v0 * v1).sum(1), (v1 * v1).sum(1)
    d20, d21 = (v2 * v0).sum(1), (v2 * v1).sum(1)
    det = d00 * d11 - d01 * d01
    det = np.where(np.abs(det) > 1e-30, det, 1.0)
    v = np.clip((d11 * d20 - d01 * d21) / det, 0.0, 1.0)
    w = np.clip((d00 * d21 - d01 * d20) / det, 0.0, 1.0)
    u = np.clip(1.0 - v - w, 0.0, 1.0)
    share = np.stack([u, v, w], axis=1)
    return share / np.maximum(share.sum(axis=1, keepdims=True), 1e-12)


def _area(corners):
    """Areas of triangles given as (count, 3, 2 or 3) corners."""
    first, second = corners[:, 1] - corners[:, 0], corners[:, 2] - corners[:, 0]
    if corners.shape[2] == 2:
        return np.abs(first[:, 0] * second[:, 1] - first[:, 1] * second[:, 0]) * 0.5
    return np.linalg.norm(np.cross(first, second), axis=1) * 0.5


class Surface:
    """A mesh to read values off at the nearest point of its surface."""

    def __init__(self, mesh):
        self.mesh = mesh
        self.piece = None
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
        share = _shares(a, b, c, at)
        return face, share, distance

    def lay_out(self, points, triangles):
        """Texture coordinates for the corners of triangles on this
        surface, (count, 3, 2): each triangle whole within the piece of
        the layout most of it lies on."""
        source = self.mesh
        if self.piece is None:
            self.piece = islands(source, by_place=False)
        points = np.asarray(points, dtype=np.float64)
        corner = points[triangles]
        # The piece most of the triangle lies on: asked at its middle, its
        # corners and the middles of its edges; a draw goes to the middle.
        asked = np.concatenate(
            [corner.mean(axis=1)[:, None], corner, (corner + np.roll(corner, 1, axis=1)) * 0.5], axis=1
        )
        face, _, _ = self.nearest(asked.reshape(-1, 3))
        found = self.piece[face].reshape(-1, 7)
        votes = (found[:, :, None] == found[:, None, :]).sum(axis=2).astype(np.float64)
        votes[:, 0] += 0.5
        piece = found[np.arange(len(found)), votes.argmax(axis=1)]
        out = np.zeros((len(triangles), 3, 2))
        for number in np.unique(piece):
            rows = np.nonzero(piece == number)[0]
            faces = source.triangles[self.piece == number].astype(np.int64)
            used, local = np.unique(faces, return_inverse=True)
            local = local.reshape(-1, 3)
            place = source.positions[used].astype(np.float64)
            tree = BVHTree.FromPolygons([Vector(p) for p in place.tolist()], local.tolist())
            # Each triangle's corners, and its middle last.
            asked = np.concatenate([corner[rows], corner[rows].mean(axis=1)[:, None]], axis=1).reshape(-1, 3)
            at = np.zeros((len(asked), 3))
            hit = np.zeros(len(asked), dtype=np.int64)
            for row, point in enumerate(asked.tolist()):
                location, _normal, index, _far = tree.find_nearest(Vector(point))
                at[row], hit[row] = location, index
            share = _shares(place[local[hit, 0]], place[local[hit, 1]], place[local[hit, 2]], at)
            layout = source.uv[used].astype(np.float64)
            uv = (layout[local[hit]] * share[:, :, None]).sum(axis=1).reshape(-1, 4, 2)
            # A piece that is not convex can put a triangle's corners round
            # a bay of it, and its inside over whatever lies in the bay.
            # Such a triangle shows up as far too large in the layout for
            # its size on the surface: it is drawn in one colour, that of
            # its middle, instead.
            scale = _area(layout[local]).sum() / max(_area(place[local]).sum(), 1e-12)
            spread = _area(uv[:, :3]) / np.maximum(_area(corner[rows]) * scale, 1e-12)
            uv[spread > 3.0, :3] = uv[spread > 3.0, 3:]
            out[rows] = uv[:, :3]
        return out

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
        if source.colour is not None:
            colour = (source.colour[corners].astype(np.float64) * share[:, :, None]).sum(axis=1)
            target.colour = colour.astype(np.float32)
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
    tri = tri[(tri[:, 0] != tri[:, 1]) & (tri[:, 1] != tri[:, 2]) & (tri[:, 0] != tri[:, 2])]
    data = bpy.data.meshes.new("reduce")
    data.vertices.add(len(points))
    data.vertices.foreach_set("co", points.ravel())
    data.loops.add(len(tri) * 3)
    data.loops.foreach_set("vertex_index", tri.ravel().astype(np.int32))
    data.polygons.add(len(tri))
    data.polygons.foreach_set("loop_start", np.arange(len(tri), dtype=np.int32) * 3)
    data.polygons.foreach_set("loop_total", np.full(len(tri), 3, dtype=np.int32))
    data.update(calc_edges=True)
    return data


def _from_blender(data):
    """(points, triangles) of a Blender mesh."""
    data.calc_loop_triangles()
    loops = np.zeros(len(data.loop_triangles) * 3, dtype=np.int32)
    data.loop_triangles.foreach_get("loops", loops)
    vertex = np.zeros(len(data.loops), dtype=np.int32)
    data.loops.foreach_get("vertex_index", vertex)
    points = np.zeros(len(data.vertices) * 3, dtype=np.float32)
    data.vertices.foreach_get("co", points)
    return points.reshape(-1, 3), vertex[loops].reshape(-1, 3).astype(np.int64)


def shape(mesh, triangles):
    """The shape of `mesh` at about `triangles` triangles: (points,
    triangles), welded to one skin."""
    data = _to_blender(mesh)
    obj = bpy.data.objects.new("reduce", data)
    bpy.context.scene.collection.objects.link(obj)
    modifier = obj.modifiers.new("decimate", "DECIMATE")
    modifier.decimate_type = "COLLAPSE"
    modifier.ratio = min(1.0, triangles / max(len(data.polygons), 1))
    modifier.use_collapse_triangulate = True
    evaluated = obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    points, tri = _from_blender(evaluated.to_mesh())
    evaluated.to_mesh_clear()
    bpy.data.objects.remove(obj)
    bpy.data.meshes.remove(data)
    return points, tri


def decimate(mesh, triangles, surface=None, morphs=False):
    """`mesh` at about `triangles` triangles. `surface` is what the
    reduced mesh's values are read off; `mesh` itself by default.

    Only the shape goes through the decimator. A texture layout cut into
    many pieces (the skin's is an atlas of hundreds) does not survive it:
    a reduced triangle whose corners end up in two pieces draws whatever
    lies between them in the texture. So each reduced triangle is laid
    out afterwards, whole, in the piece of the original's layout that most
    of it lies on (`Surface.lay_out`).
    """
    surface = surface or Surface(mesh)
    points, tri = shape(mesh, triangles)
    if mesh.uv is None:
        out = meshes.Mesh(points, tri)
    else:
        # One vertex for every different place in the layout a point has.
        uv = surface.lay_out(points, tri)
        corners = np.concatenate([tri.reshape(-1, 1).astype(np.float64), np.round(uv.reshape(-1, 2), 6)], axis=1)
        rows, corner = np.unique(corners, axis=0, return_inverse=True)
        out = meshes.Mesh(points[rows[:, 0].astype(np.int64)], corner.reshape(-1, 3))
        out.uv = rows[:, 1:].astype(np.float32)
    surface.carry(out, weights=mesh.joints is not None, morphs=morphs)
    return out.finish()


def islands(mesh, by_place=True):
    """Per triangle, the number of the connected piece it belongs to:
    pieces of the surface, or with `by_place` off pieces of its texture
    layout (vertices at one place that differ are then not joined)."""
    same = parts.weld(mesh.positions) if by_place else np.arange(len(mesh))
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
