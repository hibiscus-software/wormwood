#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes `contract_pose.json`: how the contract skeleton rests and stands.

    python tools/character_import/extract_contract_pose.py [body.near.glb]

Every character body rests in the same A-pose: the same local rotation on
each of the 101 contract joints (`tools/metahuman/blender/contract.py`),
whatever its proportions. That is what lets one clip set play on every
body. An imported character is put into that pose, so the pose is kept
here as data, read once from a body the MetaHuman pipeline made
(`pilot_female` unless another body file is named), with its parents and
the `stand` clip's rotations. Run again only if the contract changes.
"""

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools", "retarget_animation"))
sys.path.insert(0, os.path.join(ROOT, "tools", "metahuman", "blender"))

import contract  # noqa: E402
import gltf_io  # noqa: E402

DEFAULT_BODY = "assets/models/character/pilot_female/body.near.glb"
STAND = "stand"


def main():
    relative = sys.argv[1] if len(sys.argv) > 1 else DEFAULT_BODY
    glb = gltf_io.Glb(os.path.join(ROOT, relative))
    skeleton = gltf_io.Skeleton(glb, contract.JOINTS)
    rotations, _, _ = gltf_io.read_clip(glb, skeleton, STAND, 30)
    joints = {}
    for name in contract.JOINTS:
        index = skeleton.index[name]
        parent = skeleton.parents[index]
        joints[name] = {
            "parent": skeleton.names[parent] if parent >= 0 else None,
            "rotation": [round(float(v), 7) for v in skeleton.rest_rotation[index]],
            "stand": [round(float(v), 7) for v in rotations[0, index]],
        }
    document = {
        "note": "Written by tools/character_import/extract_contract_pose.py. Do not edit.",
        "source": relative.replace("\\", "/"),
        "joints": joints,
    }
    path = os.path.join(HERE, "contract_pose.json")
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        json.dump(document, handle, indent=1)
        handle.write("\n")
    print(f"{len(joints)} joints -> {path}")


if __name__ == "__main__":
    main()
