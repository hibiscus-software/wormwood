#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Brings Cody's vehicle models into the project.

Usage: python -I tools/vehicles/import_vehicles.py <folder of the archives>

The folder holds `VEH_UAZ469_Final.zip` and the two
`VEH_UAZ469_Variants_*of2.zip`. For each vehicle whose archives are there:

  * the archives are unpacked, untouched, under
    `assets/source/vehicles/<vehicle>/` (gitignored; the PNG maps there are
    what `compress_textures` reads);
  * every scene listed below goes to `assets/models/` with the archive's
    folder layout and its buffers, rewritten to link no image. Each
    material names its maps in `extras` instead (`base_color`, `normal`,
    `orm`, `emissive`: file stems), and the engine binds
    `<texture folder>/<stem>.<tier>.ktx2` at the texture quality tier, as
    it does for characters and items. Nodes, meshes, animations and the
    collision data in the nodes' `extras` are left as they are.

Then run `cargo run -p compress_textures --release -- --job "vehicle_*"`
and `--job "item_wheel_uaz469_*"`.

Scenes are written without indentation: the full-detail hull is 1.3 MB of
JSON as it is.
"""
import json
import shutil
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets" / "source" / "vehicles"
MODELS = ROOT / "assets" / "models"

# Per vehicle: the archives and the folder each unpacks into, then what is
# copied: (folder under the vehicle's source, glob of scenes, folder under
# assets/models/).
VEHICLES = {
    "uaz469": {
        "archives": {
            "final": ["VEH_UAZ469_Final.zip"],
            "variants": ["VEH_UAZ469_Variants_1of2.zip", "VEH_UAZ469_Variants_2of2.zip"],
        },
        "scenes": [
            ("final/Hull/Clean", "*.gltf", "vehicles/uaz469/Clean"),
            ("final/Hull/Weathered", "*.gltf", "vehicles/uaz469/Weathered"),
            ("final/Hull/Paint", "*.gltf", "vehicles/uaz469/Paint"),
            # Only the wreck comes from the variants; their hull and paint
            # files are superseded by the Final archive.
            ("variants/Wreck", "*.gltf", "vehicles/uaz469_wreck"),
            ("final/Item_Wheel", "*.gltf", "items/VEH_PART_WHEEL_UAZ469"),
        ],
    },
}


def unpack(archives: list[Path], out: Path) -> None:
    """Unpacks archives into one new folder."""
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    for archive in archives:
        with zipfile.ZipFile(archive) as z:
            for member in z.infolist():
                target = (out / member.filename).resolve()
                if not target.is_relative_to(out.resolve()):
                    raise SystemExit(f"{archive.name}: {member.filename} leaves the archive")
            z.extractall(out)


def stem_of(gltf: dict, texture: dict | None) -> str | None:
    if texture is None:
        return None
    image = gltf["images"][gltf["textures"][texture["index"]]["source"]]
    return Path(image["uri"]).stem


def convert(scene: Path, out_folder: Path) -> None:
    """Writes a scene without its images, and copies its buffers."""
    gltf = json.loads(scene.read_text(encoding="utf-8"))
    for material in gltf.get("materials", []):
        pbr = material.get("pbrMetallicRoughness", {})
        maps = {
            "base_color": stem_of(gltf, pbr.pop("baseColorTexture", None)),
            "normal": stem_of(gltf, material.pop("normalTexture", None)),
            "orm": stem_of(gltf, pbr.pop("metallicRoughnessTexture", None)),
            "emissive": stem_of(gltf, material.pop("emissiveTexture", None)),
        }
        occlusion = stem_of(gltf, material.pop("occlusionTexture", None))
        if occlusion and occlusion != maps["orm"]:
            raise SystemExit(f"{scene.name}: {material.get('name')} has its own occlusion map")
        material["extras"] = {key: stem for key, stem in maps.items() if stem}
    for key in ("textures", "images", "samplers"):
        gltf.pop(key, None)
    out_folder.mkdir(parents=True, exist_ok=True)
    (out_folder / scene.name).write_text(
        json.dumps(gltf, separators=(",", ":")) + "\n", encoding="utf-8", newline="\n"
    )
    for buffer in gltf.get("buffers", []):
        target = (out_folder / buffer["uri"]).resolve()
        if not target.is_relative_to(MODELS.resolve()):
            raise SystemExit(f"{scene.name}: buffer {buffer['uri']} leaves assets/models")
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(scene.parent / buffer["uri"], target)


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    folder = Path(sys.argv[1])
    for vehicle, plan in VEHICLES.items():
        missing = [
            name for names in plan["archives"].values() for name in names
            if not (folder / name).is_file()
        ]  # fmt: skip
        if missing:
            print(f"{vehicle}: {', '.join(missing)} not there, skipped")
            continue
        for into, names in plan["archives"].items():
            unpack([folder / name for name in names], SOURCE / vehicle / into)
        done = 0
        for source, pattern, target in plan["scenes"]:
            for scene in sorted((SOURCE / vehicle / source).glob(pattern)):
                convert(scene, MODELS / target)
                done += 1
        print(f"{vehicle}: {done} scenes written under {MODELS.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
