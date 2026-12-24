# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""The contract skeleton of an imported character.

The fit reference brings the joints under Unreal's names (342 of them: the
animation skeleton and the corrective, twist and bulge helpers only
Unreal's rig drives) and rests with the arms straight out. The look file,
the clothes and the engine's other bodies all rest in the contract's
A-pose. So the skeleton made here has

- the 101 joints of the contract, `pelvis` at the top (`root` is dropped),
- the fit reference's joint offsets, which are this character's
  proportions,
- the contract's rest rotations (`contract_pose.json`), which put those
  joints into the A-pose,
- `eye_l` and `eye_r` under `head`, at the middle of each eye.

A helper joint's weight goes to the nearest contract joint above it. A
helper that nothing drives moves with that joint anyway, so this changes
nothing about how the skin deforms; it only makes the helpers unnecessary.
"""

import json
import os

import numpy as np

import glb as gltf

HERE = os.path.dirname(os.path.abspath(__file__))
EYES = ("eye_l", "eye_r")

# Joints of the look file and the clothes (52, Mixamo's names) and the
# contract joint at the same place.
_MIXAMO = {
    "Hips": "pelvis",
    "Spine": "spine_01",
    "Spine1": "spine_03",
    "Spine2": "spine_05",
    "Neck": "neck_01",
    "Head": "head",
}
for _side, _name in (("l", "Left"), ("r", "Right")):
    _MIXAMO.update(
        {
            f"{_name}Shoulder": f"clavicle_{_side}",
            f"{_name}Arm": f"upperarm_{_side}",
            f"{_name}ForeArm": f"lowerarm_{_side}",
            f"{_name}Hand": f"hand_{_side}",
            f"{_name}UpLeg": f"thigh_{_side}",
            f"{_name}Leg": f"calf_{_side}",
            f"{_name}Foot": f"foot_{_side}",
            f"{_name}ToeBase": f"ball_{_side}",
        }
    )
    for _finger in ("Thumb", "Index", "Middle", "Ring", "Pinky"):
        for _segment in (1, 2, 3):
            _MIXAMO[f"{_name}Hand{_finger}{_segment}"] = f"{_finger.lower()}_0{_segment}_{_side}"
MIXAMO = {f"mixamorig:{source}": target for source, target in _MIXAMO.items()}


def contract_pose():
    with open(os.path.join(HERE, "contract_pose.json"), encoding="utf-8") as handle:
        return json.load(handle)["joints"]


class Skeleton:
    """The 101 joints at rest: names, parents, local and world transforms."""

    def __init__(self, names, parents, rotations, translations):
        self.names = list(names)
        self.index = {name: i for i, name in enumerate(self.names)}
        self.parents = list(parents)
        self.rotations = np.asarray(rotations, dtype=np.float64)
        self.translations = np.asarray(translations, dtype=np.float64)
        self.world = self.pose(self.rotations)
        self.inverse_bind = np.linalg.inv(self.world)

    def pose(self, rotations, pelvis=None):
        """World matrices for local rotations (and a place for the pelvis)."""
        out = np.zeros((len(self.names), 4, 4))
        for i, parent in enumerate(self.parents):
            translation = self.translations[i] if pelvis is None or parent >= 0 else pelvis
            local = gltf.compose(translation, rotations[i])
            out[i] = local if parent < 0 else out[parent] @ local
        return out

    def position(self, name):
        return self.world[self.index[name]][:3, 3]

    def skin(self, mesh, world):
        """The mesh's points with the joints at `world` (linear blend)."""
        moves = world @ self.inverse_bind
        points = np.concatenate(
            [mesh.positions.astype(np.float64), np.ones((len(mesh), 1))], axis=1
        )
        out = np.zeros((len(mesh), 3))
        for slot in range(mesh.joints.shape[1]):
            moved = np.einsum("nij,nj->ni", moves[mesh.joints[:, slot]], points)
            out += mesh.weights[:, slot : slot + 1].astype(np.float64) * moved[:, :3]
        return out


def _folded(fit, wanted):
    """Per contract joint of the fit reference: its parent among them and
    its offset from that parent, the nodes between folded in."""
    keep = {fit.by_name[name] for name in wanted}
    parents, offsets, turns = {}, {}, {}
    for name in wanted:
        at = fit.by_name[name]
        local = fit.local(at)
        parent = None
        while at in fit.parent:
            at = fit.parent[at]
            if at in keep:
                parent = fit.nodes[at]["name"]
                break
            local = fit.local(at) @ local
        parents[name] = parent
        offsets[name] = local[:3, 3]
        turns[name] = gltf.matrix_quaternion(local)
    return parents, offsets, turns


def angle_between(a, b):
    """Degrees between two rotations given as quaternions."""
    return float(2.0 * np.degrees(np.arccos(min(1.0, abs(float(np.dot(a, b)))))))


def build(joint_names, fit, eye_centres, pelvis_at):
    """The skeleton, and what was found on the way.

    `eye_centres` are the middles of the two eye meshes and `pelvis_at`
    the place of the pelvis, both in the look file's pose.
    """
    pose = contract_pose()
    body = [name for name in joint_names if name not in EYES]
    missing = [name for name in body if name not in fit.by_name]
    if missing:
        raise SystemExit(f"{fit.path}: no joint {', '.join(missing)}")
    parents, offsets, turns = _folded(fit, body)
    for name in body:
        if parents[name] != pose[name]["parent"]:
            raise SystemExit(
                f"{name} hangs from {parents[name]} in the fit reference and from "
                f"{pose[name]['parent']} in the contract"
            )
    # How the source rests against the contract, joint by joint: this is
    # what the handoff asks to be reported, and why the pose is replaced.
    differs = sorted(
        ((angle_between(turns[name], pose[name]["rotation"]), name) for name in body if parents[name]),
        reverse=True,
    )

    index = {name: i for i, name in enumerate(joint_names)}
    rotations = np.array([pose[name]["rotation"] for name in joint_names])
    translations = np.zeros((len(joint_names), 3))
    parent_index = []
    for name in joint_names:
        parent = pose[name]["parent"]
        parent_index.append(index[parent] if parent else -1)
        if name not in EYES:
            translations[index[name]] = offsets[name]
    translations[index["pelvis"]] = pelvis_at
    skeleton = Skeleton(joint_names, parent_index, rotations, translations)
    head = np.linalg.inv(skeleton.world[index["head"]])
    for name, centre in zip(EYES, eye_centres):
        translations[index[name]] = (head @ np.append(centre, 1.0))[:3]
    skeleton = Skeleton(joint_names, parent_index, rotations, translations)
    report = {
        "source_joints": len(fit.doc["skins"][0]["joints"]),
        "rest_rotation_differs_deg": [(round(angle, 2), name) for angle, name in differs],
    }
    return skeleton, report


def fold(skeleton, fit):
    """Every joint name of the fit reference -> contract joint index: the
    joint itself, or the nearest contract joint above it."""
    out = {}
    for node in fit.doc["skins"][0]["joints"]:
        at = node
        while fit.nodes[at].get("name") not in skeleton.index:
            if at not in fit.parent:
                at = None
                break
            at = fit.parent[at]
        out[fit.nodes[node].get("name")] = (
            skeleton.index[fit.nodes[at]["name"]] if at is not None else skeleton.index["pelvis"]
        )
    return out


def check_against_look(skeleton, look_names, look_inverse_bind, limit_m=0.001):
    """How far each contract joint lies from the look file's joint at the
    same place: the proof that the pose made here is the look file's."""
    worst = (0.0, None)
    for name, inverse in zip(look_names, look_inverse_bind):
        target = MIXAMO.get(name)
        if target is None:
            raise SystemExit(f"the look file's joint {name} has no contract joint")
        at = np.linalg.inv(inverse)[:3, 3]
        distance = float(np.linalg.norm(at - skeleton.position(target)))
        if distance > worst[0]:
            worst = (distance, target)
    if worst[0] > limit_m:
        raise SystemExit(
            f"the skeleton does not lie in the look file's pose: {worst[1]} is "
            f"{worst[0] * 1000:.1f} mm from its joint there"
        )
    return worst
