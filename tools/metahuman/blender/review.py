# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Renders the review set of a converted character.

Run by `tools/metahuman/run.py review`, headless:

    blender --background --factory-startup --python review.py -- \
        <preset.json> <repo root> <output dir>

Loads the finished .glb (not the Unreal exports) and the PNG sources of the
textures its materials name, so the pictures show what the engine will be
given. Each view is rendered twice at 2048 px with
Cycles: `plain`, the glTF materials exactly as imported, and `sss`, the same
with subsurface scattering switched on for the skin. Light is a CC0
overcast sky HDRI from Poly Haven and a low sun from the side.
"""

import json
import math
import os
import struct
import sys

import bpy
from mathutils import Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import convert  # noqa: E402

SIZE = 2048
SAMPLES = 192
# Poly Haven "Overcast Soil (Pure Sky)", CC0, fetched by tools/fetch_textures
# (assets/textures/manifest.ron); credited in assets/textures/CREDITS.md.
HDRI = ("assets", "source", "hdri", "overcast_soil_puresky", "overcast_soil_puresky_8k.exr")
HDRI_STRENGTH = 1.0


def log(message):
    print(f"[wormwood] {message}", flush=True)


def setup_render():
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.render.resolution_x = SIZE
    scene.render.resolution_y = SIZE
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.film_transparent = False
    scene.cycles.samples = SAMPLES
    scene.cycles.use_denoising = True
    scene.cycles.transparent_max_bounces = 64
    scene.view_settings.view_transform = "Standard"
    preferences = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("OPTIX", "CUDA"):
        try:
            preferences.compute_device_type = kind
            preferences.get_devices()
            usable = [d for d in preferences.devices if d.type == kind]
            if usable:
                for device in preferences.devices:
                    device.use = device.type == kind
                scene.cycles.device = "GPU"
                return kind
        except TypeError:
            continue
    scene.cycles.device = "CPU"
    return "CPU"


def setup_light(root):
    """The overcast sky HDRI and a low sun from the side."""
    path = os.path.join(root, *HDRI)
    if not os.path.exists(path):
        raise RuntimeError(f"{path} is missing: run `cargo run -p fetch_textures --release`")
    world = bpy.data.worlds.new("overcast")
    bpy.context.scene.world = world
    world.use_nodes = True
    nodes, links = world.node_tree.nodes, world.node_tree.links
    nodes.clear()
    sky = nodes.new("ShaderNodeTexEnvironment")
    sky.image = bpy.data.images.load(path)
    background = nodes.new("ShaderNodeBackground")
    background.inputs["Strength"].default_value = HDRI_STRENGTH
    output = nodes.new("ShaderNodeOutputWorld")
    links.new(sky.outputs["Color"], background.inputs["Color"])
    links.new(background.outputs["Background"], output.inputs["Surface"])

    sun = bpy.data.lights.new("low sun", "SUN")
    sun.energy = 2.2
    sun.color = (1.0, 0.93, 0.84)
    sun.angle = math.radians(6.0)
    obj = bpy.data.objects.new("low sun", sun)
    bpy.context.scene.collection.objects.link(obj)
    # From the character's front left, 18 degrees above the horizon.
    obj.rotation_euler = (math.radians(72.0), 0.0, math.radians(-62.0))


def add_floor():
    bpy.ops.mesh.primitive_plane_add(size=40.0, location=(0.0, 0.0, 0.0))
    floor = bpy.context.object
    material = bpy.data.materials.new("floor")
    material.use_nodes = True
    shader = material.node_tree.nodes["Principled BSDF"]
    shader.inputs["Base Color"].default_value = (0.2, 0.2, 0.2, 1.0)
    shader.inputs["Roughness"].default_value = 0.9
    floor.data.materials.append(material)


def subsurface(on):
    """Skin scattering for the second pass; the glTF itself carries none."""
    for material in bpy.data.materials:
        if not material.name.startswith("skin_") or not material.use_nodes:
            continue
        shader = material.node_tree.nodes.get("Principled BSDF")
        if shader is None:
            continue
        shader.subsurface_method = "RANDOM_WALK_SKIN"
        shader.inputs["Subsurface Weight"].default_value = 1.0 if on else 0.0
        shader.inputs["Subsurface Radius"].default_value = (1.0, 0.35, 0.2)
        shader.inputs["Subsurface Scale"].default_value = 0.006


def read_materials(path):
    """The materials of a .glb as its JSON has them."""
    with open(path, "rb") as handle:
        handle.seek(12)
        length, _kind = struct.unpack("<I4s", handle.read(8))
        return json.loads(handle.read(length)).get("materials", [])


def attach_textures(path, texture_dir, swap=None):
    """Links the PNG sources of the textures each material names.

    The .glb links no image (the engine picks tiered KTX2 files by the names
    in each material's `extras`), so the same names are resolved here to the
    PNG files those were compressed from. `swap` maps a texture name to
    another file to use in its place.
    """
    swap = swap or {}
    for entry in read_materials(path):
        material = bpy.data.materials.get(entry["name"])
        maps = entry.get("extras", {})
        # Linked once: a material that several files share is done already.
        if material is None or not maps or material.get("textures_linked"):
            continue
        material["textures_linked"] = True
        nodes, links = material.node_tree.nodes, material.node_tree.links
        shader = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")

        def image(key, colour):
            node = nodes.new("ShaderNodeTexImage")
            file = swap.get(maps[key], os.path.join(texture_dir, f"{maps[key]}.png"))
            node.image = bpy.data.images.load(file)
            node.image.colorspace_settings.name = "sRGB" if colour else "Non-Color"
            return node

        if "base_color" in maps:
            texture = image("base_color", True)
            mix = nodes.new("ShaderNodeMix")
            mix.data_type = "RGBA"
            mix.blend_type = "MULTIPLY"
            mix.inputs["Factor"].default_value = 1.0
            mix.inputs["B"].default_value = shader.inputs["Base Color"].default_value
            links.new(texture.outputs["Color"], mix.inputs["A"])
            links.new(mix.outputs["Result"], shader.inputs["Base Color"])
            if entry.get("alphaMode", "OPAQUE") != "OPAQUE":
                links.new(texture.outputs["Alpha"], shader.inputs["Alpha"])
        if "normal" in maps:
            bump = nodes.new("ShaderNodeNormalMap")
            links.new(image("normal", False).outputs["Color"], bump.inputs["Color"])
            links.new(bump.outputs["Normal"], shader.inputs["Normal"])
        if "orm" in maps:
            split = nodes.new("ShaderNodeSeparateColor")
            links.new(image("orm", False).outputs["Color"], split.inputs["Color"])
            links.new(split.outputs["Green"], shader.inputs["Roughness"])


def close_skin():
    """Joins the skin parts into one closed surface for the scattering pass.

    Cycles scatters inside each object on its own, so the open edge where
    two parts meet shows as a dark line that the engine would not draw. The
    parts share their border points exactly, so welding them is lossless.
    """
    skin = [
        obj
        for obj in bpy.data.objects
        if obj.type == "MESH"
        and not obj.hide_render
        and any(m and m.name.startswith("skin_") for m in obj.data.materials)
    ]
    if len(skin) < 2:
        return
    bpy.ops.object.select_all(action="DESELECT")
    for obj in skin:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = skin[0]
    bpy.ops.object.join()
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.remove_doubles(threshold=1e-5, use_sharp_edge_from_normals=True)
    bpy.ops.object.mode_set(mode="OBJECT")


def teeth_centre():
    """The middle of the teeth of the first level of detail: the mouth."""
    head = next(
        o for o in bpy.data.objects if o.type == "MESH" and o.name.startswith("Head_LOD0")
    )
    slot = next(i for i, m in enumerate(head.data.materials) if m.name.startswith("teeth"))
    points = {v for p in head.data.polygons if p.material_index == slot for v in p.vertices}
    total = sum((head.matrix_world @ head.data.vertices[v].co for v in points), Vector())
    return total / len(points)


def camera_at(position, target, lens):
    camera = bpy.data.cameras.new("view")
    camera.lens = lens
    camera.clip_start = 0.01
    obj = bpy.data.objects.new("view", camera)
    bpy.context.scene.collection.objects.link(obj)
    obj.location = position
    direction = Vector(target) - Vector(position)
    obj.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
    bpy.context.scene.camera = obj
    return obj


def stage(root, preset, swap=None):
    """Loads a converted character into an empty lit scene.

    Returns the nine review views: name -> (camera position, target, lens).
    """
    name = preset["name"]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    # A character is one file a part; the first level of detail is enough.
    folder = convert.model_folder(root, preset)
    textures = os.path.join(root, "assets", "source", "metahuman", name, "textures")
    for file in sorted(os.listdir(folder)):
        if file.endswith(".near.glb"):
            path = os.path.join(folder, file)
            bpy.ops.import_scene.gltf(filepath=path)
            attach_textures(path, textures, swap)
    for obj in bpy.data.objects:
        base = obj.name.split(".")[0]
        if base.endswith(("_LOD1", "_LOD2")):
            obj.hide_render = True
    device = setup_render()
    log(f"rendering on {device}")
    setup_light(root)
    add_floor()

    armature = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    bpy.context.view_layer.update()

    def joint(bone):
        return armature.matrix_world @ armature.data.bones[bone].head_local

    head = joint("head")
    eyes = (joint("eye_l") + joint("eye_r")) / 2.0
    mouth = teeth_centre()
    face = Vector((0.0, eyes.y, (eyes.z + mouth.z) / 2.0))
    skull = Vector((0.0, head.y + 0.02, eyes.z + 0.01))
    hand = joint("hand_r").lerp(joint("middle_03_r"), 0.5)
    height = max(
        (o.matrix_world @ Vector(c)).z
        for o in bpy.data.objects
        if o.type == "MESH" and not o.hide_render
        for c in o.bound_box
    )
    # The character faces -Y; its left is +X.
    return {
        "01_front": (face + Vector((0.0, -0.85, 0.0)), face + Vector((0.0, 0.0, 0.02)), 85),
        "02_three_quarter": (face + Vector((0.58, -0.62, 0.02)), face + Vector((0.0, 0.0, 0.02)), 85),
        "03_profile": (skull + Vector((0.85, 0.0, -0.03)), skull + Vector((0.0, -0.03, -0.03)), 85),
        "04_back_of_head": (skull + Vector((0.0, 0.85, 0.0)), skull + Vector((0.0, 0.0, -0.02)), 85),
        "05_eyes": (eyes + Vector((0.02, -0.3, 0.0)), eyes, 110),
        "06_mouth_and_beard": (mouth + Vector((0.05, -0.26, -0.005)), mouth + Vector((0.0, 0.01, -0.01)), 100),
        "07_hairline": (eyes + Vector((0.12, -0.3, 0.2)), eyes + Vector((0.0, 0.0, 0.075)), 100),
        "08_hand": (hand + Vector((-0.3, -0.5, 0.2)), hand, 85),
        "09_full_body": (Vector((0.9, -3.4, height * 0.55)), Vector((0.0, 0.0, height * 0.5)), 60),
        # Not part of the review set: head, neck and shoulders, for sheets.
        "bust": (face + Vector((0.5, -1.05, 0.0)), face + Vector((0.0, 0.0, -0.1)), 60),
    }


def shoot(view, path):
    """Renders one view (camera position, target, lens) to a file."""
    position, target, lens = view
    camera = camera_at(position, target, lens)
    bpy.context.scene.render.filepath = path
    bpy.ops.render.render(write_still=True)
    bpy.data.objects.remove(camera)


def main():
    arguments = sys.argv[sys.argv.index("--") + 1 :]
    preset_path, root, out_dir = arguments[:3]
    # Optional: picture size, samples and variants, for a quick look.
    global SIZE, SAMPLES
    if len(arguments) > 3:
        SIZE = int(arguments[3])
    if len(arguments) > 4:
        SAMPLES = int(arguments[4])
    with open(preset_path, encoding="utf-8") as handle:
        preset = json.load(handle)
    os.makedirs(out_dir, exist_ok=True)

    views = stage(root, preset)
    variants = arguments[5].split(",") if len(arguments) > 5 else ["plain", "sss"]
    for variant in variants:
        subsurface(variant == "sss")
        if variant == "sss":
            close_skin()
        for view, placement in views.items():
            if view[:2].isdigit():
                shoot(placement, os.path.join(out_dir, f"{view}_{variant}.png"))
                log(f"{view}_{variant}")


if __name__ == "__main__":
    main()
