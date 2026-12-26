#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Brings Cody's vehicle models into the project.

Usage: python -I tools/vehicles/import_vehicles.py <folder of archives>...

The folders hold `VEH_UAZ469_Final_R1.zip` (the hull as revised after
handoff V5: wipers, dampers in two halves, lamp materials, rear arches;
`VEH_UAZ469_Final.zip` is taken where the revision is not there) and the
two `VEH_UAZ469_Variants_*of2.zip`. For each group of archives that is
there:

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

The trucks (handoff VT1) come the same way: `VEH_GAZ66_Final_R2.zip` and
`VEH_GAZ66_Variants_R1.zip`; `VEH_URAL4320_Final_R1_Clean.zip` and
`..._Weathered.zip` (or the pair without `R1`), `VEH_URAL4320_Variants_01_Paint.zip`
and `..._02_Wreck.zip`. A finish whose archive is not there is left as it
is, so a later archive drops in by running this again.

A buffer is stored once: the paint finishes and the second of two
archives that carry the same geometry point at the hull's file, and the
import stops if what they bring differs from it. Where one scene links
two maps of the same name (a repainted set beside the shared one), the
scene's own is given the plan's prefix.

Then run `cargo run -p compress_textures --release -- --job "vehicle_*"`
and `--job "item_wheel_*"`.

Scenes are written without indentation: the full-detail hull is 1.3 MB of
JSON as it is.
"""
import json
import os
import shutil
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets" / "source" / "vehicles"
MODELS = ROOT / "assets" / "models"

# Per vehicle: the archives and the folder each unpacks into, then what is
# copied: the folder under the vehicle's source, a glob of scenes, the
# folder under assets/models/, and optionally where the scenes' buffers are
# kept (`buffers`, a folder under assets/models/) and the prefix a map of
# the scene's own takes when it shares its name with a shared one (`own`).
def scenes(source: str, target: str, **more) -> dict:
    return {"source": source, "pattern": "*.gltf", "target": target, **more}


VEHICLES = {
    "uaz469": {
        "archives": {
            # The first of these that is there.
            "final": [["VEH_UAZ469_Final_R1.zip"], ["VEH_UAZ469_Final.zip"]],
            "variants": [["VEH_UAZ469_Variants_1of2.zip", "VEH_UAZ469_Variants_2of2.zip"]],
        },
        "scenes": [
            scenes("final/Hull/Clean", "vehicles/uaz469/Clean"),
            scenes("final/Hull/Weathered", "vehicles/uaz469/Weathered"),
            scenes("final/Hull/Paint", "vehicles/uaz469/Paint"),
            # Only the wreck comes from the variants; their hull and paint
            # files are superseded by the Final archive.
            scenes("variants/Wreck", "vehicles/uaz469_wreck"),
            scenes("final/Item_Wheel", "items/VEH_PART_WHEEL_UAZ469"),
        ],
    },
    "gaz66": {
        "archives": {
            "final": [["VEH_GAZ66_Final_R2.zip"]],
            "variants": [["VEH_GAZ66_Variants_R1.zip"]],
        },
        "scenes": [
            scenes("final/Hull/Clean", "vehicles/gaz66/Clean"),
            scenes("final/Hull/Weathered", "vehicles/gaz66/Weathered"),
            scenes(
                "variants/Paint/DarkGreen",
                "vehicles/gaz66/DarkGreen",
                buffers="vehicles/gaz66",
                own="Paint_",
            ),
            scenes(
                "variants/Paint/Civilian",
                "vehicles/gaz66/Civilian",
                buffers="vehicles/gaz66",
                own="Paint_",
            ),
            scenes("variants/Wreck", "vehicles/gaz66_wreck"),
            scenes("final/Item_Wheel", "items/VEH_PART_WHEEL_GAZ66"),
        ],
    },
    "ural4320": {
        "archives": {
            "clean": [["VEH_URAL4320_Final_R1_Clean.zip"], ["VEH_URAL4320_Final_Clean.zip"]],
            "weathered": [
                ["VEH_URAL4320_Final_R1_Weathered.zip"],
                ["VEH_URAL4320_Final_Weathered.zip"],
            ],
            "paint": [["VEH_URAL4320_Variants_01_Paint.zip"], ["VEH_URAL4320_Variants.zip"]],
            "wreck": [["VEH_URAL4320_Variants_02_Wreck.zip"], ["VEH_URAL4320_Variants.zip"]],
        },
        "scenes": [
            scenes("clean/Hull/Clean", "vehicles/ural4320/Clean"),
            # The two finishes' archives carry the same buffers.
            scenes(
                "weathered/Hull/Weathered",
                "vehicles/ural4320/Weathered",
                buffers="vehicles/ural4320",
            ),
            scenes(
                "paint/Paint/DarkGreen",
                "vehicles/ural4320/DarkGreen",
                buffers="vehicles/ural4320",
                own="Paint_",
            ),
            scenes(
                "paint/Paint/Civilian",
                "vehicles/ural4320/Civilian",
                buffers="vehicles/ural4320",
                own="Paint_",
            ),
            scenes("wreck/Wreck", "vehicles/ural4320_wreck"),
            scenes("clean/Item_Wheel", "items/VEH_PART_WHEEL_URAL4320"),
            scenes(
                "weathered/Item_Wheel",
                "items/VEH_PART_WHEEL_URAL4320",
                buffers="items/VEH_PART_WHEEL_URAL4320",
            ),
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


def image_of(gltf: dict, texture: dict | None) -> str | None:
    """The file a texture reads, as the scene links it."""
    if texture is None:
        return None
    return gltf["images"][gltf["textures"][texture["index"]]["source"]]["uri"]


def same_file(a: Path, b: Path) -> bool:
    return a.stat().st_size == b.stat().st_size and a.read_bytes() == b.read_bytes()


def convert(scene: Path, out_folder: Path, buffers: Path | None, own: str | None) -> None:
    """Writes a scene without its images, and copies its buffers."""
    gltf = json.loads(scene.read_text(encoding="utf-8"))
    # Two files of one name in different folders cannot both be found by
    # name: the one beside the scene takes the prefix.
    by_stem: dict[str, set[str]] = {}
    for image in gltf.get("images", []):
        by_stem.setdefault(Path(image["uri"]).stem, set()).add(image["uri"])

    def stem_of(texture: dict | None) -> str | None:
        uri = image_of(gltf, texture)
        if uri is None:
            return None
        stem = Path(uri).stem
        if len(by_stem[stem]) > 1 and not uri.startswith(".."):
            if own is None:
                raise SystemExit(f"{scene.name}: two maps are called {stem}")
            return own + stem
        return stem

    for material in gltf.get("materials", []):
        pbr = material.get("pbrMetallicRoughness", {})
        maps = {
            "base_color": stem_of(pbr.pop("baseColorTexture", None)),
            "normal": stem_of(material.pop("normalTexture", None)),
            "orm": stem_of(pbr.pop("metallicRoughnessTexture", None)),
            "emissive": stem_of(material.pop("emissiveTexture", None)),
        }
        occlusion = stem_of(material.pop("occlusionTexture", None))
        if occlusion and occlusion != maps["orm"]:
            raise SystemExit(f"{scene.name}: {material.get('name')} has its own occlusion map")
        material["extras"] = {key: stem for key, stem in maps.items() if stem}
    for key in ("textures", "images", "samplers"):
        gltf.pop(key, None)
    out_folder.mkdir(parents=True, exist_ok=True)
    for buffer in gltf.get("buffers", []):
        source = scene.parent / buffer["uri"]
        if buffers is None:
            target = (out_folder / buffer["uri"]).resolve()
        else:
            target = (buffers / Path(buffer["uri"]).name).resolve()
            buffer["uri"] = Path(os.path.relpath(target, out_folder.resolve())).as_posix()
        if not target.is_relative_to(MODELS.resolve()):
            raise SystemExit(f"{scene.name}: buffer {buffer['uri']} leaves assets/models")
        if buffers is not None and target.is_file():
            if not same_file(source, target):
                raise SystemExit(
                    f"{scene.name}: its {source.name} differs from the one already stored"
                )
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    (out_folder / scene.name).write_text(
        json.dumps(gltf, separators=(",", ":")) + "\n", encoding="utf-8", newline="\n"
    )


def find(folders: list[Path], name: str) -> Path | None:
    """The first of the folders that holds a file of this name."""
    return next((folder / name for folder in folders if (folder / name).is_file()), None)


def main() -> None:
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    folders = [Path(folder) for folder in sys.argv[1:]]
    for vehicle, plan in VEHICLES.items():
        unpacked = set()
        for into, choices in plan["archives"].items():
            for names in choices:
                found = [find(folders, name) for name in names]
                if all(found):
                    unpack(found, SOURCE / vehicle / into)
                    unpacked.add(into)
                    print(f"{vehicle}: {into} from {', '.join(names)}")
                    break
            else:
                print(f"{vehicle}: no archive for {into}, left as it is")
        done = 0
        for entry in plan["scenes"]:
            if entry["source"].split("/")[0] not in unpacked:
                continue
            buffers = MODELS / entry["buffers"] if "buffers" in entry else None
            for scene in sorted((SOURCE / vehicle / entry["source"]).glob(entry["pattern"])):
                convert(scene, MODELS / entry["target"], buffers, entry.get("own"))
                done += 1
        print(f"{vehicle}: {done} scenes written under {MODELS.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
