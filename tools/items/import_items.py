#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Brings Cody's item models into the project.

Usage: python tools/items/import_items.py <folder of the item archives>

The folder holds `Wormwood_BB102.zip`, `Wormwood_RD54.zip`,
`Wormwood_Medical.zip` and `Wormwood_Batteries.zip` (the vehicle parts,
fluids and tools of handoff V6: one folder an item, named by its id). For
each archive that is there:

  * its contents are unpacked, untouched, under `assets/source/items/`
    (gitignored; the PNG maps there are what `compress_textures` reads);
  * every scene goes to `assets/models/items/<ITEM_ID>/` with its `.bin`,
    rewritten to link no image. Each material names its maps in `extras`
    instead (`base_color`, `normal`, `orm`: file stems), and the engine
    binds `assets/textures/items/<ITEM_ID>/<stem>.<tier>.ktx2` at the
    texture quality tier, as it does for characters.

A file of the parts archive that holds a second scene (a tool roll or a
kit, opened) is written twice: as it is, and as `<name>_OPEN.gltf` with
that scene alone, because the engine shows a file's first scene.

Then run `cargo run -p compress_textures --release -- --job "item_*"`.
"""
import json
import shutil
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets" / "source" / "items"
MODELS = ROOT / "assets" / "models" / "items"

# Archive, the folder inside it that holds the scenes, and which scenes go
# to which item id (None: the folder is the item, named by its id).
PACKS = {
    "Wormwood_RD54.zip": "GEAR_PACK_RD54",
    "Wormwood_BB102.zip": "GEAR_PACK_BB102",
}
MEDICAL = "Wormwood_Medical.zip"
MEDICAL_SCENES = Path("assets") / "wormwood"
# The medical archive keeps every item in one folder; these are its scenes.
MEDICAL_ITEMS = {
    "MED_DRESS_GAUZE": ["gauze", "gauze_world"],
    "MED_DRESS_IPP1": ["ipp1", "ipp1_world"],
    "MED_TOURN_ESMARCH": ["esmarch", "esmarch_world"],
    "MED_SPLINT_IMPROV": ["splint", "splint_world"],
    "MED_SPLINT_KRAMER": ["kramer", "kramer_world"],
}


def unpack(archive: Path) -> Path:
    """Unpacks an archive under assets/source/items/<its name>."""
    out = SOURCE / archive.stem.removeprefix("Wormwood_")
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    with zipfile.ZipFile(archive) as z:
        for member in z.infolist():
            target = (out / member.filename).resolve()
            if not target.is_relative_to(out.resolve()):
                raise SystemExit(f"{archive.name}: {member.filename} leaves the archive")
        z.extractall(out)
    return out


# The vehicle parts: every `VEH_*` folder in the archive is an item, but
# for the wheel, which comes with its vehicle
# (`tools/vehicles/import_vehicles.py`).
PARTS = "Wormwood_Batteries.zip"
PARTS_SKIPPED = {"VEH_PART_WHEEL_UAZ469"}


def stem_of(gltf: dict, texture: dict | None) -> str | None:
    if texture is None:
        return None
    image = gltf["images"][gltf["textures"][texture["index"]]["source"]]
    return Path(image["uri"]).stem


def convert(scene: Path, out_folder: Path) -> list[str]:
    """Writes a scene without its images. Returns the map stems it names."""
    gltf = json.loads(scene.read_text(encoding="utf-8"))
    stems = []
    for material in gltf.get("materials", []):
        pbr = material.get("pbrMetallicRoughness", {})
        maps = {
            "base_color": stem_of(gltf, pbr.pop("baseColorTexture", None)),
            "normal": stem_of(gltf, material.pop("normalTexture", None)),
            "orm": stem_of(gltf, pbr.pop("metallicRoughnessTexture", None)),
        }
        material.pop("occlusionTexture", None)
        maps = {key: stem for key, stem in maps.items() if stem}
        material["extras"] = maps
        stems.extend(maps.values())
    for key in ("textures", "images", "samplers"):
        gltf.pop(key, None)
    out_folder.mkdir(parents=True, exist_ok=True)
    (out_folder / scene.name).write_text(
        json.dumps(gltf, indent=2) + "\n", encoding="utf-8", newline="\n"
    )
    for buffer in gltf.get("buffers", []):
        shutil.copyfile(scene.parent / buffer["uri"], out_folder / buffer["uri"])
    return stems


def split_scenes(scene: Path) -> int:
    """Writes each scene after the first of a converted file as a file of
    its own, `<name>_OPEN.gltf` (`_OPEN2` and so on after that). Returns
    how many were written."""
    gltf = json.loads(scene.read_text(encoding="utf-8"))
    scenes = gltf.get("scenes", [])
    for at, extra in enumerate(scenes[1:], start=1):
        alone = dict(gltf, scenes=[extra], scene=0)
        suffix = "_OPEN" if at == 1 else f"_OPEN{at}"
        scene.with_name(f"{scene.stem}{suffix}.gltf").write_text(
            json.dumps(alone, indent=2) + "\n", encoding="utf-8", newline="\n"
        )
    return max(len(scenes) - 1, 0)


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    folder = Path(sys.argv[1])
    done = 0
    for archive, item in PACKS.items():
        if not (folder / archive).is_file():
            print(f"{archive}: not there, skipped")
            continue
        scenes = unpack(folder / archive) / item
        for scene in sorted(scenes.glob("*.gltf")):
            convert(scene, MODELS / item)
            done += 1
    if (folder / MEDICAL).is_file():
        scenes = unpack(folder / MEDICAL) / MEDICAL_SCENES
        for item, names in MEDICAL_ITEMS.items():
            for name in names:
                convert(scenes / f"{name}.gltf", MODELS / item)
                done += 1
    else:
        print(f"{MEDICAL}: not there, skipped")
    if (folder / PARTS).is_file():
        unpacked = unpack(folder / PARTS)
        for item in sorted(unpacked.glob("VEH_*")):
            if not item.is_dir() or item.name in PARTS_SKIPPED:
                continue
            for scene in sorted(item.glob("*.gltf")):
                convert(scene, MODELS / item.name)
                done += 1 + split_scenes(MODELS / item.name / scene.name)
    else:
        print(f"{PARTS}: not there, skipped")
    print(f"{done} scenes written under {MODELS.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
