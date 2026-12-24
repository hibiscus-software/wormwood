# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Brings a rifle pilot into the game (handoff 11c).

    python tools/player_motion/import_pilot.py <repo root> [<pilot folder>]

Any Python with numpy. The pilot folder is what `rebuild.py` builds
(`target/player_motion/pilot3` unless given). Written:

    assets/animations/character/rifle.glb          the nine takes on the
                                                   contract skeleton
    assets/animations/weapons/brn180/handling.gltf what the rifle's moving
                                                   parts do in each take
    assets/data/player_motion.ron                  what the engine needs to
                                                   know about each take
    assets/data/hand_poses.ron                     the ten finger poses
    assets/data/grips/brn180.ron                   where the hands are on
                                                   the rifle, over time
    target/player_motion/import_report.json        how the retarget came out

The body's takes go through the retargeter of stage 11
(`tools/retarget_animation`) with the maps in `pilot_maps.py`. A take's keys
are kept as they are, not sampled afresh: frames at 30 a second, but for
the last, which is at the take's length (a handling take is not a whole
number of frames long). Event times are kept as the pilot gives them.

The rifle is in the right hand: its place there is the first track of each
take in the parts file (in the space of the `hand_r` joint), and the rest
are the nodes of the game's own BRN-180 parts that move in that take, each
in the space of its parent in the game's part file. Sights are raised and
the stock is out in every take; those are states of the rifle, not motion,
and are not tracks.

A sighted take is turned so that its sight line is the way the character
faces and its sights stand upright: the pilot aims some 19 degrees to the
left of where its body faces and cants the rifle 2 degrees. The upper
body's takes carry that turn in `chest`; the prone take is turned as a
whole, about the upright only, since it lies on the ground. What is left
(the sway of the hold, and the pitch and cant of the prone hold) is
`sway`, which the view takes.

The same input always gives the same output, byte for byte.
"""

import json
import os
import re
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
for _folder in ("../retarget_animation", "../metahuman/blender", "../character_import"):
    sys.path.insert(0, os.path.join(HERE, _folder))
sys.path.insert(0, HERE)

import contract  # noqa: E402
import gltf_io as g  # noqa: E402
import limits  # noqa: E402
import pilot_maps as maps  # noqa: E402
import retarget  # noqa: E402
from skeleton import MIXAMO  # noqa: E402

RATE = 30
BODY = "assets/models/characters/char_male_01/body.near.glb"
WEAPONS = "assets/data/items/weapons.ron"
CLIPS_OUT = "assets/animations/character/rifle.glb"
PARTS_OUT = "assets/animations/weapons/brn180/handling.gltf"
MOTION_OUT = "assets/data/player_motion.ron"
POSES_OUT = "assets/data/hand_poses.ron"
GRIPS_OUT = "assets/data/grips/brn180.ron"
REPORT_OUT = "target/player_motion/import_report.json"

IDENTITY = np.array([0.0, 0.0, 0.0, 1.0])
# A camera that looks the way the body faces: the body faces +Z with +X to
# its left, a camera looks down its own -Z with +X to its right.
AHEAD = np.array([0.0, 1.0, 0.0, 0.0])
# A part of the pilot's rifle and of the game's must rest within this of
# one another, metres, for a track to be carried over.
PART_TOLERANCE = 0.002


def log(message):
    print(f"[import] {message}", flush=True)


class GltfFile:
    """A .gltf file with its buffers beside it; reads as `gltf_io.Glb`."""

    def __init__(self, path):
        with open(path, encoding="utf-8") as handle:
            self.document = json.load(handle)
        folder = os.path.dirname(path)
        self.buffers = []
        for buffer in self.document.get("buffers", []):
            with open(os.path.join(folder, buffer["uri"]), "rb") as handle:
                self.buffers.append(handle.read())
        self.path = path
        nodes = self.document["nodes"]
        self.parent = {}
        for index, node in enumerate(nodes):
            for child in node.get("children", []):
                self.parent[child] = index
        self.index_of = {}
        for index, node in enumerate(nodes):
            self.index_of.setdefault(node.get("name", str(index)), index)

    def floats(self, accessor_index):
        accessor = self.document["accessors"][accessor_index]
        if accessor["componentType"] != 5126:
            raise SystemExit(f"{self.path}: accessor {accessor_index} is not float")
        view = self.document["bufferViews"][accessor["bufferView"]]
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[accessor["type"]]
        if view.get("byteStride", width * 4) != width * 4:
            raise SystemExit(f"{self.path}: interleaved accessor {accessor_index}")
        offset = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        data = np.frombuffer(
            self.buffers[view["buffer"]], dtype="<f4", count=accessor["count"] * width, offset=offset
        )
        return data.reshape(accessor["count"], width).astype(np.float64)

    def rest(self, index):
        node = self.document["nodes"][index]
        if "matrix" in node:
            raise SystemExit(f"{self.path}: {node.get('name')} has a matrix")
        return (
            np.array(node.get("translation", (0.0, 0.0, 0.0)), dtype=np.float64),
            np.array(node.get("rotation", (0.0, 0.0, 0.0, 1.0)), dtype=np.float64),
        )

    def tracks(self, name):
        """The keys of a take: {(node, path): values}, and how many."""
        found = [a for a in self.document["animations"] if a["name"] == name]
        if not found:
            raise SystemExit(f"{self.path}: no take {name}")
        animation = found[0]
        inputs = {sampler["input"] for sampler in animation["samplers"]}
        if len(inputs) != 1:
            raise SystemExit(f"{self.path}: {name} is keyed at more than one set of times")
        out = {}
        for channel in animation["channels"]:
            sampler = animation["samplers"][channel["sampler"]]
            if sampler.get("interpolation", "LINEAR") == "CUBICSPLINE":
                raise SystemExit(f"{self.path}: {name} uses cubic keys")
            target = channel["target"]
            out[(target["node"], target["path"])] = self.floats(sampler["output"])
        times = self.floats(inputs.pop())[:, 0]
        return out, times, animation.get("extras", {})

    def mesh_box(self, index):
        """The limits of a node's mesh in its own space, or None."""
        node = self.document["nodes"][index]
        if "mesh" not in node:
            return None
        low, high = np.full(3, np.inf), np.full(3, -np.inf)
        for primitive in self.document["meshes"][node["mesh"]]["primitives"]:
            accessor = self.document["accessors"][primitive["attributes"]["POSITION"]]
            low = np.minimum(low, accessor["min"])
            high = np.maximum(high, accessor["max"])
        return low, high


# --------------------------------------------------------------------------
# Places: a translation and a rotation, over any leading axes


def compose(a, b):
    return a[0] + g.rotate(a[1], b[0]), g.normalise(g.multiply(a[1], b[1]))


def inverse(a):
    turned = g.conjugate(a[1])
    return g.rotate(turned, -a[0]), turned


def angle_between(a, b):
    """Degrees between two rotations."""
    dot = np.abs(np.sum(a * b, axis=-1))
    return 2.0 * np.degrees(np.arccos(np.clip(dot, 0.0, 1.0)))


def direction_angle(a, b):
    cosine = np.sum(a * b, axis=-1) / (np.linalg.norm(a, axis=-1) * np.linalg.norm(b, axis=-1))
    return np.degrees(np.arccos(np.clip(cosine, -1.0, 1.0)))


def about_y(angle):
    return np.array([0.0, np.sin(angle / 2.0), 0.0, np.cos(angle / 2.0)])


# --------------------------------------------------------------------------
# The pilot


class Pilot:
    def __init__(self, folder):
        self.folder = folder
        self.file = GltfFile(os.path.join(folder, "WW_Pilot.gltf"))
        self.poses = GltfFile(os.path.join(folder, "hand_poses.gltf"))
        with open(os.path.join(folder, "grips.json"), encoding="utf-8") as handle:
            self.grips = json.load(handle)
        with open(os.path.join(folder, "qa", "checks.json"), encoding="utf-8") as handle:
            self.checks = json.load(handle)
        self.skeleton = renamed(g.Skeleton(self.file, list(MIXAMO)))
        self.pose_skeleton = renamed(g.Skeleton(self.poses, list(MIXAMO)))
        self.rifle = self.file.index_of[maps.RIFLE]
        root = self.file.index_of["CHAR_MALE_01"]
        if self.file.parent.get(self.rifle) != root or any(
            np.abs(np.concatenate(self.file.rest(index)) - [0, 0, 0, 0, 0, 0, 1]).max() > 1e-9
            for index in (root, self.file.index_of["Skeleton"])
        ):
            raise SystemExit("the pilot's rifle is not in the character's own space")

    def joints(self, tracks, count, file=None, skeleton=None):
        """Local rotations and translations of the joints over a take."""
        skeleton = skeleton or self.skeleton
        rotations = np.broadcast_to(
            skeleton.rest_rotation, (count,) + skeleton.rest_rotation.shape
        ).copy()
        translations = np.broadcast_to(
            skeleton.rest_translation, (count,) + skeleton.rest_translation.shape
        ).copy()
        joint_of = {node: skeleton.index[name] for name, node in skeleton.node.items()}
        for (node, path), values in tracks.items():
            if node not in joint_of:
                continue
            joint = joint_of[node]
            if path == "rotation":
                rotations[:, joint] = g.normalise(g.continuous(values))
            elif path == "translation":
                if skeleton.names[joint] != contract.ROOT_JOINT:
                    raise SystemExit(f"the pilot moves {skeleton.names[joint]}, not only the pelvis")
                translations[:, joint] = values
            else:
                raise SystemExit(f"the pilot scales {skeleton.names[joint]}")
        return rotations, translations

    def place(self, tracks, count, name, within=None):
        """Where a node is over a take, in the space of `within` (a node
        above it; the character's own space without one)."""
        at = self.file.index_of[name]
        stop = self.file.index_of[within] if within else None
        place = (np.zeros((count, 3)), np.broadcast_to(IDENTITY, (count, 4)).copy())
        while at is not None and at != stop:
            translation, rotation = self.file.rest(at)
            local = (
                tracks.get((at, "translation"), np.broadcast_to(translation, (count, 3))),
                g.normalise(tracks.get((at, "rotation"), np.broadcast_to(rotation, (count, 4)))),
            )
            place = compose(local, place)
            at = self.file.parent.get(at)
        if at != stop:
            raise SystemExit(f"{name} is not under {within}")
        return place


def renamed(skeleton):
    """A skeleton of the pilot under the contract's names."""
    skeleton.node = {MIXAMO[name]: node for name, node in skeleton.node.items()}
    skeleton.names = [MIXAMO[name] for name in skeleton.names]
    skeleton.index = {name: i for i, name in enumerate(skeleton.names)}
    return skeleton


def posed(skeleton, local, root):
    """World rotations and positions of a body's joints over a take."""
    count = local.shape[0]
    translations = np.broadcast_to(
        skeleton.rest_translation, (count,) + skeleton.rest_translation.shape
    ).copy()
    translations[:, 0] = root
    return skeleton.world(local, translations)


def joint_place(skeleton, world, name):
    rotations, positions = world
    return positions[:, skeleton.index[name]], rotations[:, skeleton.index[name]]


# --------------------------------------------------------------------------
# The game's rifle


class GameRifle:
    """The rest places of the nodes of the game's BRN-180 parts, in the
    rifle's own space."""

    def __init__(self, root_dir):
        with open(os.path.join(root_dir, WEAPONS), encoding="utf-8") as handle:
            text = handle.read()
        self.files = {}
        self.seats = {}
        for block in re.split(r"\n    \(\n(?=        id: )", text)[1:]:
            item = re.match(r'        id: "([^"]+)"', block).group(1)
            scene = re.search(r'inventory: "([^"#]+)#', block)
            placed = re.search(r"placement: OnRoot\(\(([^)]*)\)\)", block)
            if scene:
                self.files[item] = GltfFile(os.path.join(root_dir, "assets", scene.group(1)))
            if placed:
                self.seats[item] = np.array([float(v) for v in placed.group(1).split(",")])
        self.seats[maps.RIFLE] = np.zeros(3)

    def node(self, item, name):
        """(the node's rest place in the rifle's space, its parent's, its
        mesh's limits)."""
        if item not in self.files or item not in self.seats:
            raise SystemExit(f"{WEAPONS}: {item} has no model or no fixed place")
        file = self.files[item]
        if name not in file.index_of:
            raise SystemExit(f"{file.path}: no node {name}")
        index = file.index_of[name]
        seat = (self.seats[item], IDENTITY)

        def world(at):
            place = (np.zeros(3), IDENTITY)
            while at is not None:
                place = compose(file.rest(at), place)
                at = file.parent.get(at)
            return compose(seat, place)

        above = file.parent.get(index)
        parent = world(above) if above is not None else seat
        return world(index), parent, file.mesh_box(index), file.rest(index)


def box_centre(place, box):
    return place[0] + g.rotate(place[1], (box[0] + box[1]) * 0.5)


# --------------------------------------------------------------------------
# Writing


def number(value, places=6):
    text = f"{float(value):.{places}f}"
    return text.replace("-0." + "0" * places, "0." + "0" * places) if float(text) == 0.0 else text


def triple(values):
    return "(" + ", ".join(number(v) for v in values) + ")"


def quad(values):
    return "(" + ", ".join(number(v) for v in values) + ")"


def text_of(value):
    return '"' + str(value).replace("\\", "\\\\").replace('"', '\\"') + '"'


def option(value, show=text_of):
    return "None" if value is None else f"Some({show(value)})"


def save(root_dir, path, lines):
    full = os.path.join(root_dir, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")
    log(f"{os.path.getsize(full) / 1024:.0f} KiB -> {path}")


def window(contact):
    return (
        f"(target: {text_of(contact['target'])}, start: {number(contact['start'], 4)}, "
        f"end: {number(contact['end'], 4)}, socket: {option(contact.get('socket'))})"
    )


def write_parts(root_dir, rests, takes):
    """The rifle's part clips: one .gltf and its buffer.

    `rests`: (node name, rest translation, rest rotation), the rifle first.
    `takes`: (name, key times, [(node place, path, values)]).
    """
    chunks, views, accessors = [], [], []
    offset = 0

    def add(array, kind, bounds=False):
        nonlocal offset
        data = np.ascontiguousarray(array, dtype="<f4").tobytes()
        views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(data)})
        accessor = {
            "bufferView": len(views) - 1,
            "componentType": 5126,
            "count": int(array.shape[0]),
            "type": kind,
        }
        if bounds:
            accessor["min"] = [float(np.min(array))]
            accessor["max"] = [float(np.max(array))]
        accessors.append(accessor)
        chunks.append(data)
        offset += len(data)
        return len(accessors) - 1

    nodes = [
        {
            "name": name,
            "translation": [float(v) for v in translation],
            "rotation": [float(v) for v in rotation],
        }
        for name, translation, rotation in rests
    ]
    nodes[0]["children"] = list(range(1, len(nodes)))
    animations = []
    times_of = {}
    for name, times, tracks in takes:
        samplers, channels = [], []
        key = np.ascontiguousarray(times, dtype="<f4").tobytes()
        if key not in times_of:
            times_of[key] = add(times.reshape(-1, 1), "SCALAR", bounds=True)
        for node, path, values in tracks:
            if path == "rotation":
                values = g.continuous(values)
            samplers.append(
                {
                    "input": times_of[key],
                    "interpolation": "STEP" if path == "scale" else "LINEAR",
                    "output": add(values, "VEC4" if path == "rotation" else "VEC3"),
                }
            )
            channels.append({"sampler": len(samplers) - 1, "target": {"node": node, "path": path}})
        animations.append({"name": name, "samplers": samplers, "channels": channels})

    buffer = b"".join(chunks)
    out = os.path.join(root_dir, PARTS_OUT)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    stem = os.path.splitext(os.path.basename(out))[0]
    document = {
        "asset": {"version": "2.0", "generator": "wormwood tools/player_motion"},
        "scene": 0,
        "scenes": [{"name": "rifle", "nodes": [0]}],
        "nodes": nodes,
        "animations": animations,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"uri": stem + ".bin", "byteLength": len(buffer)}],
    }
    with open(out, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(json.dumps(document, separators=(",", ":")))
    with open(os.path.join(os.path.dirname(out), stem + ".bin"), "wb") as handle:
        handle.write(buffer)
    log(f"{len(takes)} part clips, {len(buffer) / 1024:.0f} KiB -> {PARTS_OUT}")


def check_clip_file(path):
    """No joint but the pelvis may have a translation track."""
    with open(path, "rb") as handle:
        handle.read(12)
        size, _kind = struct.unpack("<II", handle.read(8))
        document = json.loads(handle.read(size))
    names = [node["name"] for node in document["nodes"]]
    for animation in document["animations"]:
        for channel in animation["channels"]:
            target = channel["target"]
            if target["path"] != "rotation" and (
                target["path"] != "translation" or names[target["node"]] != contract.ROOT_JOINT
            ):
                raise SystemExit(
                    f"{path}: {animation['name']} has a {target['path']} track on "
                    f"{names[target['node']]}"
                )
    return [animation["name"] for animation in document["animations"]]


# --------------------------------------------------------------------------


def main():
    arguments = sys.argv[1:]
    if not 1 <= len(arguments) <= 2:
        raise SystemExit(__doc__)
    root_dir = arguments[0]
    folder = (
        arguments[1]
        if len(arguments) == 2
        else os.path.join(root_dir, "target", "player_motion", "pilot3")
    )
    pilot = Pilot(folder)
    source = pilot.skeleton
    body = g.Skeleton(g.Glb(os.path.join(root_dir, BODY)), contract.JOINTS)
    if body.names[0] != contract.ROOT_JOINT:
        raise SystemExit(f"{BODY}: the root joint is {body.names[0]}")
    retargeter = retarget.Retargeter(source, body, maps)
    pose_retargeter = retarget.Retargeter(pilot.pose_skeleton, body, maps)

    # The hands' own frames are the contract's, so a wrist frame of the
    # pilot is one of the game's as it stands.
    source_rest, _ = source.rest_world()
    body_rest, body_rest_p = body.rest_world()
    for joint in maps.DIRECT:
        off = angle_between(source_rest[source.index[joint]], body_rest[body.index[joint]])
        if off > 0.01:
            raise SystemExit(f"{joint} rests {off:.3f} deg from the contract's pose")
    line_up = max(
        angle_between(
            g.multiply(
                g.multiply(source_rest[source.index[joint]], retargeter.carry[joint]),
                g.conjugate(body_rest[body.index[joint]]),
            ),
            IDENTITY,
        )
        for joint in maps.DIRECT
    )
    log(f"largest line-up of a joint: {line_up:.3f} deg")

    game = GameRifle(root_dir)
    names = [name for name, *_ in maps.CLIPS]
    if list(pilot.grips["clips"]) != names:
        raise SystemExit(f"the pilot's takes are {list(pilot.grips['clips'])}")
    optic = pilot.file.rest(pilot.file.index_of["OpticAxis"])[0]

    # The parts of the rifle that the pilot moves: what each is in the
    # game, and the turn from the pilot's node to the game's.
    parts = []
    report = {"parts": {}, "clips": {}, "line_up_deg": line_up}
    for pilot_node, item, node in maps.PARTS:
        rest, parent, box, local = game.node(item, node)
        index = pilot.file.index_of[pilot_node]
        there = pilot.place({}, 1, pilot_node, maps.RIFLE)
        there = (there[0][0], there[1][0])
        theirs = pilot.file.mesh_box(index)
        if box is not None and theirs is not None:
            apart = float(np.linalg.norm(box_centre(rest, box) - box_centre(there, theirs)))
            sizes = float(np.max(np.abs((box[1] - box[0]) - (theirs[1] - theirs[0]))))
            if apart > PART_TOLERANCE or sizes > PART_TOLERANCE:
                raise SystemExit(
                    f"{pilot_node}: {apart * 1000:.1f} mm from the game's {item} {node}, "
                    f"sizes {sizes * 1000:.1f} mm apart"
                )
            report["parts"][node] = {"apart_mm": apart * 1000.0}
        # game node = pilot node x `fit`, both at rest.
        parts.append((pilot_node, node, parent, compose(inverse(there), rest), local, item))

    rests = [(maps.RIFLE, np.zeros(3), IDENTITY)] + [
        (node, local[0], local[1]) for _, node, _, _, local, _ in parts
    ]
    clips, part_takes, motion, grips_out = [], [], [], []
    turns = {}
    for name, loops, layer, over, sighted in maps.CLIPS:
        tracks, times, extras = pilot.file.tracks(name)
        count = len(times)
        info = pilot.grips["clips"][name]
        if extras.get("events") != info["events"] or bool(info["loop"]) != loops:
            raise SystemExit(f"{name}: the pilot's file and grips.json disagree")
        if len(info["keys"]) != count:
            raise SystemExit(f"{name}: {len(info['keys'])} grip keys for {count} frames")
        duration = float(info["duration_s"])
        if (
            count != int(np.ceil(duration * RATE - 1e-6)) + 1
            or np.abs(times - np.minimum(np.arange(count) / RATE, duration)).max() > 1e-4
        ):
            raise SystemExit(f"{name}: its keys are not frames at {RATE} a second")
        times = np.minimum(np.arange(count) / RATE, duration)
        for event in info["events"]:
            if not 0.0 <= event["time"] <= duration:
                raise SystemExit(f"{name}: event {event['name']} is outside the take")

        rotations, translations = pilot.joints(tracks, count)
        rifle = pilot.place(tracks, count, maps.RIFLE)
        camera = pilot.place(tracks, count, "Camera_FP")
        source_world = source.world(rotations, translations)

        # The way the take looks down its sights, as a body would face it.
        turn = IDENTITY
        if over in turns:
            # A handling take is turned as the hold it is played over.
            turn = turns[over]
        elif sighted:
            steady = g.normalise(np.mean(g.continuous(camera[1]), axis=0))
            if layer == "Full":
                # The whole body is turned, about the upright only: it
                # lies on the ground.
                forward = g.rotate(steady, np.array([0.0, 0.0, -1.0]))
                turn = about_y(-np.arctan2(forward[0], forward[2]))
            else:
                turn = g.multiply(AHEAD, g.conjugate(steady))
        turns[name] = turn
        if layer == "Full":
            source_world = (
                g.multiply(turn, source_world[0]),
                g.rotate(turn, source_world[1]),
            )
            rifle = compose((np.zeros(3), turn), rifle)
            camera = compose((np.zeros(3), turn), camera)

        local, root = retargeter.retarget(*source_world)
        if loops and not retarget.close_loop(name, local, root):
            raise SystemExit(f"{name} does not loop")
        clips.append((name, local, root, times))
        world = posed(body, local, root)

        # The rifle rides in the right hand as it does in the pilot.
        source_hand = joint_place(source, source_world, "hand_r")
        in_hand = compose(inverse(source_hand), rifle)
        hand = joint_place(body, world, "hand_r")
        ours = compose(hand, in_hand)

        # The left hand against where the pilot has it on the rifle.
        left = compose(inverse(ours), joint_place(body, world, "hand_l"))
        wanted = (
            np.array([key["left"]["position"] for key in info["keys"]]),
            np.array([key["left"]["rotation"] for key in info["keys"]]),
        )
        theirs = compose(inverse(rifle), joint_place(source, source_world, "hand_l"))
        if np.abs(theirs[0] - wanted[0]).max() > 2e-5:
            raise SystemExit(f"{name}: grips.json is not the left hand of the pilot's file")
        right = compose(inverse(rifle), source_hand)
        left_mm = np.linalg.norm(left[0] - wanted[0], axis=1) * 1000.0
        left_deg = angle_between(left[1], wanted[1])

        # The eye: where the pilot's camera is from the rifle, which is
        # what a sight picture is made of, given in the space of the head
        # that carries it. The game's head is not quite where the pilot's
        # is from the hands (the two skeletons differ by millimetres), so
        # the camera carried over on the head would be off the sight line
        # by as much; `eye_from_head_mm` is how far the eye is, this way,
        # from where the pilot's head would have it.
        source_head = joint_place(source, source_world, "head")
        head = joint_place(body, world, "head")
        seen = compose(ours, compose(inverse(rifle), camera))
        eye = compose(inverse(head), seen)
        on_head = compose(head, compose(inverse(source_head), camera))
        axis = g.rotate(ours[1], np.array([0.0, 0.0, -1.0]))
        line = compose(ours, (np.broadcast_to(optic, (count, 3)), IDENTITY))[0]
        from_line = seen[0] - line
        off_line = np.linalg.norm(from_line - axis * np.sum(from_line * axis, axis=1)[:, None], axis=1)
        looking = g.rotate(seen[1], np.array([0.0, 0.0, -1.0]))
        sway = g.continuous(g.multiply(g.multiply(g.conjugate(AHEAD), turn if layer != "Full" else IDENTITY), seen[1]))
        chest = g.continuous(
            g.multiply(turn if layer != "Full" else IDENTITY, joint_place(body, world, "spine_05")[1])
        )

        stats = {
            "frames": count,
            "left_hand_mm": float(left_mm.max()),
            "left_hand_deg": float(left_deg.max()),
            "joints_mm": float(
                max(
                    np.linalg.norm(
                        (world[1][:, body.index[j]] - world[1][:, 0])
                        - (source_world[1][:, source.index[j]] - source_world[1][:, source.index["pelvis"]]),
                        axis=1,
                    ).max()
                    for j in ("head", "hand_l", "hand_r", "foot_l", "foot_r")
                )
                * 1000.0
            ),
            "pelvis_mm": float(
                np.linalg.norm(
                    (root - body.rest_translation[0])
                    - (source_world[1][:, source.index["pelvis"]] - source.rest_world()[1][source.index["pelvis"]])
                    * (retargeter.scale if layer != "Full" else 1.0),
                    axis=1,
                ).max()
                * 1000.0
            ),
        }
        if sighted:
            stats["eye_off_sight_line_mm"] = float(off_line.max() * 1000.0)
            stats["eye_from_head_mm"] = float(np.linalg.norm(seen[0] - on_head[0], axis=1).max() * 1000.0)
            stats["eye_relief_mm"] = float(-np.sum(from_line * axis, axis=1).mean() * 1000.0)
            stats["sight_line_deg"] = float(direction_angle(axis, looking).max())
            stats["sway_deg"] = float(angle_between(sway, np.broadcast_to(IDENTITY, sway.shape)).max())
        report["clips"][name] = stats
        log(
            f"{name:<12} {count:>3} frames  left hand {stats['left_hand_mm']:.2f} mm "
            f"{stats['left_hand_deg']:.2f} deg  joints {stats['joints_mm']:.1f} mm"
            + (
                f"  eye {stats['eye_off_sight_line_mm']:.2f} mm off the line, "
                f"sight line {stats['sight_line_deg']:.3f} deg, sway {stats['sway_deg']:.2f} deg"
                if sighted
                else ""
            )
        )

        # What the rifle's parts do.
        take = [(0, "translation", in_hand[0]), (0, "rotation", in_hand[1])]
        set_by_state = {item for item, _, _ in maps.STATES}
        for place, (pilot_node, node, parent, fit, rest_local, item) in enumerate(parts, start=1):
            moved = pilot.place(tracks, count, pilot_node, maps.RIFLE)
            at = compose(inverse(parent), compose(moved, fit))
            if np.abs(at[0] - at[0][0]).max() > 1e-6:
                take.append((place, "translation", at[0]))
            if angle_between(at[1], at[1][0]).max() > 1e-3:
                take.append((place, "rotation", at[1]))
            at_rest = (
                np.linalg.norm(at[0][0] - rest_local[0]) < 1e-4
                and angle_between(at[1][0], rest_local[1]) < 0.05
            )
            if over is None and not at_rest and item not in set_by_state:
                raise SystemExit(f"{name}: {node} is not at rest and no state of {item} says why")
            report["parts"].setdefault(node, {})[name] = {
                "moves": len(take) > 2 and take[-1][0] == place,
                "starts_at_rest": bool(at_rest),
            }
        # The magazine is hidden and shown by its scale.
        scale = tracks.get((pilot.file.index_of["PMAG"], "scale"))
        if scale is not None and np.abs(scale - scale[0]).max() > 1e-3:
            place = 1 + [part[1] for part in parts].index("PMAG_Travel")
            take.append((place, "scale", scale))
        part_takes.append((name, times, take))

        events = [
            f"(time: {number(e['time'], 4)}, name: {text_of(e['name'])}, "
            f"socket: {option(e.get('socket'))})"
            for e in info["events"]
        ]
        contacts = info["contacts"]
        lines = [
            "        (",
            f"            name: {text_of(name)},",
            f"            frames: {count},",
            f"            duration: {number(duration, 4)},",
            f"            looping: {'true' if loops else 'false'},",
            f"            layer: {layer},",
            f"            over: {option(over)},",
            f"            events: [{', '.join(events)}],",
            "            contacts: (",
        ]
        for part in ("left_foot", "right_foot", "left_hand", "right_hand", "left_elbow", "right_elbow"):
            lines.append(f"                {part}: [{', '.join(window(c) for c in contacts[part])}],")
        lines += [
            "            ),",
            "            chest: [" + ", ".join(quad(q) for q in chest) + "],",
        ]
        if sighted:
            lines += [
                "            view: Some((",
                "                eye: [" + ", ".join(triple(p) for p in eye[0]) + "],",
                "                sway: [" + ", ".join(quad(q) for q in sway) + "],",
                "            )),",
            ]
        else:
            lines.append("            view: None,")
        lines.append("        ),")
        motion += lines

        grip = ["        (", f"            name: {text_of(name)},"]
        for side, frames in (("left", wanted), ("right", right)):
            given = np.array([key[side]["position"] for key in info["keys"]])
            if np.abs(frames[0] - given).max() > 2e-5:
                raise SystemExit(f"{name}: grips.json is not the {side} hand of the pilot's file")
            turned = g.continuous(np.array([key[side]["rotation"] for key in info["keys"]]))
            used = sorted({pose for key in info["keys"] for pose in key[side]["pose_weights"]})
            grip += [
                f"            {side}: (",
                "                frames: ["
                + ", ".join(f"({triple(p)}, {quad(q)})" for p, q in zip(given, turned))
                + "],",
                "                poses: [",
            ]
            for pose in used:
                weights = [key[side]["pose_weights"].get(pose, 0.0) for key in info["keys"]]
                grip.append(
                    f"                    (name: {text_of(pose)}, weights: ["
                    + ", ".join(number(w, 4) for w in weights)
                    + "]),"
                )
            grip += [
                "                ],",
                f"                contacts: [{', '.join(window(c) for c in contacts[side + '_hand'])}],",
                "            ),",
            ]
        grip.append("        ),")
        grips_out += grip

    out = os.path.join(root_dir, CLIPS_OUT)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    g.write_clips(out, body, clips, RATE)
    if check_clip_file(out) != names:
        raise SystemExit(f"{CLIPS_OUT}: not the nine takes")
    log(f"{len(clips)} clips, {os.path.getsize(out) / 1048576:.1f} MiB -> {CLIPS_OUT}")
    write_parts(root_dir, rests, part_takes)

    save(
        root_dir,
        MOTION_OUT,
        [
            "// Written by tools/player_motion/import_pilot.py; do not edit.",
            "//",
            "// The rifle takes of the player (handoff 11c). `file` holds them on the",
            "// contract skeleton, `parts` what the rifle's own parts do in each, by",
            "// the same names. `optic` is a point of the sight line in the rifle's",
            "// space; the line runs along the rifle's -Z. `states`: how the rifle's",
            "// parts are set in every take (`items/weapons.ron`).",
            "// Per take: `frames` at `rate` a second, but for the last, which is at",
            "// `duration`; `layer`: `Upper` is played on",
            "// the spine, arms and head over the legs' own motion, `Full` on the",
            "// whole body; `over`: the hold a handling take starts and ends in;",
            "// `events` and `contacts` in seconds, as the pilot gives them.",
            "// `chest`: the turn of the highest spine joint in the character's own",
            "// space on each frame (it faces +Z, +X to its left), which the engine",
            "// holds whatever the hips are doing. `view`, on a sighted take: `eye`",
            "// is where the eye is in the head joint's space on each frame, on the",
            "// sight line, and `sway` how the view is turned from the way the",
            "// character looks (a camera's own space: -Z ahead, +X right).",
            "(",
            f"    file: {text_of(CLIPS_OUT[len('assets/'):])},",
            f"    parts: {text_of(PARTS_OUT[len('assets/'):])},",
            f"    rifle: {text_of(maps.RIFLE)},",
            f"    rate: {number(RATE, 1)},",
            f"    optic: {triple(optic)},",
            "    states: ["
            + ", ".join(
                f"(item: {text_of(item)}, state: {text_of(state)}, value: {text_of(value)})"
                for item, state, value in maps.STATES
            )
            + "],",
            "    clips: [",
            *motion,
            "    ],",
            ")",
        ],
    )

    sockets = [
        f"        (name: {text_of(name)}, parent: {text_of(MIXAMO[socket['parent']])}, "
        f"position: {triple(socket['position'])}, anchor: {text_of(socket['anchor'])}),"
        for name, socket in pilot.grips["sockets"].items()
    ]
    fits = [
        f"        (pose: {text_of(name)}, hand: {text_of(MIXAMO[fit['hand']])}, "
        f"position: {triple(fit['position'])}, rotation: {quad(fit['rotation'])}, "
        f"selector: {number(fit['selector_fraction'], 3)}, trigger: {number(fit['trigger_fraction'], 3)}),"
        for name, fit in pilot.grips["pose_fit_frames"].items()
    ]
    save(
        root_dir,
        GRIPS_OUT,
        [
            "// Written by tools/player_motion/import_pilot.py; do not edit.",
            "//",
            "// Where the hands are on the BRN-180 in each rifle take, for the hand",
            "// solver of handoff 12. Everything is in the rifle's own space (the",
            "// origin of its base item; the muzzle is along -Z, up is +Y), metres",
            "// and seconds.",
            "// Per take and hand: `frames`, the place of the wrist joint (`hand_l`,",
            "// `hand_r`) on each frame at `rate` a second, as (position, rotation);",
            "// `poses`, how much of each finger pose of `hand_poses.ron` the hand",
            "// is in on each frame; `contacts`, when the hand is on what.",
            "// `fits`: the wrist frame each grip pose was fitted at. `sockets`:",
            "// where a thing is put away, in the space of a joint.",
            "(",
            f"    rifle: {text_of(maps.RIFLE)},",
            f"    rate: {number(RATE, 1)},",
            "    sockets: [",
            *sockets,
            "    ],",
            "    fits: [",
            *fits,
            "    ],",
            "    clips: [",
            *grips_out,
            "    ],",
            ")",
        ],
    )

    write_poses(root_dir, pilot, pose_retargeter, body)

    full = os.path.join(root_dir, REPORT_OUT)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w", encoding="utf-8", newline="\n") as handle:
        json.dump(report, handle, indent=1, sort_keys=True)
        handle.write("\n")


def write_poses(root_dir, pilot, retargeter, body):
    """The finger poses as rotations of the contract's finger joints."""
    source = pilot.pose_skeleton
    with open(os.path.join(pilot.folder, "hand_poses.json"), encoding="utf-8") as handle:
        given = json.load(handle)
    names = pilot.poses.animation_names() if hasattr(pilot.poses, "animation_names") else [
        animation["name"] for animation in pilot.poses.document["animations"]
    ]
    if sorted(names) != sorted(given["poses"]) or len(names) != 10:
        raise SystemExit(f"the pilot's hand poses are {names}")
    kinds = {}
    for side in ("l", "r"):
        for finger in ("thumb", "index", "middle", "ring", "pinky"):
            for n, kind in ((1, "knuckle"), (2, "middle"), (3, "end")):
                if finger == "thumb":
                    kind = ("thumb cone", "thumb middle", "thumb end")[n - 1]
                elif n == 1 and finger in ("index", "pinky"):
                    kind = "outer knuckle"
                kinds[f"{finger}_{n:02}_{side}"] = kind
    lines = [
        "// Written by tools/player_motion/import_pilot.py; do not edit.",
        "//",
        "// The ten finger poses of the rifle pilot (handoff 11c), for the hand",
        "// solver of handoff 12. Per pose, each finger joint it sets: `rotation`,",
        "// the joint's turn in its parent's space, on the contract skeleton;",
        "// `angles`, the same as the pilot states it, degrees of flexion, of",
        "// spread (the thumb: opposition) and of twist about its length.",
        "// `checks`: what the pilot's own check measured of the pose, in degrees,",
        "// against `limits` (tools/player_motion/limits.py); an open end is None.",
        "(",
        "    limits: [",
    ]
    for kind, ranges in limits.H3.items():
        lines.append(
            f"        (kind: {text_of(kind)}, ranges: ["
            + ", ".join(f"({number(low, 2)}, {number(high, 2)})" for low, high in ranges)
            + "]),"
        )
    lines += ["    ],", "    poses: ["]
    for name in names:
        tracks, times, _ = pilot.poses.tracks(name)
        if len(times) != 1:
            raise SystemExit(f"{name}: a hand pose is one frame, not {len(times)}")
        rotations, translations = pilot.joints(tracks, 1, skeleton=source)
        local, _ = retargeter.retarget(*source.world(rotations, translations))
        set_here = sorted(
            MIXAMO[pilot.poses.document["nodes"][node]["name"]] for node, _ in tracks
        )
        angles = {MIXAMO[joint]: values for joint, values in given["poses"][name].items()}
        if sorted(angles) != set_here:
            raise SystemExit(f"{name}: hand_poses.json and hand_poses.gltf set different joints")
        lines += ["        (", f"            name: {text_of(name)},", "            joints: ["]
        for joint in set_here:
            lines.append(
                f"                (joint: {text_of(joint)}, kind: {text_of(kinds[joint])}, "
                f"rotation: {quad(local[0, body.index[joint]])}, "
                f"angles: {triple(angles[joint])}),"
            )
        lines += ["            ],", "            checks: ["]
        for what, check in sorted(pilot.checks["poses"][name].items()):
            low, high = check["limit"]
            value = check["max"]
            if check["status"] != "pass" or abs(check["max"] - check["min"]) > 1e-9:
                raise SystemExit(f"{name}: the pilot's check of {what} did not pass")
            inside = (low is None or value >= low - 1e-4) and (high is None or value <= high + 1e-4)
            if not inside:
                raise SystemExit(f"{name}: {what} is {value}, outside {low} to {high}")
            lines.append(
                f"                (what: {text_of(what)}, value: {number(value, 4)}, "
                f"min: {option(low, lambda v: number(v, 2))}, max: {option(high, lambda v: number(v, 2))}),"
            )
        lines += ["            ],", "        ),"]
    lines += ["    ],", ")"]
    save(root_dir, POSES_OUT, lines)


if __name__ == "__main__":
    main()
