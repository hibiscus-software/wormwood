# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""The fixed names and limits of the character .glb.

Every character converted by this tool has exactly these joints, parts and
limits, so the engine and anything made for one character (clothing,
animation) fit every other. Change this file and every character must be
rebuilt.
"""

MAX_INFLUENCES = 4
MAX_MORPHS = 40
# Bevy 0.20.1 allows 256 joints a skin (bevy_pbr render/skin.rs, MAX_JOINTS).
MAX_JOINTS = 256

ROOT_JOINT = "pelvis"

# Morph targets kept at each level of detail. Morph data is the largest part
# of the file and of its GPU memory, and a face a few pixels high shows
# nothing of a brow or a viseme: the first level keeps every expression, the
# second the blinks and the open jaw (seen from furthest), the third none.
LOD_MORPHS = (None, ("blink_l", "blink_r", "jaw_open"), ())


def _sides(*names):
    return [f"{name}_{side}" for side in ("l", "r") for name in names]


_FINGERS = [
    f"{finger}_{segment}"
    for finger in ("index", "middle", "ring", "pinky")
    for segment in ("metacarpal", "01", "02", "03")
] + ["thumb_01", "thumb_02", "thumb_03"]

_TOES = [
    f"{toe}toe_{segment}"
    for toe in ("big", "index", "middle", "ring", "little")
    for segment in ("01", "02")
]

# The MetaHuman body has 341 joints and the face 874. What stays is the
# animation skeleton (the names are Unreal's, so its animation retargets by
# name), the twist joints, and three face joints. Everything else is a
# corrective helper that only Unreal's rig drives; its weights are handed to
# the nearest joint kept above it.
JOINTS = (
    ["pelvis", "spine_01", "spine_02", "spine_03", "spine_04", "spine_05"]
    + ["neck_01", "neck_02", "head"]
    + _sides("clavicle", "upperarm", "lowerarm", "hand")
    + _sides("upperarm_twist_01", "upperarm_twist_02")
    + _sides("lowerarm_twist_01", "lowerarm_twist_02")
    + _sides(*_FINGERS)
    + _sides("thigh", "calf", "foot", "ball")
    + _sides("thigh_twist_01", "thigh_twist_02", "calf_twist_01", "calf_twist_02")
    + _sides(*_TOES)
    + ["eye_l", "eye_r"]
)

# Face joints kept, under their contract names. The eyes carry the eyeballs.
# There is no jaw joint: the jaw is morph-only (`jaw_open`, `jaw_left`,
# `jaw_right`, `jaw_forward`, and inside every viseme). The MetaHuman jaw
# moves 667 helper joints, the targets are baked from all of them, and the
# beard and moustache cards carry the same targets, so they follow. A
# weighted jaw joint would move the same skin a second time: the visemes
# would have to be baked with the jaw shut and every mouth shape driven
# through a joint and a morph kept in step.
FACE_JOINTS = {
    "FACIAL_L_Eye": "eye_l",
    "FACIAL_L_EyeParallel": "eye_l",
    "FACIAL_R_Eye": "eye_r",
    "FACIAL_R_EyeParallel": "eye_r",
}
# Where the three kept face joints are copied from.
FACE_BONE_SOURCES = {"eye_l": "FACIAL_L_Eye", "eye_r": "FACIAL_R_Eye"}

# Hideable parts of the body mesh, by the joints whose skin they hold. The
# head and neck are a part of their own (the MetaHuman face mesh).
BODY_PARTS = {
    "Torso": ["pelvis", "spine_01", "spine_02", "spine_03", "spine_04", "spine_05"]
    + ["neck_01", "neck_02", "head"]
    + _sides("clavicle"),
    "Arms": _sides("upperarm", "lowerarm")
    + _sides("upperarm_twist_01", "upperarm_twist_02")
    + _sides("lowerarm_twist_01", "lowerarm_twist_02"),
    "Hands": _sides("hand") + _sides(*_FINGERS),
    "Legs": _sides("thigh", "calf")
    + _sides("thigh_twist_01", "thigh_twist_02", "calf_twist_01", "calf_twist_02"),
    "Feet": _sides("foot", "ball") + _sides(*_TOES),
}

# Material slots of the exported head, by index, and the material each one
# becomes. Slots left out are shells only Unreal's eye shader uses (saliva 2,
# eye occlusion 5, tear line 7, eye cartilage 8) and are dropped.
HEAD_SKIN_SLOT = 0
HEAD_SLOTS = {0: "skin_head", 1: "teeth", 3: "eye", 4: "eye", 6: "lashes"}

# Wardrobe slot of the preset -> part name in the file.
GROOM_PARTS = {
    "Hair": "Hair",
    "Beard": "Beard",
    "Mustache": "Moustache",
    "Eyebrows": "Brows",
}
GROOM_FILE_PREFIX = {
    "Hair": "Hair_",
    "Beard": "Beard_",
    "Mustache": "Mustache_",
    "Eyebrows": "Eyebrows_",
}
# Grooms that sit on moving skin and take the face's morph targets.
GROOMS_WITH_MORPHS = ("Beard", "Moustache", "Brows")

CARD_MATERIALS = ("hair", "beard", "moustache", "brows", "lashes")
SKIN_MATERIALS = ("skin_body", "skin_head")
# The material a skin tint applies to, and the map that keeps palms, soles
# and nails out of it (named in the material's `extras` as `tint_mask`).
TINTED_MATERIAL = "skin_body"
TINT_MASK = "body_TintMask"
# The material whose iris takes a colour (`iris_pupil` and `iris_edge` in
# its `extras`: radii from the middle of its colour map, in texture units).
EYE_MATERIAL = "eye"
CARD_ALPHA_CUTOFF = 0.3

# Where the lips lie in the head's texture layout: u0, v0, u1, v1 with v
# up, a little wider than the lips of any face. Every MetaHuman head shares
# the layout.
LIPS_UV = (0.39, 0.355, 0.61, 0.475)

# Corrections to the look that stand in for what Epic's shaders do; a
# preset overrides them under `convert.look`.
LOOK = {
    # How far the scalp under the hair is tinted to the hair colour, 0 to 1.
    "scalp": 0.7,
    # How far above the skin a card still counts as covering it, metres.
    "scalp_reach_m": 0.012,
    # Lip colour: saturation kept, and share of the surrounding skin mixed in.
    "lip_saturation": 0.65,
    "lip_skin_blend": 0.25,
}

SOCKETS = (
    "socket_head",
    "socket_back",
    "socket_chest",
    "socket_belt",
    "socket_hand_l",
    "socket_hand_r",
    "socket_thigh_l",
    "socket_thigh_r",
    "BB102_Socket",
)
