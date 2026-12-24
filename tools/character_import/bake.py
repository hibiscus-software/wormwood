# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Bakes what a heavy mesh looks like into the maps of a light one.

A garment arrives as hundreds of thousands of triangles in several
materials: cloth with tiled weave maps, and every stitch, button and patch
modelled. The engine draws a few thousand triangles of it in one material.
What the triangles no longer show is baked here into three maps laid out
for the light mesh alone: base colour, normal, and occlusion, roughness and
metallic packed as the engine wants them.

Cycles does the baking, from the heavy mesh onto the light one along the
light one's normals. The heavy mesh's materials are rebuilt from the
source file's own (maps, factors, vertex colours, texture transforms);
colour and the packed map are baked as emission, so nothing of the
lighting gets into them.

Normal maps. The source's cloth maps are stored green-up (their slopes
only add up to a surface that way), which is what Blender expects, and so
is what Blender bakes. The engine's character files, like the source's
skin maps, are green-down with the bitangent along the layout's rows
(`mesh.Mesh.compute_tangents`), so the baked map's green is turned over on
the way out and the tangents written to match.

Runs inside Blender (bpy).
"""

import math
import os
import tempfile

import bpy
import numpy as np

import mesh as meshes
import textures

UV = "UVMap"
COLOUR = "Col"
# A baked normal leaning further from its surface than this (the cosine)
# came from the wrong side of some other cloth.
BACKWARD = 0.2


def _up(uv):
    """glTF's texture coordinates (origin top left) as Blender's (bottom
    left), and back."""
    return np.stack([uv[:, 0], 1.0 - uv[:, 1]], axis=1)


def _object(name, mesh, uv=None, colour=None):
    """A Blender object of a `Mesh`, vertex for vertex."""
    data = bpy.data.meshes.new(name)
    tri = mesh.triangles.astype(np.int32)
    data.vertices.add(len(mesh))
    data.vertices.foreach_set("co", mesh.positions.astype(np.float32).ravel())
    data.loops.add(tri.size)
    data.loops.foreach_set("vertex_index", tri.ravel())
    data.polygons.add(len(tri))
    data.polygons.foreach_set("loop_start", np.arange(len(tri), dtype=np.int32) * 3)
    data.polygons.foreach_set("loop_total", np.full(len(tri), 3, dtype=np.int32))
    data.update(calc_edges=True)
    data.polygons.foreach_set("use_smooth", np.ones(len(tri), dtype=bool))
    if mesh.normals is not None:
        normals = mesh.normals.astype(np.float64)
        normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1e-12)
        data.normals_split_custom_set_from_vertices(normals.tolist())
    if uv is not None:
        layer = data.uv_layers.new(name=UV)
        layer.uv.foreach_set("vector", uv[tri.ravel()].astype(np.float32).ravel())
    if colour is not None:
        attribute = data.color_attributes.new(COLOUR, "FLOAT_COLOR", "POINT")
        attribute.data.foreach_set("color", colour.astype(np.float32).ravel())
    obj = bpy.data.objects.new(name, data)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def _remove(obj):
    data = obj.data
    bpy.data.objects.remove(obj)
    bpy.data.meshes.remove(data)


def _only(obj, others=()):
    """Makes `obj` the active object, selected with `others` alone."""
    bpy.context.view_layer.update()
    for other in bpy.context.scene.objects:
        other.select_set(False)
    for other in others:
        other.select_set(True)
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj


def unwrap(mesh, margin):
    """Gives a mesh a texture layout of its own: one atlas, nothing over
    anything else, every piece at the same scale for its size on the
    surface, the pieces `margin` (a share of the atlas) apart. Returns
    the mesh with a vertex for every place in the layout a point has.

    The pieces are Blender's: faces that look much the same way go
    together (smart projection), and each piece is then flattened with as
    little stretch as it allows. The source's own layout is of no use
    here: it is of the cloth as cut, and a reduced triangle that bridges
    a fold or a seam has no sound place in it.
    """
    obj = _object("unwrap", mesh)
    obj.data.uv_layers.new(name=UV)
    _only(obj)
    bpy.context.scene.tool_settings.use_uv_select_sync = True
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(66.0), island_margin=0.0, area_weight=0.0)
    bpy.ops.uv.seams_from_islands(mark_seams=True, mark_sharp=False)
    bpy.ops.uv.unwrap(method="ANGLE_BASED", fill_holes=True, correct_aspect=True, margin=0.001)
    bpy.ops.uv.average_islands_scale()
    bpy.ops.uv.pack_islands(rotate=True, margin_method="FRACTION", margin=margin, shape_method="CONCAVE")
    bpy.ops.object.mode_set(mode="OBJECT")
    loops = np.zeros(mesh.triangles.size * 2, dtype=np.float32)
    obj.data.uv_layers[UV].uv.foreach_get("vector", loops)
    _remove(obj)
    uv = _up(loops.reshape(-1, 2).astype(np.float64))
    corners = np.concatenate([mesh.triangles.reshape(-1, 1).astype(np.float64), np.round(uv, 6)], axis=1)
    rows, corner = np.unique(corners, axis=0, return_inverse=True)
    out = mesh.take_vertices(rows[:, 0].astype(np.int64), corner.reshape(-1, 3))
    out.uv = rows[:, 1:].astype(np.float32)
    return out


def with_tangents(mesh):
    """`mesh` with the tangents its baked normal map is in: Blender's own,
    which the bake uses, with the sign turned to go with a map whose green
    is turned over (see the module's notes). A vertex whose corners differ
    in the sign is two vertices."""
    obj = _object("tangents", mesh, _up(mesh.uv.astype(np.float64)))
    data = obj.data
    data.calc_tangents(uvmap=UV)
    tangent = np.zeros(len(data.loops) * 3, dtype=np.float32)
    data.loops.foreach_get("tangent", tangent)
    sign = np.zeros(len(data.loops), dtype=np.float32)
    data.loops.foreach_get("bitangent_sign", sign)
    data.free_tangents()
    _remove(obj)
    corner = mesh.triangles.ravel().astype(np.int64)
    key = corner * 2 + (sign > 0.0)
    rows, new_corner = np.unique(key, return_inverse=True)
    summed = np.zeros((len(rows), 3))
    np.add.at(summed, new_corner, tangent.reshape(-1, 3).astype(np.float64))
    out = mesh.take_vertices(rows // 2, new_corner.reshape(-1, 3))
    normal = out.normals.astype(np.float64)
    summed -= normal * (summed * normal).sum(axis=1, keepdims=True)
    length = np.linalg.norm(summed, axis=1, keepdims=True)
    spare = np.cross(normal, np.where(np.abs(normal[:, :1]) < 0.9, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]))
    spare /= np.maximum(np.linalg.norm(spare, axis=1, keepdims=True), 1e-20)
    summed = np.where(length > 1e-9, summed / np.maximum(length, 1e-9), spare)
    turned = np.where(rows % 2 == 1, -1.0, 1.0)
    out.tangents = np.concatenate([summed, turned[:, None]], axis=1).astype(np.float32)
    return out


class Sources:
    """The images of a source file, for Blender's materials."""

    def __init__(self, glb):
        self.glb = glb
        self.folder = tempfile.mkdtemp(prefix="character_import_")
        self.loaded = {}

    def image(self, texture, colour, flatten=1.0):
        """The image of a texture, as colour or as data; a normal map with
        its strength worked in (`flatten`)."""
        key = (texture, colour, flatten)
        if key not in self.loaded:
            path = os.path.join(self.folder, f"{texture}_{len(self.loaded)}.png")
            if flatten != 1.0:
                textures.flattened_normal(self.glb, texture, flatten, path)
            else:
                data, kind = self.glb.image(texture)
                if kind != "image/png":
                    raise SystemExit(f"{self.glb.path}: texture {texture} is {kind}, a PNG was expected")
                with open(path, "wb") as handle:
                    handle.write(data)
            image = bpy.data.images.load(path)
            image.colorspace_settings.name = "sRGB" if colour else "Non-Color"
            self.loaded[key] = image
        return self.loaded[key]

    def close(self):
        for image in self.loaded.values():
            path = image.filepath_raw
            bpy.data.images.remove(image)
            if os.path.isfile(path):
                os.remove(path)
        self.loaded = {}
        if os.path.isdir(self.folder) and not os.listdir(self.folder):
            os.rmdir(self.folder)


def transform_of(material):
    """(scale, offset) of the one `KHR_texture_transform` a material's
    maps share: the layout is moved by it once, for all of them."""
    pbr = material.get("pbrMetallicRoughness", {})
    found = []
    for info in (
        pbr.get("baseColorTexture"),
        pbr.get("metallicRoughnessTexture"),
        material.get("normalTexture"),
        material.get("occlusionTexture"),
    ):
        if info is None:
            continue
        if info.get("texCoord", 0) != 0:
            raise SystemExit(f"material {material.get('name')!r} uses a second texture layout")
        moved = info.get("extensions", {}).get("KHR_texture_transform", {})
        if moved.get("rotation", 0.0) != 0.0:
            raise SystemExit(f"material {material.get('name')!r} turns its texture layout")
        found.append((tuple(moved.get("scale", (1.0, 1.0))), tuple(moved.get("offset", (0.0, 0.0)))))
    if len(set(found)) > 1:
        raise SystemExit(f"the maps of material {material.get('name')!r} are laid out differently")
    return found[0] if found else ((1.0, 1.0), (0.0, 0.0))


def _new_material(name):
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    tree = material.node_tree
    tree.nodes.clear()
    return material, tree, tree.nodes.new("ShaderNodeOutputMaterial")


def _glow(tree, out, colour):
    glow = tree.nodes.new("ShaderNodeEmission")
    tree.links.new(colour, glow.inputs["Color"])
    tree.links.new(glow.outputs[0], out.inputs["Surface"])


def _texture(tree, image):
    node = tree.nodes.new("ShaderNodeTexImage")
    node.image = image
    return node


def _materials(source, sources, has_uv, has_colour):
    """The three materials a heavy mesh is baked with, from its material
    in the source file: (colour, packed, normal)."""
    pbr = source.get("pbrMetallicRoughness", {})
    name = source.get("name", "material")

    def info(found):
        return found if has_uv else None

    # Base colour: the map, its factor and the vertex colours, multiplied.
    colour, tree, out = _new_material(f"{name} colour")
    factor = tree.nodes.new("ShaderNodeRGB")
    factor.outputs[0].default_value = [float(v) for v in pbr.get("baseColorFactor", (1.0, 1.0, 1.0, 1.0))]
    value = factor.outputs[0]

    def times(first, second):
        node = tree.nodes.new("ShaderNodeVectorMath")
        node.operation = "MULTIPLY"
        tree.links.new(first, node.inputs[0])
        tree.links.new(second, node.inputs[1])
        return node.outputs[0]

    if info(pbr.get("baseColorTexture")):
        value = times(value, _texture(tree, sources.image(pbr["baseColorTexture"]["index"], True)).outputs["Color"])
    if has_colour:
        painted = tree.nodes.new("ShaderNodeVertexColor")
        painted.layer_name = COLOUR
        value = times(value, painted.outputs["Color"])
    _glow(tree, out, value)

    # Occlusion, roughness and metallic in red, green and blue.
    packed, tree, out = _new_material(f"{name} packed")
    together = tree.nodes.new("ShaderNodeCombineColor")
    together.inputs["Red"].default_value = 1.0
    together.inputs["Green"].default_value = float(pbr.get("roughnessFactor", 1.0))
    together.inputs["Blue"].default_value = float(pbr.get("metallicFactor", 1.0))

    def channel(texture, name, factor):
        apart = tree.nodes.new("ShaderNodeSeparateColor")
        tree.links.new(texture.outputs["Color"], apart.inputs[0])
        scaled = tree.nodes.new("ShaderNodeMath")
        scaled.operation = "MULTIPLY"
        tree.links.new(apart.outputs[name], scaled.inputs[0])
        scaled.inputs[1].default_value = factor
        tree.links.new(scaled.outputs[0], together.inputs[name])

    if info(pbr.get("metallicRoughnessTexture")):
        texture = _texture(tree, sources.image(pbr["metallicRoughnessTexture"]["index"], False))
        channel(texture, "Green", float(pbr.get("roughnessFactor", 1.0)))
        channel(texture, "Blue", float(pbr.get("metallicFactor", 1.0)))
    if info(source.get("occlusionTexture")):
        texture = _texture(tree, sources.image(source["occlusionTexture"]["index"], False))
        channel(texture, "Red", 1.0)
    _glow(tree, out, together.outputs[0])

    # The surface's direction: its own, turned by its normal map.
    normal, tree, out = _new_material(f"{name} normal")
    surface = tree.nodes.new("ShaderNodeBsdfPrincipled")
    tree.links.new(surface.outputs[0], out.inputs["Surface"])
    if info(source.get("normalTexture")):
        found = source["normalTexture"]
        texture = _texture(tree, sources.image(found["index"], False, float(found.get("scale", 1.0))))
        turn = tree.nodes.new("ShaderNodeNormalMap")
        turn.space = "TANGENT"
        turn.uv_map = UV
        tree.links.new(texture.outputs["Color"], turn.inputs["Color"])
        tree.links.new(turn.outputs["Normal"], surface.inputs["Normal"])
    return colour, packed, normal


def _srgb(linear):
    linear = np.clip(linear, 0.0, 1.0)
    return np.where(linear <= 0.0031308, linear * 12.92, 1.055 * np.power(linear, 1.0 / 2.4) - 0.055)


def bake(low, high, sources, size, extrusion, reach, samples, log):
    """Bakes the heavy meshes `high`, [(Mesh, source material), ...], onto
    `low`. Returns {"BaseColor", "ORM", "Normal"}: (size, size, 3) arrays
    as `textures.save` takes them, every texel filled (`textures.padded`),
    and the share of the atlas that the low mesh's layout fills.

    `extrusion`: how far outside the low mesh the search for the heavy one
    starts; `reach`: how far it goes from there.
    """
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = samples
    scene.cycles.use_adaptive_sampling = False
    scene.cycles.use_denoising = False

    made = []
    passes = [[], [], []]
    for part, source in high:
        (scale, offset) = transform_of(source)
        uv = None
        if part.uv is not None:
            uv = _up(part.uv.astype(np.float64) * np.array(scale) + np.array(offset))
        obj = _object("high", part, uv, part.colour)
        materials = _materials(source, sources, uv is not None, part.colour is not None)
        obj.data.materials.append(materials[0])
        made.append(obj)
        for index, material in enumerate(materials):
            passes[index].append(material)

    target = _object("low", low, _up(low.uv.astype(np.float64)))
    material, tree, out = _new_material("low")
    surface = tree.nodes.new("ShaderNodeBsdfPrincipled")
    tree.links.new(surface.outputs[0], out.inputs["Surface"])
    canvas = tree.nodes.new("ShaderNodeTexImage")
    tree.nodes.active = canvas
    target.data.materials.append(material)
    _only(target, made)

    raw = {}
    for index, (name, kind) in enumerate((("BaseColor", "EMIT"), ("ORM", "EMIT"), ("Normal", "NORMAL"))):
        for obj, own in zip(made, passes[index]):
            obj.data.materials[0] = own
        image = bpy.data.images.new(f"bake {name}", size, size, alpha=True, float_buffer=True, is_data=True)
        canvas.image = image
        bpy.ops.object.bake(
            type=kind,
            use_selected_to_active=True,
            cage_extrusion=extrusion,
            max_ray_distance=reach,
            margin=0,
            use_clear=True,
            target="IMAGE_TEXTURES",
            save_mode="INTERNAL",
            normal_space="TANGENT",
        )
        pixels = np.empty(size * size * 4, dtype=np.float32)
        image.pixels.foreach_get(pixels)
        raw[name] = pixels.reshape(size, size, 4)
        bpy.data.images.remove(image)
        log(f"    baked {name}")

    # The texels that found the heavy mesh. Blender marks none: the rest
    # is left black, which no baked texel of the packed map is (nothing
    # here has no roughness at all).
    painted = raw["ORM"][:, :, :3].sum(axis=2) > 1e-6
    # A ray in a tight fold (between the trousers' legs) can strike the
    # cloth across it from behind, and brings back a normal that points
    # into the surface. Those texels take their neighbours' instead.
    painted &= raw["Normal"][:, :, 2] * 2.0 - 1.0 > BACKWARD
    covered = float(painted.mean())
    found = {}
    for name, pixels in raw.items():
        pixels[:, :, 3] = painted
        filled = textures.padded(pixels)
        if name == "BaseColor":
            filled = _srgb(filled)
        elif name == "Normal":
            normal = filled * 2.0 - 1.0
            normal /= np.maximum(np.linalg.norm(normal, axis=2, keepdims=True), 1e-6)
            normal[:, :, 1] *= -1.0
            filled = normal * 0.5 + 0.5
        found[name] = np.clip(filled, 0.0, 1.0).astype(np.float32)

    for obj in made + [target]:
        _remove(obj)
    for group in passes + [[material]]:
        for each in group:
            bpy.data.materials.remove(each)
    return found, covered
