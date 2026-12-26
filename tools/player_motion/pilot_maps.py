# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""How the rifle set's 52 joints go to the contract skeleton, and what
the game makes of its takes (handoffs 11c and 12c).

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

# The takes of the R2 set (handoff 12c) and how the game plays each:
# (name, loops, layer, the hold it is played over, sighted, the hold it
# starts in where that is another).
# `Upper`: on the spine, arms and head over whatever the legs are doing.
# `Full`: the whole body. A hold has no hold of its own and loops. A take
# is played over the hold it ends in; one that puts the rifle away, over
# the hold it starts in. Each hold but the first eight is the same hold
# on a rifle with no foregrip (`_Bare`).
_HOLDS = (
    ("Ready", "Upper", False),
    ("Sight", "Upper", True),
    ("CrouchSight", "Upper", True),
    ("ProneSight", "Full", True),
    ("Patrol", "Upper", False),
    ("SprintHold", "Upper", False),
    ("FoldedHold", "Upper", False),
    ("BoltBackHold", "Upper", False),
)
BARE = "_Bare"
CLIPS = (
    *((name, True, layer, None, sighted, None) for name, layer, sighted in _HOLDS),
    *((name + BARE, True, layer, None, sighted, None) for name, layer, sighted in _HOLDS),
    ("SightShot", False, "Upper", "Sight", True, None),
    ("AimIn", False, "Upper", "Sight", False, "Ready"),
    ("AimOut", False, "Upper", "Ready", False, "Sight"),
    ("PatrolIn", False, "Upper", "Patrol", False, "Ready"),
    ("PatrolOut", False, "Upper", "Ready", False, "Patrol"),
    ("Raise", False, "Upper", "Ready", False, None),
    ("Lower", False, "Upper", "Ready", False, None),
    ("FromBack", False, "Upper", "Ready", False, None),
    ("ToBack", False, "Upper", "Ready", False, None),
    ("MagOut", False, "Upper", "Ready", False, None),
    ("MagIn", False, "Upper", "Ready", False, None),
    ("MagOutDrop", False, "Upper", "Ready", False, None),
    ("Cycle", False, "Upper", "Ready", False, None),
    ("BoltRelease", False, "Upper", "Ready", False, "BoltBackHold"),
    ("SafeOff", False, "Upper", "Ready", False, None),
    ("SafeOff_SemiToAuto", False, "Upper", "Ready", False, None),
    ("SafeOff_AutoToSemi", False, "Upper", "Ready", False, None),
    ("SafeOff_SemiToSafe", False, "Upper", "Ready", False, None),
    ("MagCheck", False, "Upper", "Ready", False, None),
    ("ChamberCheck", False, "Upper", "Ready", False, None),
    ("StockAdjust", False, "Upper", "Ready", False, None),
)

# The set's event names and the names the game has for them (handoffs
# 11c, W3, W4 and W4b): by take, or under None for every take. A name
# that is not here is kept as it is.
EVENTS = {
    None: {"support": "grip"},
    "SightShot": {"press": "fire"},
    "MagIn": {"pickup": "receive"},
    "Cycle": {"hook": "handle", "stop": "rear", "let_go": "bolt_forward"},
    "ChamberCheck": {"hook": "handle", "stop": "rear", "let_go": "bolt_forward"},
    "SafeOff": {"press": "fire_mode"},
    "SafeOff_SemiToAuto": {"press": "fire_mode"},
    "SafeOff_AutoToSemi": {"press": "fire_mode"},
    "SafeOff_SemiToSafe": {"press": "fire_mode"},
}
# Events the set does not have in a take's own list: (take, name, the
# contact of `clips.json` it is at or the event it follows, keys after).
# `look`: the eyes are on the chamber or the magazine. `eject`: the case
# leaves as the bolt comes to its stop; under a shot, a key after it
# fires. `reset` is in `clips.json` only.
MORE_EVENTS = (
    ("ChamberCheck", "look", ("contact", "look"), 0),
    ("MagCheck", "look", ("contact", "look"), 0),
    ("Cycle", "eject", ("event", "stop"), 0),
    ("ChamberCheck", "eject", ("event", "stop"), 0),
    ("SightShot", "eject", ("event", "press"), 1),
    ("SightShot", "reset", ("contact", "reset"), 0),
)
# Where an event's thing comes from or goes to.
EVENT_SOCKETS = {"retain": "Socket_MagPouch", "pickup": "Socket_MagPouch"}

# What a hand is on, by the codes of `clips.json`: (hand, the name the
# game's data has for it, the node of the set it moves with).
RIFLE = "WPN_AR_BRN180"
FOREGRIP = "MOD_FGRIP_BCM_MOD_3_MLOK_BLK"
HANDGUARD = "MOD_HGUARD_BRN180_MED"
TARGETS = {
    "fg": (FOREGRIP, RIFLE),
    "hg": (HANDGUARD, RIFLE),
    "hgs": (HANDGUARD, RIFLE),
    "mag": ("PMAG", "PMAG"),
    "ch": ("Charging_handle", "Action"),
    "bc": ("Bolt_Release", RIFLE),
    "hinge": ("Stock_Hinge", RIFLE),
    "lever": ("Length_Lever", RIFLE),
}
# The right hand's grip, and the controls a finger of it works: (the
# set's node, the name of the contact).
GRIP = "MOE"
CONTROLS = (
    ("mag.release_010", "Mag_Release"),
    ("trigger_02", "Trigger"),
    ("selector_011", "Selector"),
)
# A hand within this of where it was at a contact is still on it, metres.
ON_PART = 0.006

# The finger poses the set has a key for: (name, take, key, hand, how far
# the selector and the trigger are moved in it). The rest of the poses
# are pilot 03's (`kept_poses.ron`).
POSES = (
    ("HP_GripIndexed", "Ready", 0, "r", 0.0, 0.0),
    ("HP_GripOnTrigger", "Sight", 0, "r", 0.0, 0.0),
    ("HP_GripPressed", "SightShot", 4, "r", 0.0, 1.0),
    ("HP_Handguard", "Ready_Bare", 0, "l", 0.0, 0.0),
    ("HP_MagGrip", "MagOut", 18, "l", 0.0, 0.0),
    ("HP_ThumbSafety", "SafeOff", 11, "r", 1.0, 0.0),
    ("HP_Foregrip", "Ready", 0, "l", 0.0, 0.0),
    ("HP_ChargeHook", "Cycle", 17, "l", 0.0, 0.0),
    ("HP_BoltCatch", "BoltRelease", 19, "l", 0.0, 0.0),
)
# A hold's fingers within this of a pose are in it, degrees.
IN_POSE = 0.5

# The builds of `assets/data/weapon_builds.ron` the takes are for. `BUILD`:
# the rifle as the game gives it for the takes, which has no foregrip and
# is the rifle of the `_Bare` holds. `GRIPPED`: one with the foregrip the
# other takes were made with, where they have it. `REACH`: how far from
# where a take has it a hand can be moved to a part that is elsewhere on
# another build, metres.
BUILD = "BRN-180 default"
GRIPPED = "BRN-180 full"
REACH = 0.1

# The set's rifle nodes that move, and the node of the game's BRN-180
# that each drives: (set node, the game part's item, its node). The
# lower's control nodes carry the archive's names in both; the set's
# `Action` carries the bolt group and the charging handle, which are two
# nodes of the game's upper. The selector's lever and the stock's hinge
# are keyed in the set too, but those are states of the rifle, which the
# game sets from its own data: they have no track. Nor have the leaves of
# the sights, which no take of the set moves (its front sight sits 21 mm
# from the game's, further along the same rail).
PARTS = (
    ("BCG", "MOD_UPPER_BRN180_GEN3", "BCG"),
    ("Charging_handle", "MOD_UPPER_BRN180_GEN3", "Charging_handle"),
    ("PMAG_Travel", "MAG_MAGPUL_PMAG_30_AR_M4_GEN_M3_BLK", "PMAG_Travel"),
    ("mag.release_010", RIFLE, "mag.release_010"),
    ("hammer_03", RIFLE, "hammer_03"),
    ("bolt.release_013", RIFLE, "bolt.release_013"),
    ("trigger_02", RIFLE, "trigger_02"),
)
# The middle of the butt pad's rear face in the rifle's space, as the
# set's own check has it (`build/verify_full.py`), and the hold in which
# it is in the pocket of the shoulder.
BUTT = (0.001, 0.083, 0.348)
POCKET_HOLD = "Ready"

# The magazine and the fresh one of the take that drops it: the game's
# rifle has one magazine, which is the fresh one once the old one is gone.
MAGAZINE = ("PMAG", "PMAG_Travel")
FRESH_MAGAZINE = ("PMAG_Spare", "Fresh_PMAG")
# Holds whose parts are not at rest, and why no state says so.
HELD_OPEN = {
    "BoltBackHold": "the bolt is held open, which is the game's to show",
    "BoltBackHold_Bare": "the bolt is held open, which is the game's to show",
}

# How the rifle is set in every take: states of the game's parts
# (`assets/data/items/weapons.ron`) that are not at rest. They are states,
# not motion, so no take has a track for them: (item, state, value). The
# stock is unfolded and at its shortest, which is how the parts rest.
STATES = (
    ("MOD_SIGHT_MAGPUL_MBUS_PRO_FRONT", "leaf", "Raised"),
    ("MOD_SIGHT_MAGPUL_MBUS_PRO_LR_REAR", "leaf", "Raised"),
)
