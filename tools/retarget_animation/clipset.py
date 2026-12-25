# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Which source clips make the character's clip set, and how joints map.

Sources: Quaternius, Universal Animation Library 1 and 2 (CC0), under
`assets/source/animations/quaternius/` (`fetch.py` gets them). Each library
is two files: clips in place, and the same clips with their travel on the
`root` joint (`_RM`), read here only to measure how far a clip travels.
"""

SOURCE_DIR = "assets/source/animations/quaternius"
SOURCES = {
    "ual1": ("UAL1.glb", "UAL1_RM.glb"),
    "ual2": ("UAL2.glb", "UAL2_RM.glb"),
}

# Eight directions, counter-clockwise seen from above, starting forward:
# our suffix and the source's (UAL1 jog and crouch; UAL2 walk).
_DIRECTIONS = ("f", "fl", "l", "bl", "b", "br", "r", "fr")
_UAL1 = ("Fwd", "Fwd_L", "Left", "Bwd_L", "Bwd", "Bwd_R", "Right", "Fwd_R")
_UAL2 = ("Fwd", "Fwd_L", "L", "Bwd_L", "Bwd", "Bwd_R", "R", "Fwd_R")

# name: (library, source clip, loops[, "mirror"])
CLIPS = {
    "idle": ("ual1", "Idle_Loop", True),
    "sprint": ("ual1", "Sprint_Loop", True),
    "turn_l": ("ual1", "Turn90_L", False),
    "turn_r": ("ual1", "Turn90_R", False),
    "crouch_idle": ("ual1", "Crouch_Idle_Loop", True),
    "prone_idle": ("ual1", "Crawl_Idle_Loop", True),
    "crawl_f": ("ual1", "Crawl_Fwd_Loop", True),
    "crawl_b": ("ual1", "Crawl_Bwd_Loop", True),
    "crawl_l": ("ual1", "Crawl_Left_Loop", True),
    "crawl_r": ("ual1", "Crawl_Right_Loop", True),
    "stand_to_prone": ("ual1", "Crawl_Enter", False),
    "prone_to_stand": ("ual1", "Crawl_Exit", False),
    "jump_start": ("ual1", "Jump_Start", False),
    "air": ("ual1", "Jump_Loop", True),
    "land": ("ual1", "Jump_Land", False),
    # Seated in a vehicle (handoff V4): a placeholder until the vehicle
    # animation handoff makes its own.
    "sit_idle": ("ual1", "Sitting_Idle_Loop", True),
}
for _ours, _one, _two in zip(_DIRECTIONS, _UAL1, _UAL2):
    CLIPS[f"walk_{_ours}"] = ("ual2", f"Walk_{_two}_Loop", True)
    CLIPS[f"jog_{_ours}"] = ("ual1", f"Jog_{_one}_Loop", True)
    CLIPS[f"crouch_walk_{_ours}"] = ("ual1", f"Crouch_{_one}_Loop", True)

# The source's Crouch_Bwd_R_Loop is broken (it does not loop and hardly
# travels): the clip is the mirror of the one to the back and left.
CLIPS["crouch_walk_br"] = ("ual1", "Crouch_Bwd_L_Loop", True, "mirror")

# Strides whose speed is taken as the source states it, not from the feet
# (prone: the body is dragged, the feet are not what holds the ground).
FEET_AS_STATED = ("crawl_f", "crawl_b", "crawl_l", "crawl_r")

# What comes down in a crawl, and the source joint that says when: the
# hands and the knees (the knee is where the calf starts).
CRAWL_CONTACTS = (
    ("left_hand", "hand_l"),
    ("right_hand", "hand_r"),
    ("left_knee", "calf_l"),
    ("right_knee", "calf_r"),
)
# Clips made here from the ones above (see `derive` in retarget.py).
DERIVED = ("crouch_to_prone", "prone_to_crouch", "land_heavy", "land_bend")

# Clips that others are made from and that the game does not play: they are
# left out of the clip file.
WORKING = ("land", "land_heavy")

# Where the heavy landing's feet are down, seconds into it: the knee bend
# starts there.
LAND_IMPACT_S = 0.16

_SIDES = ("l", "r")


def _sided(*names):
    return {f"{name}_{side}": f"{name}_{side}" for name in names for side in _SIDES}


# Target joint: source joint. The names are Unreal's on both sides.
DIRECT = {
    "pelvis": "pelvis",
    "neck_01": "neck_01",
    "head": "Head",
    **_sided("clavicle", "upperarm", "lowerarm", "hand", "thigh", "calf", "foot", "ball"),
    **_sided(
        *(
            f"{finger}_{segment}"
            for finger in ("thumb", "index", "middle", "ring", "pinky")
            for segment in ("01", "02", "03")
        )
    ),
}

# Target joints between two source joints: (first, second, share of the
# second). The source has three spine joints and one neck joint; ours has
# five and two.
BETWEEN = {
    "spine_01": ("spine_01", "spine_01", 0.0),
    "spine_02": ("spine_01", "spine_02", 0.5),
    "spine_03": ("spine_02", "spine_02", 0.0),
    "spine_04": ("spine_02", "spine_03", 0.5),
    "spine_05": ("spine_03", "spine_03", 0.0),
    "neck_02": ("neck_01", "Head", 0.5),
}

# The joint each joint points at. The two rigs rest in different poses (the
# source in a T, ours in an A), so each of these is lined up by direction
# before its motion is carried over.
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
    for _finger in ("thumb", "index", "middle", "ring", "pinky"):
        AIMS[f"{_finger}_01_{_side}"] = f"{_finger}_02_{_side}"
        AIMS[f"{_finger}_02_{_side}"] = f"{_finger}_03_{_side}"

# Joints that take the line-up of another (they have nothing to point at).
AIM_LIKE = {
    f"{finger}_03_{side}": f"{finger}_02_{side}"
    for finger in ("thumb", "index", "middle", "ring", "pinky")
    for side in _SIDES
}

# Limbs with twist joints: (limb, the joint whose twist they share out).
# Upper arm and thigh joints undo the limb's own twist towards its root;
# forearm and calf joints take a share of the hand's or foot's.
TWIST_UNDO = [f"{limb}_{side}" for limb in ("upperarm", "thigh") for side in _SIDES]
TWIST_SHARE = [
    (f"{limb}_{side}", f"{end}_{side}")
    for limb, end in (("lowerarm", "hand"), ("calf", "foot"))
    for side in _SIDES
]

# What may touch the ground, and how far its joint is from the skin there,
# metres on the reference body. Feet and balls use their rest heights
# instead (they stand on the ground at rest).
CONTACT_RADIUS = {
    "calf": 0.055,
    "pelvis": 0.11,
    "spine_top": 0.12,
    "hand": 0.025,
    "lowerarm": 0.045,
    "head": 0.10,
}
