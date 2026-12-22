# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Shared helpers for the scripts that run inside Unreal's Python.

Written against Unreal Engine 5.8.4 (MetaHuman Creator plugin 1.0.0). The API
was read from the engine's own examples and tests; see
docs/decisions/0009c-metahuman.md.
"""

import contextlib
import json
import os
import sys
import traceback

import unreal

GROOM_ROOT = "/MetaHumanCharacter/Optional/Grooms/Bindings"


def script_arguments(expected):
    """Returns the last `expected` command-line arguments of the commandlet."""
    arguments = sys.argv[1:]
    if len(arguments) < expected:
        raise RuntimeError(f"expected {expected} arguments, got {arguments}")
    return arguments[-expected:]


def load_preset(path):
    with open(path, "r", encoding="utf-8") as handle:
        return json.load(handle)


def write_report(path, report):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        json.dump(report, handle, indent=2, sort_keys=True)
    unreal.log(f"[wormwood] report written to {path}")


def subsystem():
    result = unreal.get_editor_subsystem(unreal.MetaHumanCharacterEditorSubsystem)
    if result is None:
        raise RuntimeError("MetaHumanCharacterEditorSubsystem is not available")
    return result


def character_object_path(preset):
    package = preset["asset"]["package_path"]
    name = preset["name"]
    return f"{package}/{name}.{name}"


@contextlib.contextmanager
def editing(character):
    """Opens the character for edit and always closes it again."""
    system = subsystem()
    if not system.try_add_object_to_edit(character):
        raise RuntimeError("could not open the character for edit")
    try:
        yield system
    finally:
        if system.is_object_added_for_editing(character):
            system.remove_object_to_edit(character)


def _convert(current, value):
    """Turns a JSON value into the type of the property it replaces."""
    if isinstance(current, unreal.EnumBase):
        return getattr(type(current), str(value).upper())
    if isinstance(current, unreal.LinearColor):
        red, green, blue = value[:3]
        alpha = value[3] if len(value) > 3 else 1.0
        return unreal.LinearColor(red, green, blue, alpha)
    if isinstance(current, bool):
        return bool(value)
    if isinstance(current, int):
        return int(value)
    if isinstance(current, float):
        return float(value)
    return value


def apply_struct(struct, values, applied, prefix=""):
    """Writes a nested dict of snake_case property names into an Unreal struct.

    Structs come back from Unreal by value, so nested structs are edited and
    then written back to their owner. `applied` collects `path: value` for the
    report.
    """
    for key, value in values.items():
        current = struct.get_editor_property(key)
        path = f"{prefix}{key}"
        if isinstance(value, dict):
            apply_struct(current, value, applied, prefix=f"{path}.")
            struct.set_editor_property(key, current)
        else:
            struct.set_editor_property(key, _convert(current, value))
            applied[path] = value


def step(report, name, action):
    """Runs one named step, recording its outcome. Re-raises on failure."""
    unreal.log(f"[wormwood] step: {name}")
    try:
        result = action()
    except Exception:
        report["steps"].append({"step": name, "ok": False, "error": traceback.format_exc()})
        raise
    report["steps"].append({"step": name, "ok": True, "result": result})
    return result


def save_all():
    unreal.EditorLoadingAndSavingUtils.save_dirty_packages(True, True)
