# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""How the pilot's 52 joints go to the contract skeleton.

The shape is that of `tools/retarget_animation/clipset.py`, which is what
the stage 11 retargeter reads its maps from. The pilot's joints carry
Mixamo's names; `tools/character_import/skeleton.py` says which contract
joint is at the place of each, and the importer renames them on reading,
so here both sides are contract names.

The pilot rests in the contract's pose (every mapped joint's rest
orientation is the contract's), on a body whose joints sit up to 17 mm
from the game body's (decision 0035), so the line-up by direction is a
fraction of a degree everywhere.
"""

_SIDES = ("l", "r")
_FINGERS = ("thumb", "index", "middle", "ring", "pinky")


def _sided(*names):
    return {f"{name}_{side}": f"{name}_{side}" for name in names for side in _SIDES}


# Target joint: source joint (renamed to the contract's on reading).
DIRECT = {
    "pelvis": "pelvis",
    "spine_01": "spine_01",
    "spine_03": "spine_03",
    "spine_05": "spine_05",
    "neck_01": "neck_01",
    "head": "head",
    **_sided("clavicle", "upperarm", "lowerarm", "hand", "thigh", "calf", "foot", "ball"),
    # Finger joints 1 to 3 are the contract's `_01` to `_03`; its
    # metacarpals have no joint in the pilot and stay at rest.
    **_sided(*(f"{finger}_{n:02}" for finger in _FINGERS for n in (1, 2, 3))),
}

# The pilot has three spine joints and one neck joint where the contract
# has five and two. A joint between two of the pilot's turns with the one
# below it, not half way to the next: the spine is then made of the same
# stiff pieces as the pilot's, and the shoulders, head and hands keep the
# places the pilot gave them.
BETWEEN = {
    "spine_02": ("spine_01", "spine_01", 0.0),
    "spine_04": ("spine_03", "spine_03", 0.0),
    "neck_02": ("neck_01", "neck_01", 0.0),
}

# The joint each joint points at (see `clipset.AIMS`).
AIMS = {}
for _side in _SIDES:
    for _joint, _child in (
        ("clavicle", "upperarm"),
        ("upperarm", "lowerarm"),
        ("lowerarm", "hand"),
        ("thigh", "calf"),
        ("calf", "foot"),
        ("foot", "ball"),
    ):
        AIMS[f"{_joint}_{_side}"] = f"{_child}_{_side}"
    for _finger in _FINGERS:
        AIMS[f"{_finger}_01_{_side}"] = f"{_finger}_02_{_side}"
        AIMS[f"{_finger}_02_{_side}"] = f"{_finger}_03_{_side}"

AIM_LIKE = {
    f"{finger}_03_{side}": f"{finger}_02_{side}" for finger in _FINGERS for side in _SIDES
}

TWIST_UNDO = [f"{limb}_{side}" for limb in ("upperarm", "thigh") for side in _SIDES]
TWIST_SHARE = [
    (f"{limb}_{side}", f"{end}_{side}")
    for limb, end in (("lowerarm", "hand"), ("calf", "foot"))
    for side in _SIDES
]

# The pilot's highest spine joint, under its contract name.
SOURCE_TOP = "spine_05"

# As `clipset.CONTACT_RADIUS`: the body is the same size.
CONTACT_RADIUS = {
    "calf": 0.055,
    "pelvis": 0.11,
    "spine_top": 0.12,
    "hand": 0.025,
    "lowerarm": 0.045,
    "head": 0.10,
}

# The pilot's takes, in its order, and how the game plays each:
# (name, loops, layer, the hold it is played over, sighted).
# `Upper`: on the spine, arms and head over whatever the legs are doing.
# `Full`: the whole body. A handling take starts and ends in its hold.
CLIPS = (
    ("Ready", True, "Upper", None, False),
    ("Sight", True, "Upper", None, True),
    ("SightShot", False, "Upper", "Sight", True),
    ("CrouchSight", True, "Upper", None, True),
    ("ProneSight", True, "Full", None, True),
    ("MagOut", False, "Upper", "Ready", False),
    ("MagIn", False, "Upper", "Ready", False),
    ("Cycle", False, "Upper", "Ready", False),
    ("SafeOff", False, "Upper", "Ready", False),
)

# The pilot's rifle nodes that move, and the node of the game's BRN-180
# that each drives: (pilot node, the game part's item, its node). The
# lower's six control nodes carry the archive's names in both (`root_00`,
# `mag.release_010`, `hammer_03`, `bolt.release_013`, `trigger_02`,
# `selector_011`); the pilot's `Action` carries the bolt group and the
# charging handle, which are two nodes of the game's upper.
RIFLE = "WPN_AR_BRN180"
PARTS = (
    ("BCG", "MOD_UPPER_BRN180_GEN3", "BCG"),
    ("Charging_handle", "MOD_UPPER_BRN180_GEN3", "Charging_handle"),
    ("PMAG_Travel", "MAG_MAGPUL_PMAG_30_AR_M4_GEN_M3_BLK", "PMAG_Travel"),
    ("Front_Leaf", "MOD_SIGHT_MAGPUL_MBUS_PRO_FRONT", "Front_Leaf"),
    ("Rear_Leaf", "MOD_SIGHT_MAGPUL_MBUS_PRO_LR_REAR", "Rear_Leaf"),
    ("mag.release_010", RIFLE, "mag.release_010"),
    ("hammer_03", RIFLE, "hammer_03"),
    ("bolt.release_013", RIFLE, "bolt.release_013"),
    ("trigger_02", RIFLE, "trigger_02"),
    ("selector_011", RIFLE, "selector_011"),
)

# How the rifle is set in every take: states of the game's parts
# (`assets/data/items/weapons.ron`) that are not at rest. They are states,
# not motion, so no take has a track for them: (item, state, value). The
# stock is unfolded and at its shortest, which is how the parts rest.
STATES = (
    ("MOD_SIGHT_MAGPUL_MBUS_PRO_FRONT", "leaf", "Raised"),
    ("MOD_SIGHT_MAGPUL_MBUS_PRO_LR_REAR", "leaf", "Raised"),
)
