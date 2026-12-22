# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes everything of a built MetaHuman character that can leave Unreal.

Run inside the Unreal editor's Python:

    UnrealEditor.exe <project>
        -ExecutePythonScript="<this file> <preset.json> <output folder> <report.json>"

(`tools/metahuman/run.py` does this; the editor opens, runs the script and
closes by itself.) Output layout under the folder:

    dcc/        MetaHuman DCC export: head.dna, body.dna, maps, manifest
    dna/        DNA export (head and body .dna files)
    meshes/     skeletal and static meshes of the built character, as FBX
    textures/   textures of the built character, as PNG (EXR or TGA if not)
    grooms/<slot>/   card and helmet meshes (FBX) and atlases of each groom

The report lists every file written and, for hair, exactly what could and
could not be exported.
"""

import os
import sys

import unreal

sys.path.insert(0, os.path.dirname(os.path.abspath(sys.argv[0])))

import common  # noqa: E402

TEXTURE_EXTENSIONS = ("png", "exr", "tga")


def export_asset(asset, filename):
    """Exports one asset with the editor's own exporter for the extension."""
    os.makedirs(os.path.dirname(filename), exist_ok=True)
    task = unreal.AssetExportTask()
    task.object = asset
    task.filename = filename
    task.automated = True
    task.prompt = False
    task.replace_identical = True
    if filename.lower().endswith(".fbx"):
        options = unreal.FbxExportOption()
        options.level_of_detail = True
        options.collision = False
        options.vertex_color = True
        options.export_morph_targets = True
        options.export_preview_mesh = False
        task.options = options
    ok = bool(unreal.Exporter.run_asset_export_task(task))
    return ok and os.path.exists(filename)


def export_texture(texture, folder):
    for extension in TEXTURE_EXTENSIONS:
        filename = os.path.join(folder, f"{texture.get_name()}.{extension}")
        if export_asset(texture, filename):
            return filename
    return None


def assets_under(path):
    registry = unreal.AssetRegistryHelpers.get_asset_registry()
    registry.scan_paths_synchronous([path], True)
    return registry.get_assets_by_path(path, recursive=True)


def class_name(asset_data):
    return str(asset_data.asset_class_path.asset_name)


def export_tree(path, folder, written, skipped):
    """Exports every mesh and texture under a content path."""
    for data in assets_under(path):
        kind = class_name(data)
        relative = str(data.package_name)[len(path) :].strip("/")
        target = os.path.join(folder, os.path.dirname(relative))
        if kind in ("SkeletalMesh", "StaticMesh"):
            asset = data.get_asset()
            filename = os.path.join(target, f"{asset.get_name()}.fbx")
            if export_asset(asset, filename):
                written.append(filename)
            else:
                skipped.append({"asset": str(data.package_name), "class": kind})
        elif kind in ("Texture2D", "Texture2DArray"):
            filename = export_texture(data.get_asset(), target)
            if filename:
                written.append(filename)
            else:
                skipped.append({"asset": str(data.package_name), "class": kind})
        else:
            skipped.append({"asset": str(data.package_name), "class": kind})


def groom_assets_of(wardrobe_item_path):
    """Finds the groom assets a wardrobe item leads to, through its binding."""
    registry = unreal.AssetRegistryHelpers.get_asset_registry()
    options = unreal.AssetRegistryDependencyOptions(
        include_soft_package_references=True,
        include_hard_package_references=True,
        include_searchable_names=False,
        include_soft_management_references=False,
        include_hard_management_references=False,
    )
    found = []
    seen = set()
    queue = [wardrobe_item_path]
    depth = {wardrobe_item_path: 0}
    while queue:
        package = queue.pop(0)
        for dependency in registry.get_dependencies(package, options) or []:
            name = str(dependency)
            if name in seen or "/Grooms/" not in name:
                continue
            seen.add(name)
            depth[name] = depth[package] + 1
            if depth[name] < 3:
                queue.append(name)
            for data in registry.get_assets_by_package_name(name):
                if class_name(data) == "GroomAsset":
                    found.append(data)
    return found


def export_groom(slot, groom_data, folder, report):
    """Exports the cards, meshes and atlases of one groom asset."""
    groom = groom_data.get_asset()
    entry = {
        "groom": str(groom_data.package_name),
        "cards": [],
        "meshes": [],
        "textures": [],
        "strands_alembic": None,
        "failed": [],
    }

    def mesh(asset, kind, lod):
        if asset is None:
            return
        filename = os.path.join(folder, f"{asset.get_name()}.fbx")
        if export_asset(asset, filename):
            entry[kind].append({"file": filename, "lod": lod})
        else:
            entry["failed"].append(asset.get_path_name())

    def textures(owner):
        description = owner.get_editor_property("textures")
        for texture in description.get_editor_property("textures"):
            if texture is None:
                continue
            filename = export_texture(texture, folder)
            if filename and filename not in entry["textures"]:
                entry["textures"].append(filename)
            elif not filename:
                entry["failed"].append(texture.get_path_name())

    for cards in groom.hair_groups_cards:
        mesh(cards.get_editor_property("imported_mesh"), "cards", int(cards.get_editor_property("lod_index")))
        textures(cards)
    for meshes in groom.hair_groups_meshes:
        mesh(meshes.get_editor_property("imported_mesh"), "meshes", int(meshes.get_editor_property("lod_index")))
        textures(meshes)

    # The strand groom itself: the engine has groom importers but no groom
    # exporter. Try anyway and record what happens.
    alembic = os.path.join(folder, f"{groom.get_name()}.abc")
    entry["strands_alembic"] = alembic if export_asset(groom, alembic) else None
    report[slot] = entry


def main():
    preset_path, output, report_path = common.script_arguments(3)
    preset = common.load_preset(preset_path)
    name = preset["name"]
    report = {
        "preset": name,
        "engine": unreal.SystemLibrary.get_engine_version(),
        "steps": [],
        "written": [],
        "skipped": [],
        "hair": {},
        "ok": False,
    }
    library = unreal.MetaHumanCharacterExportBlueprintLibrary
    export_path = f"{preset['asset']['build_path']}/Export"
    try:
        character = unreal.load_asset(common.character_object_path(preset))
        if character is None:
            raise RuntimeError("the character does not exist; run the build stage first")
        with common.editing(character):

            def dcc():
                parameters = unreal.MetaHumanDCCExportParams()
                parameters.external_path = os.path.join(output, "dcc")
                parameters.bake_make_up = False
                parameters.compress_in_zip_file = False
                library.export_dcc(character, parameters)
                return parameters.external_path

            def dna():
                parameters = unreal.MetaHumanDNAExportParams()
                parameters.external_path = os.path.join(output, "dna")
                parameters.dna_head = True
                parameters.dna_body = True
                os.makedirs(parameters.external_path, exist_ok=True)
                library.export_dna(character, parameters)
                return parameters.external_path

            def geometry():
                parameters = unreal.MetaHumanGeometryExportParams()
                parameters.project_path = f"{export_path}/Geometry"
                parameters.head_skeletal_mesh = True
                parameters.body_skeletal_mesh = True
                parameters.full_body_skeletal_mesh = True
                parameters.overwrite_existing_assets = True
                library.export_geometry(character, parameters)
                return parameters.project_path

            def materials():
                parameters = unreal.MetaHumanMaterialsExportParams()
                parameters.project_path = f"{export_path}/Materials"
                parameters.apply_as_overrides = False
                library.export_materials(character, parameters)
                return parameters.project_path

            common.step(report, "dcc export", dcc)
            common.step(report, "dna export", dna)
            common.step(report, "geometry export", geometry)
            common.step(report, "materials export", materials)
        common.save_all()

        common.step(
            report,
            "built assets",
            lambda: export_tree(
                preset["asset"]["build_path"],
                os.path.join(output, "built"),
                report["written"],
                report["skipped"],
            ),
        )

        def grooms():
            for slot, groom in preset["grooms"].items():
                relative = groom["item"]
                found = groom_assets_of(f"{common.GROOM_ROOT}/{relative}")
                if not found:
                    report["hair"][slot] = {"groom": None}
                for data in found:
                    export_groom(slot, data, os.path.join(output, "grooms", slot), report["hair"])

        common.step(report, "grooms", grooms)

        for folder in ("dcc", "dna"):
            for directory, _, files in os.walk(os.path.join(output, folder)):
                report["written"].extend(os.path.join(directory, file) for file in files)
        report["ok"] = True
    finally:
        report["written"] = [
            {"file": path.replace("\\", "/"), "bytes": os.path.getsize(path)}
            for path in sorted(set(report["written"]))
            if os.path.exists(path)
        ]
        common.write_report(report_path, report)


main()
