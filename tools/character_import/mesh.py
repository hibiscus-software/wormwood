# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""A triangle mesh as arrays, the way a glTF primitive holds one.

Every attribute is per vertex; a vertex that needs two normals or two
texture coordinates is two vertices. Morph targets are kept sparse: the
rows a target moves and what it adds to their position and normal.
"""

import numpy as np


class Mesh:
    def __init__(self, positions, triangles):
        self.positions = np.asarray(positions, dtype=np.float32)
        self.triangles = np.asarray(triangles, dtype=np.uint32).reshape(-1, 3)
        self.normals = None
        self.tangents = None
        self.uv = None
        self.colour = None
        # Per vertex, four joint indices into the contract's joint list and
        # their weights.
        self.joints = None
        self.weights = None
        # name -> (rows, position deltas, normal deltas)
        self.morphs = {}

    def __len__(self):
        return len(self.positions)

    @property
    def triangle_count(self):
        return len(self.triangles)

    def copy(self):
        out = Mesh(self.positions.copy(), self.triangles.copy())
        for key in ("normals", "tangents", "uv", "colour", "joints", "weights"):
            value = getattr(self, key)
            setattr(out, key, None if value is None else value.copy())
        out.morphs = {name: tuple(part.copy() for part in morph) for name, morph in self.morphs.items()}
        return out

    def take_vertices(self, rows, triangles):
        """A mesh of the vertices `rows`, in that order, with `triangles`
        already numbered in the new order."""
        out = Mesh(self.positions[rows], triangles)
        for key in ("normals", "tangents", "uv", "colour", "joints", "weights"):
            value = getattr(self, key)
            if value is not None:
                setattr(out, key, value[rows])
        new_row = np.full(len(self.positions), -1, dtype=np.int64)
        new_row[rows] = np.arange(len(rows))
        for name, (where, moved, turned) in self.morphs.items():
            kept = new_row[where] >= 0
            if kept.any():
                out.morphs[name] = (new_row[where][kept].astype(np.uint32), moved[kept], turned[kept])
        return out

    def faces(self, keep):
        """The mesh of the triangles where `keep` is true. Vertices keep
        their attributes, so both sides of a cut shade as one surface."""
        triangles = self.triangles[keep]
        rows = np.unique(triangles)
        new_row = np.full(len(self.positions), -1, dtype=np.int64)
        new_row[rows] = np.arange(len(rows))
        return self.take_vertices(rows, new_row[triangles])

    def face_centres(self):
        return self.positions[self.triangles].mean(axis=1)

    def face_normals(self):
        a, b, c = (self.positions[self.triangles[:, i]].astype(np.float64) for i in range(3))
        normal = np.cross(b - a, c - a)
        length = np.linalg.norm(normal, axis=1, keepdims=True)
        return normal / np.maximum(length, 1e-20)

    def prune_morphs(self, floor):
        """Drops the targets that move no vertex by `floor` metres, and
        from the others the rows they leave alone. Returns what each kept
        target moves at most."""
        kept, reach = {}, {}
        for name, (where, moved, turned) in self.morphs.items():
            far = np.linalg.norm(moved, axis=1)
            if not len(where) or far.max() < floor:
                continue
            rows = (far > 1e-6) | (np.abs(turned).max(axis=1) > 1e-3)
            kept[name] = (where[rows], moved[rows], turned[rows])
            reach[name] = float(far.max())
        self.morphs = kept
        return reach

    def bind_to(self, joint):
        """Hangs the whole mesh on one joint."""
        self.joints = np.zeros((len(self), 4), dtype=np.int64)
        self.joints[:, 0] = joint
        self.weights = np.zeros((len(self), 4), dtype=np.float32)
        self.weights[:, 0] = 1.0

    def finish(self):
        """Fills in what a primitive of the engine's files must have."""
        if self.uv is not None and self.tangents is None:
            self.compute_tangents()
        return self

    def dominant_joint(self):
        """Per vertex, the joint with the largest weight."""
        return self.joints[np.arange(len(self.joints)), self.weights.argmax(axis=1)]

    def compute_tangents(self):
        """Tangents from the texture layout (xyz and the bitangent's sign),
        for meshes whose source brings none."""
        positions = self.positions.astype(np.float64)
        uv = self.uv.astype(np.float64)
        tri = self.triangles
        edge1 = positions[tri[:, 1]] - positions[tri[:, 0]]
        edge2 = positions[tri[:, 2]] - positions[tri[:, 0]]
        d1 = uv[tri[:, 1]] - uv[tri[:, 0]]
        d2 = uv[tri[:, 2]] - uv[tri[:, 0]]
        det = d1[:, 0] * d2[:, 1] - d2[:, 0] * d1[:, 1]
        scale = np.where(np.abs(det) > 1e-20, 1.0 / np.where(det == 0.0, 1.0, det), 0.0)[:, None]
        along = (edge1 * d2[:, 1:2] - edge2 * d1[:, 1:2]) * scale
        across = (edge2 * d1[:, 0:1] - edge1 * d2[:, 0:1]) * scale
        tangent = np.zeros_like(positions)
        bitangent = np.zeros_like(positions)
        for corner in range(3):
            np.add.at(tangent, tri[:, corner], along)
            np.add.at(bitangent, tri[:, corner], across)
        normal = self.normals.astype(np.float64)
        tangent -= normal * (tangent * normal).sum(axis=1, keepdims=True)
        length = np.linalg.norm(tangent, axis=1, keepdims=True)
        # A vertex whose faces have no layout gets any direction across its
        # normal: it has no normal map to turn either.
        spare = np.cross(normal, np.where(np.abs(normal[:, :1]) < 0.9, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]))
        spare /= np.maximum(np.linalg.norm(spare, axis=1, keepdims=True), 1e-20)
        tangent = np.where(length > 1e-12, tangent / np.maximum(length, 1e-12), spare)
        sign = np.where((np.cross(normal, tangent) * bitangent).sum(axis=1) < 0.0, -1.0, 1.0)
        self.tangents = np.concatenate([tangent, sign[:, None]], axis=1).astype(np.float32)


def join(meshes):
    """Several meshes as one. Morph targets are not carried."""
    out = Mesh(
        np.concatenate([mesh.positions for mesh in meshes]),
        np.concatenate(
            [
                mesh.triangles.astype(np.int64) + start
                for mesh, start in zip(meshes, np.cumsum([0] + [len(mesh) for mesh in meshes[:-1]]))
            ]
        ),
    )
    for key in ("normals", "tangents", "uv", "colour", "joints", "weights"):
        if all(getattr(mesh, key) is not None for mesh in meshes):
            setattr(out, key, np.concatenate([getattr(mesh, key) for mesh in meshes]))
    return out


def area(mesh):
    """The area of a mesh's surface."""
    a, b, c = (mesh.positions[mesh.triangles[:, i]].astype(np.float64) for i in range(3))
    return float(np.linalg.norm(np.cross(b - a, c - a), axis=1).sum() * 0.5)


def read_primitive(glb, node_index, primitive, joint_of=None, target_names=None):
    """One primitive of a source file as a `Mesh`, in the file's world.

    `joint_of` maps the names of the node's skin joints to contract joint
    indices (see `skeleton.Skeleton.fold`); without it the mesh comes back
    unskinned. A skinned node's own transform does not move it (glTF), an
    unskinned one's does.
    """
    node = glb.nodes[node_index]
    attributes = primitive["attributes"]
    mesh = Mesh(glb.accessor(attributes["POSITION"]), glb.accessor(primitive["indices"]))
    if "NORMAL" in attributes:
        mesh.normals = glb.accessor(attributes["NORMAL"]).astype(np.float32)
    if "TANGENT" in attributes:
        mesh.tangents = glb.accessor(attributes["TANGENT"]).astype(np.float32)
    if "TEXCOORD_0" in attributes:
        mesh.uv = glb.accessor(attributes["TEXCOORD_0"]).astype(np.float32)
    if "COLOR_0" in attributes:
        colour = glb.accessor(attributes["COLOR_0"]).astype(np.float32)
        if colour.shape[1] == 3:
            colour = np.concatenate([colour, np.ones((len(colour), 1), dtype=np.float32)], axis=1)
        mesh.colour = colour
    if "skin" in node:
        if joint_of is not None:
            names, _ = glb.skin(node)
            column = np.array([joint_of[name] for name in names], dtype=np.int64)
            mesh.joints = column[glb.accessor(attributes["JOINTS_0"]).astype(np.int64)]
            mesh.weights = glb.accessor(attributes["WEIGHTS_0"]).astype(np.float32)
    else:
        world = glb.world(node_index)
        turn = world[:3, :3]
        mesh.positions = (mesh.positions.astype(np.float64) @ turn.T + world[:3, 3]).astype(np.float32)
        # A rotation with a uniform scale at most: directions turn with it.
        turn = turn / np.cbrt(abs(np.linalg.det(turn)))
        if mesh.normals is not None:
            mesh.normals = (mesh.normals.astype(np.float64) @ turn.T).astype(np.float32)
        if mesh.tangents is not None:
            mesh.tangents[:, :3] = (mesh.tangents[:, :3].astype(np.float64) @ turn.T).astype(np.float32)
    for name, target in zip(target_names or [], primitive.get("targets", [])):
        moved = glb.accessor(target["POSITION"]).astype(np.float32)
        turned = (
            glb.accessor(target["NORMAL"]).astype(np.float32)
            if "NORMAL" in target
            else np.zeros_like(moved)
        )
        changed = (np.abs(moved).max(axis=1) > 0.0) | (np.abs(turned).max(axis=1) > 0.0)
        where = np.nonzero(changed)[0].astype(np.uint32)
        mesh.morphs[name] = (where, moved[where], turned[where])
    return mesh


def clip(mesh, point, normal, limit=4):
    """The part of a mesh on the side of a plane its `normal` points to,
    cut exactly along the plane: a triangle that crosses it is cut and the
    new corners take what lies between the old ones. Morph targets are
    not carried."""
    point, normal = np.asarray(point, dtype=np.float64), np.asarray(normal, dtype=np.float64)
    side = (mesh.positions.astype(np.float64) - point) @ normal
    inside = side >= 0.0
    tri = mesh.triangles.astype(np.int64)
    count = inside[tri].sum(axis=1)
    made = {}
    ends, shares = [], []

    def between(a, b):
        """The vertex where the edge from `a` (inside) to `b` crosses."""
        key = (a, b)
        if key not in made:
            made[key] = len(mesh) + len(ends)
            ends.append(key)
            shares.append(side[a] / (side[a] - side[b]))
        return made[key]

    triangles = [tri[count == 3]]
    extra = []
    for corners in tri[(count == 1) | (count == 2)].tolist():
        # Start at the inside corner that follows an outside one.
        start = next(k for k in range(3) if inside[corners[k]] and not inside[corners[k - 1]])
        a, b, c = corners[start], corners[(start + 1) % 3], corners[(start + 2) % 3]
        if inside[b]:
            # a and b inside, c outside: a four-sided piece.
            bc, ca = between(b, c), between(a, c)
            extra += [(a, b, bc), (a, bc, ca)]
        else:
            extra.append((a, between(a, b), between(a, c)))
    if extra:
        triangles.append(np.array(extra, dtype=np.int64))
    triangles = np.concatenate(triangles)
    out = Mesh(mesh.positions, triangles)
    for key in ("normals", "tangents", "uv", "colour", "joints", "weights"):
        setattr(out, key, getattr(mesh, key))
    if ends:
        first, second = np.array(ends, dtype=np.int64).T
        share = np.array(shares)[:, None]

        def blend(values):
            mixed = values[first].astype(np.float64) * (1.0 - share) + values[second].astype(np.float64) * share
            return np.concatenate([values, mixed.astype(values.dtype)])

        out.positions = blend(mesh.positions)
        if mesh.normals is not None:
            out.normals = blend(mesh.normals)
            out.normals /= np.maximum(np.linalg.norm(out.normals, axis=1, keepdims=True), 1e-12)
        if mesh.uv is not None:
            out.uv = blend(mesh.uv)
        if mesh.colour is not None:
            out.colour = blend(mesh.colour)
        if mesh.tangents is not None:
            out.tangents = np.concatenate([mesh.tangents, mesh.tangents[first]])
        if mesh.joints is not None:
            joints = np.concatenate([mesh.joints[first], mesh.joints[second]], axis=1)
            weights = np.concatenate(
                [mesh.weights[first] * (1.0 - share), mesh.weights[second] * share], axis=1
            )
            joints, weights = merge_weights(joints, weights, limit)
            out.joints = np.concatenate([mesh.joints, joints])
            out.weights = np.concatenate([mesh.weights, weights])
    used = np.unique(out.triangles)
    new_row = np.full(len(out.positions), -1, dtype=np.int64)
    new_row[used] = np.arange(len(used))
    return out.take_vertices(used, new_row[out.triangles])


def merge_weights(joints, weights, limit):
    """Adds up the weights a vertex has on one joint more than once, keeps
    the `limit` largest and makes them add up to one."""
    count, width = joints.shape
    order = np.argsort(joints, axis=1, kind="stable")
    joints = np.take_along_axis(joints, order, axis=1)
    weights = np.take_along_axis(weights.astype(np.float64), order, axis=1)
    for slot in range(1, width):
        same = joints[:, slot] == joints[:, slot - 1]
        weights[same, slot] += weights[same, slot - 1]
        weights[same, slot - 1] = 0.0
    order = np.argsort(-weights, axis=1, kind="stable")[:, :limit]
    joints = np.take_along_axis(joints, order, axis=1)
    weights = np.take_along_axis(weights, order, axis=1)
    joints[weights <= 0.0] = 0
    total = weights.sum(axis=1, keepdims=True)
    if (total <= 0.0).any():
        raise SystemExit("a vertex has no joint weight")
    weights /= total
    if width < limit:
        pad = ((0, 0), (0, limit - width))
        joints, weights = np.pad(joints, pad), np.pad(weights, pad)
    return joints.astype(np.int64), weights.astype(np.float32)


def ray_hits(mesh, origin, direction):
    """Distances along a ray at which it meets the mesh, nearest first."""
    origin = np.asarray(origin, dtype=np.float64)
    direction = np.asarray(direction, dtype=np.float64)
    a, b, c = (mesh.positions[mesh.triangles[:, i]].astype(np.float64) for i in range(3))
    edge1, edge2 = b - a, c - a
    p = np.cross(direction, edge2)
    det = (edge1 * p).sum(axis=1)
    ok = np.abs(det) > 1e-14
    inverse = np.where(ok, 1.0 / np.where(ok, det, 1.0), 0.0)
    t = origin - a
    u = (t * p).sum(axis=1) * inverse
    q = np.cross(t, edge1)
    v = (q @ direction) * inverse
    distance = (edge2 * q).sum(axis=1) * inverse
    hit = ok & (u >= 0.0) & (v >= 0.0) & (u + v <= 1.0) & (distance > 0.0)
    return np.sort(distance[hit])
