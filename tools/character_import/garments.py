# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""The clothes a character comes with, as worn items of the engine.

A garment of the source is one node of several materials, skinned to the
52 joints of the look file, far heavier than the engine's budget. What is
made of it:

- its shape: the cloth itself (`shell` materials), reduced. Pieces of
  cloth that only lie on other cloth (patches, flaps, hems folded back),
  and everything that is not cloth (thread, buttons, laces), are not
  shape any more: they are baked into the maps (`bake.py`);
- a texture layout of its own, one atlas (`bake.unwrap`), and the three
  maps baked for it;
- its weights on the contract's joints (`contract_weights`);
- two further levels of detail, reduced from the first.

The first level's shape and the maps take minutes to make and depend only
on the source and on this tool, so they are kept in
`assets/source/characters/<name>/cache/` and made again when either
changes.

Runs inside Blender (bpy).
"""

import hashlib
import json
import os

import numpy as np

import bake
import mesh as meshes
import parts
import reduce
import skeleton as skeletons
import textures

HERE = os.path.dirname(os.path.abspath(__file__))
# A piece of cloth lies on other cloth when it has that cloth this close
# nearly everywhere: all but this share of its area, or all but this much
# of it. One that bridges a gap in it (the fly over the trousers'
# opening) does not, and stays.
ON_REACH_M = 0.010
OFF_SHARE = 0.05
OFF_AREA_M2 = 4.0e-4
# The fewest triangles a piece of cloth is reduced to.
FEWEST = 16
# How far outside the reduced cloth the bake looks for the source (buttons
# and belt loops stand a few millimetres proud of it), and how far in.
BAKE_OUT_M = 0.012
BAKE_REACH_M = 0.030
BAKE_SAMPLES = 8
# The gap between the pieces of the atlas, as a share of it.
ATLAS_MARGIN = 0.003
MAPS = ("BaseColor", "Normal", "ORM")


def read(worn, node_name, leave_out):
    """(the node's joint names, [(source material, Mesh), ...]): the
    primitives of a garment, weighted to its own joints by their number."""
    index, node, mesh = worn.mesh_node(node_name)
    names, _ = worn.skin(node)
    joint_of = {name: number for number, name in enumerate(names)}
    found = []
    for primitive in mesh["primitives"]:
        material = worn.doc["materials"][primitive["material"]]
        if material.get("name") in leave_out:
            continue
        part = meshes.read_primitive(worn, index, primitive, joint_of)
        part.tangents = None
        # Primitives may share one vertex buffer: keep what this one uses.
        found.append((material, part.faces(np.ones(part.triangle_count, dtype=bool))))
    return names, found


class Refit:
    """Carries the clothes from the skeleton they were fitted on to the
    character's own.

    The source that wears the clothes is not quite the character: its
    joints stand elsewhere (the spine bends differently and carries the
    arms about a centimetre further forward; no joint is turned), and the
    skin under the clothes is pressed in to fit them (the belly by three
    centimetres). The clothes are right as they are for a body in that
    posture, so they are moved as that skeleton would move them into this
    one: each vertex by the shifts of its joints, at its weights. Their
    shape is kept. The skin they press in is not drawn while they are
    worn (`cover.py`).
    """

    def __init__(self, worn, look, node, garment_node):
        _, theirs, _ = worn.mesh_node(garment_node)
        _, ours, _ = look.mesh_node(node)
        names, inverse = worn.skin(theirs)
        look_names, look_inverse = look.skin(ours)
        self.names = names
        self.shift = np.zeros((len(names), 3))
        for number, name in enumerate(names):
            if name not in look_names:
                raise SystemExit(f"{worn.path}: joint {name} is not in {look.path}")
            there = np.linalg.inv(inverse[number])
            here = np.linalg.inv(look_inverse[look_names.index(name)])
            between = (np.trace(there[:3, :3].T @ here[:3, :3]) - 1.0) * 0.5
            turned = float(np.degrees(np.arccos(np.clip(between, -1.0, 1.0))))
            if turned > 0.5:
                raise SystemExit(f"{worn.path}: joint {name} is turned {turned:.1f} degrees against {look.path}")
            self.shift[number] = here[:3, 3] - there[:3, 3]
        self.far = float(np.linalg.norm(self.shift, axis=1).max())

    def carry(self, part):
        moved = (self.shift[part.joints] * part.weights[:, :, None]).sum(axis=1)
        part.positions = (part.positions.astype(np.float64) + moved).astype(np.float32)


def _bare(piece, surfaces):
    """The area of a piece that has no cloth of the `surfaces`,
    [(Surface, its triangles' neighbours), ...], close by. A vertex whose
    nearest cloth is the open edge of a piece hangs over a gap in it and
    has none."""
    backed = np.zeros(len(piece), dtype=bool)
    for surface, around in surfaces:
        face, share, far = surface.nearest(piece.positions)
        on_edge = np.zeros(len(piece), dtype=bool)
        for edge in range(3):
            # The edge from corner `edge` to the next lies opposite the
            # third corner.
            on_edge |= (share[:, (edge + 2) % 3] < 1e-4) & (around[face, edge] < 0)
        backed |= (far < ON_REACH_M) & ~on_edge
    bare = (~backed)[piece.triangles].sum(axis=1) >= 2
    return meshes.area(piece.faces(bare)) if bare.any() else 0.0


def cloth(primitives, shell):
    """The pieces of cloth that are the garment's shape, largest first:
    [(area, Mesh), ...], and how many pieces only lie on others."""
    pieces = []
    for material, part in primitives:
        if material.get("name") not in shell:
            continue
        label = reduce.islands(part)
        for number in range(int(label.max()) + 1):
            piece = part.faces(label == number)
            pieces.append((meshes.area(piece), piece))
    pieces.sort(key=lambda found: -found[0])
    kept, surfaces, lying = [], [], 0
    for size, piece in pieces:
        if surfaces:
            bare = _bare(piece, surfaces)
            if bare <= OFF_AREA_M2 or bare <= size * OFF_SHARE:
                lying += 1
                continue
        kept.append((size, piece))
        surfaces.append((reduce.Surface(piece), parts.neighbours(piece)))
    return kept, lying


def reduced(kept, triangles):
    """The cloth at about `triangles` triangles: a Mesh with the source's
    normals and weights (up to eight a vertex) and no texture layout
    yet."""
    whole = sum(size for size, _ in kept)
    share = [max(FEWEST, round(triangles * size / whole)) for size, _ in kept]
    # What the smallest pieces take over their share, the largest gives up.
    share[0] -= sum(share) - triangles
    made = []
    for (_, piece), wanted in zip(kept, share):
        points, tri = reduce.shape(piece, wanted)
        part = meshes.Mesh(points, tri)
        reduce.Surface(piece).carry(part, limit=8)
        part.colour = None
        made.append(part)
    return meshes.join(made)


def groups(skeleton, names):
    """Per joint of the source, the contract joints that stand for it: the
    one at its place first, then those the contract has below that one and
    the source has not (twist joints, the spine's and neck's extra
    segments, the hand's and foot's small bones)."""
    place = {target: source for source, target in skeletons.MIXAMO.items()}
    found = {name: [] for name in names}
    for index, joint in enumerate(skeleton.names):
        at = index
        while skeleton.names[at] not in place:
            at = skeleton.parents[at]
            if at < 0:
                raise SystemExit(f"contract joint {joint} hangs on no joint of the source")
        source = place[skeleton.names[at]]
        if source not in found:
            raise SystemExit(f"the garment's skin has no joint {source}")
        if at == index:
            found[source].insert(0, index)
        else:
            found[source].append(index)
    return found


def contract_weights(mesh, names, skeleton, body):
    """Moves a mesh's weights from the source's joints to the contract's.

    A source joint's weight goes to the contract joints that stand for it
    (`groups`), shared out among them the way the body's skin shares it at
    the nearest point of the skin those joints move. So a sleeve twists
    along the forearm as the arm inside it does, and the cloth of the left
    leg never takes weights from the right one, however close they hang.
    """
    count = len(mesh)
    total = np.zeros((count, len(skeleton.names)))
    dense = np.zeros((len(body), len(skeleton.names)))
    np.add.at(dense, (np.arange(len(body))[:, None], body.joints), body.weights)
    stand = groups(skeleton, names)
    for number, joints in enumerate(stand[name] for name in names):
        share = np.where(mesh.joints == number, mesh.weights, 0.0).sum(axis=1)
        rows = np.nonzero(share > 0.0)[0]
        if not len(rows):
            continue
        if not joints:
            raise SystemExit(f"no contract joint stands for {names[number]}")
        joints = np.array(joints)
        inside = dense[:, joints].sum(axis=1)
        faces = (inside[body.triangles] > 0.05).all(axis=1)
        if len(joints) == 1 or not faces.any():
            total[rows, joints[0]] += share[rows]
            continue
        used = np.unique(body.triangles[faces])
        skin = body.faces(faces)
        face, at, _ = reduce.Surface(skin).nearest(mesh.positions[rows])
        value = (dense[used][:, joints][skin.triangles[face]] * at[:, :, None]).sum(axis=1)
        value /= np.maximum(value.sum(axis=1, keepdims=True), 1e-12)
        total[rows[:, None], joints[None, :]] += value * share[rows][:, None]
    order = np.argsort(-total, axis=1, kind="stable")[:, :4]
    mesh.joints, mesh.weights = meshes.merge_weights(order, np.take_along_axis(total, order, axis=1), 4)


def _key(entry, worn, look):
    """What a garment's cached shape and maps were made from."""
    mark = hashlib.sha256()
    mark.update(json.dumps(entry, sort_keys=True).encode())
    for source in (worn, look):
        mark.update(f"{os.path.basename(source.path)} {os.path.getsize(source.path)}".encode())
    for file in ("bake.py", "garments.py", "reduce.py", "mesh.py", "textures.py"):
        with open(os.path.join(HERE, file), "rb") as handle:
            mark.update(handle.read().replace(b"\r\n", b"\n"))
    return mark.hexdigest()


def first_level(entry, worn, look, body_node, texture_dir, cache_dir, log):
    """The first level of detail of a garment with the source's weights,
    and what was found making it. Writes its maps."""
    stem = entry["file"]
    key = _key(entry, worn, look)
    cache = os.path.join(cache_dir, f"{stem}.npz")
    maps = [os.path.join(texture_dir, f"{stem}_{name}.png") for name in MAPS]
    if os.path.isfile(cache) and all(os.path.isfile(path) for path in maps):
        kept = np.load(cache, allow_pickle=False)
        if str(kept["key"]) == key:
            low = meshes.Mesh(kept["positions"], kept["triangles"])
            for name in ("normals", "uv", "tangents", "joints", "weights"):
                setattr(low, name, kept[name])
            log(f"  {stem}: shape and maps as made before ({cache})")
            return low, list(kept["names"]), json.loads(str(kept["found"]))

    names, primitives = read(worn, entry["node"], entry.get("leave_out", []))
    refit = Refit(worn, look, body_node, entry["node"])
    for _, part in primitives:
        refit.carry(part)
    kept_cloth, lying = cloth(primitives, entry["shell"])
    found = {
        "joints_moved_mm": round(refit.far * 1000, 1),
        "source_triangles": int(sum(part.triangle_count for _, part in primitives)),
        "source_materials": len(primitives),
        "cloth_pieces_kept": len(kept_cloth),
        "cloth_pieces_baked": lying,
    }
    log(
        f"  {stem}: {found['source_triangles']} triangles in {len(primitives)} materials; "
        f"{len(kept_cloth)} pieces of cloth are its shape, {lying} lie on them"
    )
    low = bake.unwrap(reduced(kept_cloth, entry["levels"][0]), ATLAS_MARGIN)
    low = bake.with_tangents(low)
    sources = bake.Sources(worn)
    baked, covered = bake.bake(
        low,
        [(part, material) for material, part in primitives],
        sources,
        entry["map_size"],
        BAKE_OUT_M,
        BAKE_REACH_M,
        BAKE_SAMPLES,
        log,
    )
    sources.close()
    found["atlas_used"] = round(covered, 3)
    for name, path in zip(MAPS, maps):
        textures.save(baked[name], entry["map_size"], entry["map_size"], path)
    os.makedirs(cache_dir, exist_ok=True)
    np.savez(
        cache,
        key=key,
        names=np.array(names),
        found=json.dumps(found),
        positions=low.positions,
        triangles=low.triangles,
        normals=low.normals,
        uv=low.uv,
        tangents=low.tangents,
        joints=low.joints,
        weights=low.weights,
    )
    return low, names, found


def build(spec, worn, look, skeleton, body, texture_dir, cache_dir, report, log):
    """Every garment of the character: key -> {"entry", "levels": three
    Meshes, "material": what `write` reads}."""
    made = {}
    report["garments"] = {}
    for key, entry in spec.get("garments", {}).items():
        low, names, found = first_level(entry, worn, look, spec["body"], texture_dir, cache_dir, log)
        contract_weights(low, names, skeleton, body)
        surface = reduce.Surface(low)
        levels = [low] + [reduce.decimate(low, triangles, surface) for triangles in entry["levels"][1:]]
        found["triangles"] = [level.triangle_count for level in levels]
        found["map_size"] = entry["map_size"]
        report["garments"][key] = found
        log(f"  {key}: " + " / ".join(str(count) for count in found["triangles"]) + " triangles")
        stem = entry["file"]
        made[key] = {
            "entry": entry,
            "levels": levels,
            "material": {
                # The packed map says how rough and how metallic.
                "roughness": 1.0,
                "metallic": 1.0,
                "double_sided": True,
                "maps": {
                    "base_color": f"{stem}_BaseColor",
                    "normal": f"{stem}_Normal",
                    "orm": f"{stem}_ORM",
                },
            },
        }
    return made
