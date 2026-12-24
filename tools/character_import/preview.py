# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Stills of a converted character, rendered by Blender without the game.

Run by `tools/character_import/run.py preview`:

    blender --background --factory-startup --python preview.py -- \
        <characters/name.json> <repo root> <out dir>

Loads the part files the converter wrote, gives their materials the PNG
maps they name (from `assets/source/characters/<name>/textures/`), and
renders the views listed in `VIEWS` at each level of detail asked for. The
pictures show what the files hold, in their rest pose, under a plain grey
sky: they are for checking the conversion, not the engine's lighting.
"""

import json
import math
import os
import sys

import bpy
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import glb as gltf  # noqa: E402

# name -> (what is drawn, level, camera target height as a share of the
# body's height, distance in body heights, turn about the body in degrees).
# What is drawn: "dressed" (garments on, the skin under them off),
# "bare" (no garments, briefs on).
VIEWS = {
    "front": ("dressed", 0, 0.5, 2.3, 0.0),
    "back": ("dressed", 0, 0.5, 2.3, 180.0),
    "side": ("dressed", 0, 0.5, 2.3, 90.0),
    "face": ("dressed", 0, 0.925, 0.42, 12.0),
    "bare_front": ("bare", 0, 0.5, 2.3, 0.0),
    "bare_back": ("bare", 0, 0.5, 2.3, 180.0),
    "lod1_front": ("dressed", 1, 0.5, 2.3, 0.0),
    "lod1_chest": ("bare", 1, 0.8, 0.5, 0.0),
    "lod2_front": ("dressed", 2, 0.5, 2.3, 0.0),
    "sweater": ("dressed", 0, 0.72, 0.55, 20.0),
    "sweater_back": ("dressed", 0, 0.72, 0.55, 200.0),
    "trousers": ("dressed", 0, 0.42, 0.6, 20.0),
    "trousers_back": ("dressed", 0, 0.42, 0.6, 200.0),
    "fly": ("dressed", 0, 0.44, 0.28, 10.0),
    "boots": ("dressed", 0, 0.06, 0.55, 35.0),
    "lod1_sweater": ("dressed", 1, 0.72, 0.55, 20.0),
    "lod1_boots": ("dressed", 1, 0.06, 0.55, 35.0),
}


def image(path, colour):
    found = bpy.data.images.load(path, check_existing=True)
    found.colorspace_settings.name = "sRGB" if colour else "Non-Color"
    return found


def shade(material, entry, texture_dirs, coloured):
    """Rebuilds a material from what the part file says about it."""
    material.use_nodes = True
    nodes, links = material.node_tree.nodes, material.node_tree.links
    nodes.clear()
    out = nodes.new("ShaderNodeOutputMaterial")
    bsdf = nodes.new("ShaderNodeBsdfPrincipled")
    links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    pbr = entry.get("pbrMetallicRoughness", {})
    factor = pbr.get("baseColorFactor", [1.0, 1.0, 1.0, 1.0])
    bsdf.inputs["Roughness"].default_value = pbr.get("roughnessFactor", 1.0)
    bsdf.inputs["Metallic"].default_value = pbr.get("metallicFactor", 0.0)
    maps = entry.get("extras", {})

    def texture(key, colour):
        stem = maps.get(key)
        for folder in texture_dirs:
            path = os.path.join(folder, f"{stem}.png")
            if stem and os.path.isfile(path):
                node = nodes.new("ShaderNodeTexImage")
                node.image = image(path, colour)
                return node
        return None

    # Base colour: the factor, times the map, times the vertex colour.
    tint = nodes.new("ShaderNodeRGB")
    tint.outputs[0].default_value = factor
    colour, alpha = tint.outputs[0], None
    base = texture("base_color", True)
    vertex = nodes.new("ShaderNodeVertexColor")
    for source in (base, vertex if coloured else None):
        if source is None:
            continue
        mix = nodes.new("ShaderNodeMixRGB")
        mix.blend_type = "MULTIPLY"
        mix.inputs["Fac"].default_value = 1.0
        links.new(colour, mix.inputs["Color1"])
        links.new(source.outputs["Color"], mix.inputs["Color2"])
        colour = mix.outputs["Color"]
    links.new(colour, bsdf.inputs["Base Color"])
    if entry.get("alphaMode") in ("BLEND", "MASK"):
        for source in (base, vertex if coloured else None):
            if source is None:
                continue
            if alpha is None:
                alpha = source.outputs["Alpha"]
                continue
            both = nodes.new("ShaderNodeMath")
            both.operation = "MULTIPLY"
            links.new(alpha, both.inputs[0])
            links.new(source.outputs["Alpha"], both.inputs[1])
            alpha = both.outputs[0]
        if alpha is not None:
            links.new(alpha, bsdf.inputs["Alpha"])
    orm = texture("orm", False)
    if orm is not None:
        split = nodes.new("ShaderNodeSeparateColor")
        links.new(orm.outputs["Color"], split.inputs["Color"])
        links.new(split.outputs["Green"], bsdf.inputs["Roughness"])
        links.new(split.outputs["Blue"], bsdf.inputs["Metallic"])
    normal = texture("normal", False)
    if normal is not None:
        # The files' normal maps are green-down (`bake.py`), Blender's
        # green-up.
        apart = nodes.new("ShaderNodeSeparateColor")
        links.new(normal.outputs["Color"], apart.inputs["Color"])
        over = nodes.new("ShaderNodeMath")
        over.operation = "SUBTRACT"
        over.inputs[0].default_value = 1.0
        links.new(apart.outputs["Green"], over.inputs[1])
        together = nodes.new("ShaderNodeCombineColor")
        links.new(apart.outputs["Red"], together.inputs["Red"])
        links.new(over.outputs[0], together.inputs["Green"])
        links.new(apart.outputs["Blue"], together.inputs["Blue"])
        bump = nodes.new("ShaderNodeNormalMap")
        links.new(together.outputs[0], bump.inputs["Color"])
        links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    material.use_backface_culling = not entry.get("doubleSided", False)


def load(path, texture_dirs):
    """Imports a part file; returns its mesh objects by node name."""
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=path)
    entries = {entry["name"]: entry for entry in gltf.Glb(path).doc.get("materials", [])}
    found = {}
    for obj in set(bpy.data.objects) - before:
        if obj.type == "ARMATURE":
            # As the file holds it: the body's `stand` clip is not played.
            obj.animation_data_clear()
            obj.data.pose_position = "REST"
        if obj.type != "MESH":
            continue
        found[obj.name.split(".")[0]] = obj
        for slot in obj.material_slots:
            entry = entries.get(slot.material.name.split(".")[0])
            if entry is not None and "wormwood_shaded" not in slot.material:
                shade(slot.material, entry, texture_dirs, bool(obj.data.color_attributes))
                slot.material["wormwood_shaded"] = True
    return found


def main():
    arguments = sys.argv[sys.argv.index("--") + 1 :]
    spec_path, root, out_dir = arguments[:3]
    wanted = arguments[3:] or list(VIEWS)
    with open(spec_path, encoding="utf-8") as handle:
        spec = json.load(handle)
    name = spec["name"]
    model_dir = os.path.join(root, "assets", "models", "characters", name)
    texture_dirs = [os.path.join(root, "assets", "source", "characters", name, "textures")]
    os.makedirs(out_dir, exist_ok=True)

    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    objects = {}
    garments = set()
    for file in sorted(os.listdir(model_dir)):
        if not file.endswith(".glb"):
            continue
        part = file.split(".")[0]
        for node, obj in load(os.path.join(model_dir, file), texture_dirs).items():
            objects[node] = obj
            if part not in ("body", "head", "brows", "hair"):
                garments.add(node)
    height = max((obj.matrix_world @ Vector(corner)).z for obj in objects.values() for corner in obj.bound_box)

    world = bpy.data.worlds.new("sky")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.55, 0.58, 0.62, 1.0)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.9
    scene.world = world
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy = 2.2
    sun.data.angle = math.radians(12.0)
    sun.rotation_euler = (math.radians(55.0), 0.0, math.radians(35.0))
    scene.collection.objects.link(sun)
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    camera.data.lens = 85.0
    scene.collection.objects.link(camera)
    scene.camera = camera
    scene.render.engine = "BLENDER_EEVEE_NEXT"
    scene.render.resolution_x, scene.render.resolution_y = 1080, 1620
    scene.render.image_settings.file_format = "PNG"
    scene.view_settings.view_transform = "Standard"

    for view in wanted:
        what, level, target, distance, turn = VIEWS[view]
        for node, obj in objects.items():
            part, _, lod = node.rpartition("_LOD")
            shown = lod == str(level)
            if node in garments:
                shown = shown and what == "dressed"
            elif "_under" in part:
                shown = shown and (what == "bare" or not garments)
            elif part == "Briefs":
                shown = shown and (what == "bare" or not garments)
            obj.hide_render = not shown
        at = Vector((0.0, 0.0, height * target))
        angle = math.radians(turn)
        # The files face +Z in glTF, which is -Y in Blender.
        camera.location = at + Vector((math.sin(angle), -math.cos(angle), 0.0)) * height * distance
        camera.rotation_euler = (at - camera.location).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(out_dir, f"{name}_{view}.png")
        bpy.ops.render.render(write_still=True)
        print(f"[character_import] {scene.render.filepath}", flush=True)


if __name__ == "__main__":
    main()
