# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Retargets the source clips onto the character skeleton.

    blender --background --factory-startup --python retarget.py -- <repo root>
    python retarget.py <repo root>          (any Python with numpy)

Reads the clips listed in `clipset.py` from `assets/source/animations/`
and the rest pose of each character body, and writes

    assets/animations/character/locomotion.glb    every clip, in place
    assets/animations/character/locomotion.ron    what the engine needs to
                                                  know about each clip

The clips hold rotations for all 101 joints and a translation for the
pelvis alone, so one set plays on every body: a body keeps its own joint
offsets, and the engine scales the pelvis's travel by the body's leg
length (`reference` in the .ron file is the body the travel was made for).

What is done to a clip:
- joints are matched by name, and each limb joint is first lined up by
  direction, since the source rests in a T-pose and ours in an A-pose;
- travel on the source's `root` joint is left out (the in-place files are
  read). Which way each clip travels is read from the `_RM` files; how
  fast is measured from the feet while they are down, which is the speed
  at which they do not slide (several source strafes slide as authored).
  Both go to the .ron file, scaled to the reference body;
- strides are started where the left foot comes down, so that all of them
  are in step and can be blended;
- a clip marked `mirror` is the source clip with left and right swapped;
- the pelvis's motion about its rest place is scaled by leg length;
- the pelvis is then raised or lowered each frame so that whatever was
  nearest the ground in the source is as near it on our body (feet when
  upright, knees, belly, chest and forearms when prone);
- twist joints take their share of the twist of the limb they sit on;
- looping clips are closed (last frame equal to the first).

The same input always gives the same output, byte for byte.
"""

import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "metahuman", "blender"))

import clipset  # noqa: E402
import contract  # noqa: E402
import gltf_io as g  # noqa: E402

RATE = 30
OUT_DIR = "assets/animations/character"
# The body the pelvis's travel is written for, then the others, which are
# only checked.
BODIES = (
    ("male", "assets/models/characters/char_male_01/body.near.glb"),
    ("female", "assets/models/character/pilot_female/body.near.glb"),
)
# A looping clip whose ends differ by more than this is not closed but
# reported, degrees.
LOOP_TOLERANCE_DEG = 4.0
# How long a made clip takes to leave or reach the pose it joins, seconds.
JOIN_S = 0.45


def log(message):
    print(f"[retarget] {message}", flush=True)


def leg_length(skeleton, names=None):
    _, positions = skeleton.rest_world()
    at = lambda name: positions[skeleton.index[names[name] if names else name]]  # noqa: E731
    return float(
        np.linalg.norm(at("thigh_l") - at("calf_l")) + np.linalg.norm(at("calf_l") - at("foot_l"))
    )


class Retargeter:
    """Carries clips from the source skeleton to one target body.

    `maps` says how the source's joints go to ours (`clipset` for the
    locomotion sources; another source brings a module of the same shape).
    """

    def __init__(self, source, target, maps=clipset):
        self.source = source
        self.target = target
        self.maps = maps
        self.scale = leg_length(target) / leg_length(source, maps.DIRECT)
        source_r, source_p = source.rest_world()
        target_r, target_p = target.rest_world()
        self.source_rest_r = source_r
        self.target_rest_r = target_r

        def direction(skeleton, positions, joint, child):
            return positions[skeleton.index[child]] - positions[skeleton.index[joint]]

        # The turn that lines the source's resting joint up with ours.
        line_up = {}
        for joint, child in maps.AIMS.items():
            line_up[joint] = g.from_to(
                direction(source, source_p, maps.DIRECT[joint], maps.DIRECT[child]),
                direction(target, target_p, joint, child),
            )
        for joint, like in maps.AIM_LIKE.items():
            line_up[joint] = line_up[like]
        for side in ("l", "r"):
            # A hand has no one joint to point at: its frame is its middle
            # finger and the line across its knuckles.
            frames = []
            for skeleton, positions, own in ((source, source_p, False), (target, target_p, True)):
                at = lambda name: positions[  # noqa: E731, B023
                    skeleton.index[name if own else maps.DIRECT[name]]  # noqa: B023
                ]
                frames.append(
                    g.from_frame(
                        at(f"middle_01_{side}") - at(f"hand_{side}"),
                        at(f"index_01_{side}") - at(f"pinky_01_{side}"),
                    )
                )
            line_up[f"hand_{side}"] = g.multiply(frames[1], g.conjugate(frames[0]))

        # Per target joint: world rotation = source world rotation x carry.
        self.carry = {}
        for joint, source_joint in maps.DIRECT.items():
            # The source's turn from its rest, then back by the line-up:
            # when the source joint points where ours rests, ours is at rest.
            turn = line_up.get(joint, np.array([0.0, 0.0, 0.0, 1.0]))
            self.carry[joint] = g.multiply(
                g.conjugate(source_r[source.index[source_joint]]),
                g.multiply(g.conjugate(turn), target_r[target.index[joint]]),
            )

        # Twist joints: (joint, limb, end or None, share).
        self.twists = []
        length = lambda name: abs(target.rest_translation[target.index[name]][0])  # noqa: E731
        for limb in maps.TWIST_UNDO:
            base, side = limb.rsplit("_", 1)
            child = {"upperarm": "lowerarm", "thigh": "calf"}[base]
            for n in (1, 2):
                joint = f"{base}_twist_{n:02}_{side}"
                along = length(joint) / length(f"{child}_{side}")
                self.twists.append((joint, limb, None, -(1.0 - along)))
        for limb, end in maps.TWIST_SHARE:
            base, side = limb.rsplit("_", 1)
            for n in (1, 2):
                joint = f"{base}_twist_{n:02}_{side}"
                self.twists.append((joint, limb, end, length(joint) / length(end)))

        self.contacts = contact_points(target, radius=maps.CONTACT_RADIUS)
        self.source_contacts = contact_points(
            source,
            maps.DIRECT,
            1.0 / self.scale,
            top=getattr(maps, "SOURCE_TOP", None),
            radius=maps.CONTACT_RADIUS,
        )

    def retarget(self, source_r, source_p):
        """Source world rotations and positions to target local rotations
        (frames, joints, 4) and pelvis translations (frames, 3)."""
        source, target = self.source, self.target
        frames = source_r.shape[0]
        delta = {}

        def source_delta(name):
            if name not in delta:
                i = source.index[name]
                delta[name] = g.multiply(source_r[:, i], g.conjugate(self.source_rest_r[i]))
            return delta[name]

        local = np.broadcast_to(target.rest_rotation, (frames,) + target.rest_rotation.shape).copy()
        world = np.zeros_like(local)
        for i, name in enumerate(target.names):
            parent = target.parents[i]
            if name in self.maps.DIRECT:
                world[:, i] = g.multiply(
                    source_r[:, source.index[self.maps.DIRECT[name]]], self.carry[name]
                )
            elif name in self.maps.BETWEEN:
                first, second, share = self.maps.BETWEEN[name]
                turn = g.nlerp(source_delta(first), source_delta(second), share)
                world[:, i] = g.multiply(turn, self.target_rest_r[i])
            else:
                world[:, i] = (
                    local[:, i] if parent < 0 else g.multiply(world[:, parent], local[:, i])
                )
                continue
            local[:, i] = (
                world[:, i] if parent < 0 else g.multiply(g.conjugate(world[:, parent]), world[:, i])
            )
        local = g.normalise(local)

        rest = target.rest_rotation
        for joint, limb, end, share in self.twists:
            j = target.index[joint]
            if end is None:
                # The limb's own turn about its length, in its own frame.
                turn = g.multiply(g.conjugate(rest[target.index[limb]]), local[:, target.index[limb]])
                angle = twist_angle(turn) * share
                local[:, j] = g.multiply(rest[j], g.about_x(angle))
            else:
                # The end joint's turn about the limb's length, in the
                # limb's frame.
                e = target.index[end]
                turn = g.multiply(local[:, e], g.conjugate(rest[e]))
                angle = twist_angle(turn) * share
                local[:, j] = g.multiply(g.about_x(angle), rest[j])

        pelvis = source.index[self.maps.DIRECT["pelvis"]]
        _, source_rest_p = source.rest_world()
        travel = (source_p[:, pelvis] - source_rest_p[pelvis]) * self.scale
        root = target.rest_translation[0] + travel

        # Ground contact: what was nearest the ground stays as near it.
        wanted = clearance(source_p, self.source_contacts) * self.scale
        translations = np.broadcast_to(
            target.rest_translation, (frames,) + target.rest_translation.shape
        ).copy()
        translations[:, 0] = root
        _, target_p = target.world(local, translations)
        root[:, 1] += wanted - clearance(target_p, self.contacts)
        return local, root

    def clearance_of(self, local, root):
        frames = local.shape[0]
        translations = np.broadcast_to(
            self.target.rest_translation, (frames,) + self.target.rest_translation.shape
        ).copy()
        translations[:, 0] = root
        _, positions = self.target.world(local, translations)
        return clearance(positions, self.contacts)


def twist_angle(turn):
    turn = np.where(turn[..., 3:4] < 0.0, -turn, turn)
    return g.twist_x(turn)


def contact_points(skeleton, names=None, scale=1.0, top=None, radius=None):
    """(joint index, height of the joint when it touches the ground).

    `top` is the source's highest spine joint, where it is not the
    locomotion sources' `spine_03`.
    """
    radius = clipset.CONTACT_RADIUS if radius is None else radius
    _, rest = skeleton.rest_world()
    name_of = (lambda joint: names[joint]) if names else (lambda joint: joint)
    points = []
    for side in ("l", "r"):
        for joint in ("foot", "ball"):
            index = skeleton.index[name_of(f"{joint}_{side}")]
            points.append((index, float(rest[index][1])))
        for joint in ("calf", "hand", "lowerarm"):
            index = skeleton.index[name_of(f"{joint}_{side}")]
            points.append((index, radius[joint] * scale))
    top = top or ("spine_03" if names else "spine_05")
    for joint, part in (("pelvis", "pelvis"), (top, "spine_top"), (name_of("head"), "head")):
        index = skeleton.index[joint if joint in skeleton.index else name_of(joint)]
        points.append((index, radius[part] * scale))
    return points


def clearance(positions, points):
    """Per frame, how far the nearest contact point is above the ground."""
    return np.min(np.stack([positions[:, i, 1] - height for i, height in points], axis=1), axis=1)


def close_loop(name, local, root):
    angle = 2.0 * np.degrees(
        np.arccos(np.clip(np.abs(np.sum(local[0] * local[-1], axis=-1)), 0.0, 1.0))
    )
    gap = float(np.max(angle))
    if gap > LOOP_TOLERANCE_DEG:
        log(f"WARNING {name}: the loop's ends differ by {gap:.1f} deg; left open")
        return False
    local[-1] = local[0]
    root[-1] = root[0]
    return True


def mirror(skeleton, world_r, world_p):
    """A clip's world rotations and positions as seen in a mirror across
    the body's middle: left and right swap."""
    rest_r, _ = skeleton.rest_world()
    flip_r = np.array([1.0, -1.0, -1.0, 1.0])
    flip_p = np.array([-1.0, 1.0, 1.0])
    out_r, out_p = np.zeros_like(world_r), np.zeros_like(world_p)
    for i, name in enumerate(skeleton.names):
        other = name
        if name.endswith("_l"):
            other = name[:-2] + "_r"
        elif name.endswith("_r"):
            other = name[:-2] + "_l"
        j = skeleton.index[other]
        turn = g.multiply(world_r[:, j], g.conjugate(rest_r[j])) * flip_r
        out_r[:, i] = g.multiply(turn, rest_r[i])
        out_p[:, i] = world_p[:, j] * flip_p
    return out_r, out_p


def stance(skeleton, world_p, loops):
    """Per foot: the frame it comes down on and how fast it moves under
    the body while it is down (metres a second, source scale).

    A foot is down while its ball is within 2.5 cm of where it rests. The
    frame is the start of its longest time down; None if it never is.
    """
    _, rest = skeleton.rest_world()
    frames = world_p.shape[0]
    out = []
    for side in ("l", "r"):
        ball = skeleton.index[f"ball_{side}"]
        position = world_p[:, ball]
        count = frames - 1 if loops else frames
        down = position[:count, 1] < rest[ball][1] + 0.025
        step = np.linalg.norm(np.diff(position[:, [0, 2]], axis=0), axis=1) * RATE
        speeds = step[: count if loops else count - 1][down[: len(step)][: count]]
        if not down.any() or down.all():
            out.append((None, float(np.median(speeds)) if len(speeds) else 0.0))
            continue
        best, best_length = None, 0
        for start in range(count):
            before = down[start - 1] if (start > 0 or loops) else False
            if not down[start] or before:
                continue
            length = 0
            while length < count and down[(start + length) % count if loops else min(start + length, count - 1)]:
                length += 1
                if not loops and start + length >= count:
                    break
            if length > best_length:
                best, best_length = start, length
        out.append((best, float(np.median(speeds)) if len(speeds) else 0.0))
    return out


def touches(skeleton, world_p, joint):
    """The frames on which a joint comes down to the ground in a looping
    clip, as shares of its length: each time it goes from well above its
    lowest (more than 0.6 of the way to its highest) to near it (less than
    0.3). Nothing for a joint that hardly leaves the ground (under 2 cm).
    """
    height = world_p[:-1, skeleton.index[joint], 1]
    low, high = float(height.min()), float(height.max())
    if high - low < 0.02:
        return []
    down, up = low + 0.3 * (high - low), low + 0.6 * (high - low)
    count = len(height)
    # Start from a frame on which the joint is up, so the first time it is
    # down after that is a coming down.
    start = int(np.argmax(height))
    lifted, marks = True, []
    for step in range(count):
        frame = (start + step) % count
        if lifted and height[frame] < down:
            lifted = False
            marks.append(frame / count)
        elif not lifted and height[frame] > up:
            lifted = True
    return sorted(marks)


def roll(local, root, start):
    """A closed loop started on another of its frames."""
    order = np.concatenate([np.arange(start, local.shape[0] - 1), np.arange(0, start + 1)])
    return local[order], root[order]


def measure_travel(rm, skeleton, clip):
    """How far the source's root travels over the clip (metres, source
    scale) and how far it turns (radians, about +Y)."""
    rotations, translations, _ = g.read_clip(rm, skeleton, clip, RATE)
    world_r, world_p = skeleton.world(rotations, translations)
    root = skeleton.index["root"]
    travel = world_p[-1, root] - world_p[0, root]
    forward = g.rotate(
        g.multiply(world_r[-1, root], g.conjugate(world_r[0, root])), np.array([0.0, 0.0, 1.0])
    )
    return travel, float(np.arctan2(forward[0], forward[2]))


def smooth(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def join(local, root, pose_local, pose_root, at_start):
    """Eases a clip out of (or into) a pose over `JOIN_S`."""
    frames = local.shape[0]
    count = min(int(round(JOIN_S * RATE)), frames - 1)
    for step in range(count + 1):
        weight = float(smooth(step / count))
        frame = step if at_start else frames - 1 - step
        local[frame] = g.nlerp(pose_local, local[frame], weight)
        root[frame] = pose_root + (root[frame] - pose_root) * weight


def derive(clips, retargeter):
    """Clips the sources lack, made from the ones retargeted.

    - `crouch_to_prone`: the part of `stand_to_prone` from where the pelvis
      passes crouch height, eased out of the crouched idle pose.
    - `prone_to_crouch`: `crouch_to_prone` played backwards. Cutting the
      source's get-up short and easing it into the crouch swings a leg
      through the ground; going down in reverse does not.
    - `land_heavy`: `land` slowed to 1.6 times its length, sunk towards
      the crouched pose around its lowest frame.
    - `land_bend`: the knee bend of `land_heavy` on its own, as an additive
      clip: each joint's turn from the standing pose the landing ends in
      (in its parent's space, to be applied before the pose it is laid
      over), and how far the pelvis is from where it ends. It starts where
      the feet come down. Laid over any pose at a weight, it bends the
      body that share of a heavy landing.
    """
    crouch_local, crouch_root = clips["crouch_idle"]
    pose_local, pose_root = crouch_local[0], crouch_root[0]
    height = pose_root[1]
    made = {}

    local, root = clips["stand_to_prone"]
    below = np.nonzero(root[:, 1] <= height)[0]
    start = int(below[0]) if len(below) else 0
    local, root = local[start:].copy(), root[start:].copy()
    join(local, root, pose_local, pose_root, at_start=True)
    made["crouch_to_prone"] = (local, root)

    made["prone_to_crouch"] = (local[::-1].copy(), root[::-1].copy())

    local, root = clips["land"]
    frames = local.shape[0]
    longer = int(round((frames - 1) * 1.6)) + 1
    at = np.linspace(0.0, frames - 1, longer)
    low, share = np.floor(at).astype(int), (at - np.floor(at))[:, None]
    high = np.minimum(low + 1, frames - 1)
    slow_local = g.nlerp(local[low], local[high], share[:, None])
    slow_root = root[low] + (root[high] - root[low]) * share
    lowest = int(np.argmin(slow_root[:, 1]))
    span = max(longer - 1 - lowest, 1)
    for frame in range(longer):
        distance = (lowest - frame) / max(lowest, 1) if frame < lowest else (frame - lowest) / span
        weight = 0.55 * float(smooth(1.0 - distance))
        slow_local[frame] = g.nlerp(slow_local[frame], pose_local, weight)
        slow_root[frame] = slow_root[frame] + (pose_root - slow_root[frame]) * weight
    made["land_heavy"] = (slow_local, slow_root)

    # A blend of two poses can put a limb under the ground that neither
    # pose had there: lift the body off it.
    for local, root in made.values():
        root[:, 1] += np.maximum(-retargeter.clearance_of(local, root), 0.0)

    local, root = made["land_heavy"]
    start = int(round(clipset.LAND_IMPACT_S * RATE))
    bend = g.multiply(local[start:], g.conjugate(local[-1])[None])
    for joint in range(bend.shape[1]):
        bend[:, joint] = g.continuous(bend[:, joint])
    made["land_bend"] = (bend, root[start:] - root[-1])
    return made


def number(value):
    text = f"{float(value):.4f}"
    return "0.0000" if text == "-0.0000" else text


def eye_of(skeleton, local, root):
    """The mean place of the point between the eyes over a clip."""
    frames = local.shape[0]
    translations = np.broadcast_to(
        skeleton.rest_translation, (frames,) + skeleton.rest_translation.shape
    ).copy()
    translations[:, 0] = root
    _, positions = skeleton.world(local, translations)
    eyes = (positions[:, skeleton.index["eye_l"]] + positions[:, skeleton.index["eye_r"]]) * 0.5
    return np.mean(eyes, axis=0)


def triple(values):
    return "({}, {}, {})".format(*(number(v) for v in values))


def write_manifest(path, reference, order, info):
    lines = [
        "// Written by tools/retarget_animation/retarget.py; do not edit.",
        "//",
        "// `reference`: the body the clips' pelvis travel was made for. A body",
        "// with other legs scales the pelvis's travel about its rest place, and",
        "// the clip's `travel`, by its own leg length over this one. `eye` is",
        "// the point between its eyes at rest; `eyes` is where that point is,",
        "// on average, in the still poses (x left, y up, z forward, from the",
        "// point on the ground under the body).",
        "// Per clip: `duration` in seconds; `travel` in metres over the clip, in",
        "// the character's space (x left, z forward), on the reference body;",
        "// `turn` in radians over the clip, counter-clockwise from above;",
        "// `footfalls`: when the left and the right foot come down, as shares",
        "// of the clip's length; `crawl`: when each hand and knee comes down in",
        "// a crawl, likewise.",
        "(",
        f"    file: \"animations/character/locomotion.glb\",",
        "    reference: (",
        f"        leg_length: {number(reference['leg_length'])},",
        f"        pelvis: {triple(reference['pelvis'])},",
        f"        eye: {triple(reference['eye'])},",
        "    ),",
        "    eyes: (",
        *(f"        {name}: {triple(eye)}," for name, eye in reference["eyes"]),
        "    ),",
        "    clips: {",
    ]
    for index, name in enumerate(order):
        clip = info[name]
        left = ", ".join(number(t) for t in clip["left"])
        right = ", ".join(number(t) for t in clip["right"])
        lines += [
            f"        \"{name}\": (",
            f"            index: {index},",
            f"            duration: {number(clip['duration'])},",
            f"            looping: {'true' if clip['loops'] else 'false'},",
            f"            travel: ({number(clip['travel'][0])}, {number(clip['travel'][1])}),",
            f"            turn: {number(clip['turn'])},",
            f"            footfalls: (left: [{left}], right: [{right}]),",
            "            crawl: ("
            + ", ".join(
                f"{part}: [{', '.join(number(t) for t in clip['crawl'].get(part, []))}]"
                for part, _ in clipset.CRAWL_CONTACTS
            )
            + "),",
            "        ),",
        ]
    lines += ["    },", ")", ""]
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines))


def main():
    arguments = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else sys.argv[1:]
    if len(arguments) != 1:
        raise SystemExit(__doc__)
    root_dir = arguments[0]
    source_dir = os.path.join(root_dir, clipset.SOURCE_DIR)

    libraries = {}
    for key, (in_place, travelling) in clipset.SOURCES.items():
        paths = [os.path.join(source_dir, file) for file in (in_place, travelling)]
        for path in paths:
            if not os.path.isfile(path):
                raise SystemExit(f"{path} is missing: run tools/retarget_animation/fetch.py")
        libraries[key] = (g.Glb(paths[0]), g.Glb(paths[1]))

    def source_skeleton(glb):
        skin = glb.document["skins"][0]
        return g.Skeleton(glb, [glb.document["nodes"][j]["name"] for j in skin["joints"]])

    sources = {
        key: (source_skeleton(in_place), source_skeleton(travelling))
        for key, (in_place, travelling) in libraries.items()
    }
    bodies = []
    for name, path in BODIES:
        skeleton = g.Skeleton(g.Glb(os.path.join(root_dir, path)), contract.JOINTS)
        if skeleton.names[0] != contract.ROOT_JOINT:
            raise SystemExit(f"{path}: the root joint is {skeleton.names[0]}")
        bodies.append((name, skeleton))
    reference_name, reference = bodies[0]
    reference_leg = leg_length(reference)
    log(f"reference body {reference_name}: leg {reference_leg:.4f} m")

    retargeters = {
        key: [Retargeter(skeleton, body) for _, body in bodies]
        for key, (skeleton, _) in sources.items()
    }

    clips = {}
    info = {}
    worst = {name: 0.0 for name, _ in bodies[1:]}
    for name in sorted(clipset.CLIPS):
        key, clip, loops, *options = clipset.CLIPS[name]
        mirrored = "mirror" in options
        in_place, travelling = libraries[key]
        skeleton, travelling_skeleton = sources[key]
        rotations, translations, duration = g.read_clip(in_place, skeleton, clip, RATE)
        root_index = skeleton.index["root"]
        _, world_p = skeleton.world(rotations, translations)
        drift = float(np.max(np.linalg.norm(world_p[:, root_index] - world_p[0, root_index], axis=1)))
        if drift > 1e-4:
            raise SystemExit(f"{clip}: the in-place file moves its root by {drift:.4f} m")

        source_r, source_p = skeleton.world(rotations, translations)
        if mirrored:
            source_r, source_p = mirror(skeleton, source_r, source_p)
        main_retargeter = retargeters[key][0]
        local, root = main_retargeter.retarget(source_r, source_p)
        closed = loops and close_loop(name, local, root)

        travel, turn = measure_travel(travelling, travelling_skeleton, clip)
        if mirrored:
            travel, turn = travel * np.array([-1.0, 1.0, 1.0]), -turn
        distance = float(np.linalg.norm(travel[[0, 2]]))
        frames = local.shape[0]
        left, right = [], []
        if loops and distance > 0.05 and name not in clipset.FEET_AS_STATED:
            # A stride: start it where the left foot comes down, so every
            # stride of the set is in step, and take its speed from the
            # feet, which is the speed at which they do not slide.
            (left_at, left_speed), (right_at, right_speed) = stance(skeleton, source_p, loops)
            if closed and left_at:
                local, root = roll(local, root, left_at)
                if right_at is not None:
                    right_at = (right_at - left_at) % (frames - 1)
                left_at = 0
            speeds = [v for v in (left_speed, right_speed) if v > 0.0]
            if speeds:
                travel = travel / distance * float(np.mean(speeds)) * duration
            left = [left_at / (frames - 1)] if left_at is not None else []
            right = [right_at / (frames - 1)] if right_at is not None else []
        elif distance <= 0.05:
            travel = travel * 0.0
        # A crawl takes no steps, but its hands and knees come down.
        crawl = {}
        if name in clipset.FEET_AS_STATED:
            for part, joint in clipset.CRAWL_CONTACTS:
                crawl[part] = touches(skeleton, source_p, joint)
        clips[name] = (local, root)

        # The other bodies play the same rotations with the pelvis's travel
        # scaled by leg length, as the engine does: how far off the ground
        # contact is then.
        for (body_name, body), retargeter in zip(bodies[1:], retargeters[key][1:]):
            ratio = leg_length(body) / reference_leg
            theirs = body.rest_translation[0] + (root - reference.rest_translation[0]) * ratio
            wanted = main_retargeter.clearance_of(local, root) * ratio
            error = float(np.max(np.abs(retargeter.clearance_of(local, theirs) - wanted)))
            worst[body_name] = max(worst[body_name], error)
            if error > 0.03:
                log(f"  {name} on {body_name}: ground contact off by up to {error * 100:.1f} cm")

        info[name] = {
            "duration": duration,
            "loops": loops,
            "travel": (travel[0] * main_retargeter.scale, travel[2] * main_retargeter.scale),
            "turn": turn,
            "left": left,
            "right": right,
            "crawl": crawl,
        }
        speed = np.linalg.norm(info[name]["travel"]) / duration if duration > 0 else 0.0
        log(
            f"{name:<16} {clip:<20} {duration:5.2f} s  {speed:5.2f} m/s  turn {np.degrees(turn):6.1f}"
            f"  feet L{left} R{right}"
            + (f"  crawl {crawl}" if crawl else "")
        )

    for name, (local, root) in derive(clips, retargeters["ual1"][0]).items():
        clips[name] = (local, root)
        info[name] = {
            "duration": (local.shape[0] - 1) / RATE,
            "loops": False,
            "travel": (0.0, 0.0),
            "turn": 0.0,
            "left": [],
            "right": [],
            "crawl": {},
        }
        log(f"{name:<16} made here            {info[name]['duration']:5.2f} s")

    for body_name, error in worst.items():
        log(f"{body_name}: ground contact within {error * 100:.1f} cm of the reference on every clip")

    order = sorted(name for name in clips if name not in clipset.WORKING)
    out_dir = os.path.join(root_dir, OUT_DIR)
    os.makedirs(out_dir, exist_ok=True)
    g.write_clips(
        os.path.join(out_dir, "locomotion.glb"),
        reference,
        [(name, clips[name][0], clips[name][1]) for name in order],
        RATE,
    )
    write_manifest(
        os.path.join(out_dir, "locomotion.ron"),
        {
            "leg_length": reference_leg,
            "pelvis": reference.rest_translation[0],
            "eye": eye_of(reference, reference.rest_rotation[None], reference.rest_translation[:1]),
            "eyes": [
                (name, eye_of(reference, *clips[name]))
                for name in ("idle", "crouch_idle", "prone_idle")
            ],
        },
        order,
        info,
    )
    size = os.path.getsize(os.path.join(out_dir, "locomotion.glb"))
    log(f"{len(order)} clips, {size / 1048576:.1f} MiB -> {OUT_DIR}/locomotion.glb")


if __name__ == "__main__":
    main()
