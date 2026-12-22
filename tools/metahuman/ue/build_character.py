# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Creates and builds one MetaHuman character from a preset file.

Run inside the Unreal editor's Python:

    UnrealEditor.exe <project> -ExecutePythonScript="<this file> <preset.json> <report.json>"

(`tools/metahuman/run.py` does this.) It needs the full editor, not the
`-run=pythonscript` commandlet: the build ends with a material bake through
the TextureGraph plugin, which only starts where Slate and rendering exist.
The editor opens, runs the script and closes by itself.

Every value comes from the preset. The
character asset is deleted and created again on each run, so a run is a
rebuild. Texture download and auto-rigging call MetaHuman cloud services and
need the editor signed in to an Epic account.
"""

import os
import sys

import unreal

sys.path.insert(0, os.path.dirname(os.path.abspath(sys.argv[0])))

import common  # noqa: E402

# The three shape constraints run over their own symmetric ranges; the preset
# gives them as 0..1 the way Epic's MetaHuman Generator toolset does.
SHAPE_CONSTRAINTS = {
    "masculine_feminine": "Masculine/Feminine",
    "fat": "Fat",
    "muscularity": "Muscularity",
}


def create_character(preset):
    package = preset["asset"]["package_path"]
    name = preset["name"]
    object_path = common.character_object_path(preset)
    if unreal.EditorAssetLibrary.does_asset_exist(object_path):
        if not unreal.EditorAssetLibrary.delete_asset(object_path):
            raise RuntimeError(f"could not delete the existing {object_path}")
    base = preset.get("base")
    if base:
        # A complete head to start from: one of Epic's preset characters
        # (face shape, skin and eyes of its own). The preset's own sections
        # are applied over it.
        character = unreal.EditorAssetLibrary.duplicate_asset(base, f"{package}/{name}")
        if character is None:
            raise RuntimeError(f"could not copy {base} to {object_path}")
        return character
    character = unreal.AssetToolsHelpers.get_asset_tools().create_asset(
        asset_name=name,
        package_path=package,
        asset_class=unreal.MetaHumanCharacter,
        factory=unreal.new_object(type=unreal.MetaHumanCharacterFactoryNew),
    )
    if character is None:
        raise RuntimeError(f"could not create {object_path}")
    return character


def apply_body(system, character, body):
    constraints = system.get_body_constraints(character)
    by_name = {str(constraint.name): constraint for constraint in constraints}
    applied = {}

    def activate(name, target):
        constraint = by_name[name]
        low = float(constraint.min_measurement)
        high = float(constraint.max_measurement)
        constraint.is_active = True
        constraint.target_measurement = min(max(target, low), high)
        applied[name] = constraint.target_measurement

    activate("Height", float(body["height_cm"]))
    for key, name in SHAPE_CONSTRAINTS.items():
        if key in body:
            low = float(by_name[name].min_measurement)
            high = float(by_name[name].max_measurement)
            activate(name, low + (high - low) * float(body[key]))
    for name, centimetres in body.get("measurements", {}).items():
        activate(name, float(centimetres))

    system.set_body_constraints(character, list(by_name.values()))
    system.commit_body_state(character)
    # The Generator toolset does this after a body change to refit the neck.
    wrapper = getattr(unreal, "MetaHumanGeneratorSubsystemWrapper", None)
    if wrapper is not None:
        wrapper.reset_neck_to_body(character)

    measured = {
        str(constraint.name): round(float(constraint.target_measurement), 2)
        for constraint in system.get_body_constraints(character)
    }
    return {"requested": applied, "measured": measured}


def apply_face(system, character, face):
    # `face_evaluation_settings` (global delta, head scale) is read-only from
    # Python in 5.8.4, so the face is shaped through its landmarks only.
    applied = {}
    deltas = face.get("landmark_deltas", {})
    if deltas:
        indices = [int(index) for index in deltas]
        vectors = [unreal.Vector(*deltas[str(index)]) for index in indices]
        system.translate_face_landmarks(
            character=character, landmark_indices=indices, deltas=vectors
        )
        applied["landmarks_moved"] = len(indices)
    system.commit_face_state(character=character)
    return applied


def apply_skin(system, character, skin):
    applied = {}
    settings = character.skin_settings
    common.apply_struct(settings, skin, applied)
    character.preview_material_type = unreal.MetaHumanCharacterSkinPreviewMaterial.EDITABLE
    system.commit_skin_settings(character=character, skin_settings=settings)
    return applied


def apply_makeup(system, character, makeup):
    applied = {}
    settings = character.makeup_settings
    common.apply_struct(settings, makeup, applied)
    system.commit_makeup_settings(character=character, makeup_settings=settings)
    return applied


def apply_eyes(system, character, eyes):
    applied = {}
    settings = character.eyes_settings
    for side in ("eye_left", "eye_right"):
        eye = settings.get_editor_property(side)
        common.apply_struct(eye, eyes, applied, prefix=f"{side}.")
        settings.set_editor_property(side, eye)
    system.commit_eyes_settings(character=character, eyes_settings=settings)
    return applied


def select_grooms(character, grooms):
    """Adds the wardrobe items and selects them. Returns slot -> item key."""
    collection = character.internal_collection
    keys = {}
    for slot, groom in grooms.items():
        relative = groom["item"]
        leaf = relative.split("/")[-1]
        item = unreal.load_asset(f"{common.GROOM_ROOT}/{relative}.{leaf}")
        if item is None:
            raise RuntimeError(f"no wardrobe item {relative}")
        key = collection.try_add_item_from_wardrobe_item(slot, item)
        if key is None:
            raise RuntimeError(f"{relative} was refused for the slot {slot}")
        # Replaces whatever a base character had in the slot.
        collection.default_instance.set_single_slot_selection(slot, key)
        keys[slot] = key
    return keys


# Every wardrobe slot a preset can fill.
SLOTS = ("Hair", "Eyebrows", "Beard", "Mustache", "Eyelashes", "Peachfuzz", "Outfits")


def clear_slots(character, preset):
    """Empties the slots the preset leaves out.

    A character copied from one of Epic's presets arrives with that preset's
    hair and clothing. A slot is worn only if the preset here names it; this
    matters most for `Outfits`, because the build cuts the body away under
    any garment.
    """
    wanted = set(preset["grooms"])
    if preset.get("outfits"):
        wanted.add("Outfits")
    instance = character.internal_collection.default_instance
    cleared = [slot for slot in SLOTS if slot not in wanted]
    for slot in cleared:
        instance.set_single_slot_selection(slot, unreal.MetaHumanPaletteItemKey())
    return cleared


def select_outfits(character, outfits):
    """Adds clothing wardrobe items to the `Outfits` slot and selects them."""
    collection = character.internal_collection
    keys = []
    for path in outfits:
        leaf = path.split("/")[-1]
        item = unreal.load_asset(f"{path}.{leaf}")
        if item is None:
            raise RuntimeError(f"no wardrobe item {path}")
        key = collection.try_add_item_from_wardrobe_item("Outfits", item)
        if key is None:
            raise RuntimeError(f"{path} was refused for the slot Outfits")
        # One garment: replaces whatever a base character wore.
        collection.default_instance.set_single_slot_selection("Outfits", key)
        keys.append(str(key.to_asset_name_string()))
    return keys


def colour_grooms(system, character, grooms, keys):
    """Sets groom instance parameters. They exist only once assembled."""
    system.assemble_for_preview(character=character)
    instance = character.internal_collection.default_instance
    result = {}
    for slot, key in keys.items():
        path = unreal.MetaHumanPaletteItemPath(item_key=key)
        parameters = {
            str(parameter.name): parameter
            for parameter in instance.get_instance_parameters(item_path=path)
        }
        wanted = grooms[slot].get("parameters", {})
        missing = sorted(name for name in wanted if name not in parameters)
        for name, value in wanted.items():
            if name in parameters:
                parameters[name].set_float(value=float(value))
        result[slot] = {"available": sorted(parameters), "missing": missing}
    return result


def request_rig(system, character, rig):
    request = unreal.MetaHumanCharacterAutoRiggingRequestParams()
    request.blocking = True
    request.report_progress = False
    request.rig_type = getattr(unreal.MetaHumanRigType, rig["rig_type"])
    system.request_auto_rigging(character=character, params=request)
    return rig["rig_type"]


def request_textures(system, character):
    request = unreal.MetaHumanCharacterTextureRequestParams()
    request.blocking = True
    request.report_progress = False
    system.request_texture_sources(character=character, params=request)
    if not character.has_high_resolution_textures:
        raise RuntimeError(
            "no high-resolution textures after the request; "
            "is the editor signed in to an Epic account?"
        )
    return True


def build(system, character, preset):
    if not system.can_build_meta_human(character=character):
        raise RuntimeError("the character cannot be built (not rigged or no textures)")
    settings = preset["build"]
    parameters = unreal.MetaHumanCharacterEditorBuildParameters()
    parameters.pipeline_type = getattr(
        unreal.MetaHumanDefaultPipelineType, settings["pipeline_type"]
    )
    parameters.pipeline_quality = getattr(
        unreal.MetaHumanQualityLevel, settings["pipeline_quality"]
    )
    parameters.absolute_build_path = preset["asset"]["build_path"]
    parameters.common_folder_path = preset["asset"]["common_path"]
    parameters.enable_wardrobe_item_validation = bool(
        settings["enable_wardrobe_item_validation"]
    )
    # The call's outcome says little either way. It returns nothing and does
    # not raise when the assembly fails in a commandlet, and in the editor it
    # raises on errors logged while copying the common Control Rig assets
    # ("Cannot break link ...") although the assembly succeeded. So keep what
    # it raised as a note and judge the build by what it left behind.
    notes = []
    try:
        system.build_meta_human(character=character, params=parameters)
    except RuntimeError as error:
        notes = [line.strip() for line in str(error).splitlines() if line.strip()]

    registry = unreal.AssetRegistryHelpers.get_asset_registry()
    registry.scan_paths_synchronous([preset["asset"]["build_path"]], True)
    counts = {}
    for data in registry.get_assets_by_path(preset["asset"]["build_path"], recursive=True):
        kind = str(data.asset_class_path.asset_name)
        counts[kind] = counts.get(kind, 0) + 1
    if counts.get("SkeletalMesh", 0) == 0:
        raise RuntimeError(
            f"the build left no skeletal mesh under {preset['asset']['build_path']} "
            f"(found {counts}); see the project log for the assembly error. "
            f"Raised by the build: {notes}"
        )
    return {
        "pipeline": settings["pipeline_type"],
        "quality": settings["pipeline_quality"],
        "assets": counts,
        "logged_errors": notes,
    }


def clear_build_folder(preset):
    """Removes earlier build output so stale assets cannot pass for a build."""
    path = preset["asset"]["build_path"]
    if unreal.EditorAssetLibrary.does_directory_exist(path):
        # Returns False when the assets went but the empty folder stayed, so
        # the check is on what is left, not on the return value.
        unreal.EditorAssetLibrary.delete_directory(path)
        left = unreal.EditorAssetLibrary.list_assets(path, recursive=True)
        if left:
            raise RuntimeError(f"could not clear {path}: {len(left)} assets left")
    return path


def main():
    preset_path, report_path = common.script_arguments(2)
    preset = common.load_preset(preset_path)
    report = {
        "preset": preset["name"],
        "engine": unreal.SystemLibrary.get_engine_version(),
        "character": common.character_object_path(preset),
        "steps": [],
        "ok": False,
    }
    try:
        common.step(report, "clear build folder", lambda: clear_build_folder(preset))
        common.step(report, "create", lambda: create_character(preset).get_path_name())
        character = unreal.load_asset(common.character_object_path(preset))
        with common.editing(character) as system:
            common.step(report, "body", lambda: apply_body(system, character, preset["body"]))
            common.step(report, "face", lambda: apply_face(system, character, preset["face"]))
            common.step(report, "skin", lambda: apply_skin(system, character, preset["skin"]))
            common.step(report, "eyes", lambda: apply_eyes(system, character, preset["eyes"]))
            if "makeup" in preset:
                common.step(
                    report, "makeup", lambda: apply_makeup(system, character, preset["makeup"])
                )
            common.step(report, "clear slots", lambda: clear_slots(character, preset))
            keys = select_grooms(character, preset["grooms"])
            report["steps"].append({"step": "grooms", "ok": True, "result": sorted(keys)})
            if preset.get("outfits"):
                common.step(
                    report, "outfits", lambda: select_outfits(character, preset["outfits"])
                )
            common.step(report, "rig", lambda: request_rig(system, character, preset["rig"]))
            common.step(report, "textures", lambda: request_textures(system, character))
            common.step(
                report,
                "groom parameters",
                lambda: colour_grooms(system, character, preset["grooms"], keys),
            )
            common.step(report, "build", lambda: build(system, character, preset))
            # Groom parameters only exist once the collection is built, so
            # they are set now and the build repeated if any took.
            coloured = common.step(
                report,
                "groom parameters after build",
                lambda: colour_grooms(system, character, preset["grooms"], keys),
            )
            if any(entry["available"] for entry in coloured.values()):
                common.step(report, "rebuild", lambda: build(system, character, preset))
        common.save_all()
        report["ok"] = True
    finally:
        common.write_report(report_path, report)


main()
