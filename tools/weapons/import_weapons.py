#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Brings Cody's weapon part models into the project.

Usage: python -I tools/weapons/import_weapons.py <folder of the archives>

The folder holds the archives of one weapon, listed below in the order they
are merged: a later archive's copy of a file replaces an earlier one's (the
animated lower and magazine replace the static ones of the base set). For
each weapon whose archives are all there:

  * the archives are unpacked, untouched, each in a folder of its own under
    `assets/source/weapons/<weapon>/` (gitignored; the PNG maps there are
    what `compress_textures` reads);
  * every scene goes to `assets/models/weapons/<weapon>/` with its `.bin`,
    rewritten to link no image. Each material names its maps in `extras`
    instead (`base_color`, `normal`, `orm`: file stems), and the engine
    binds `assets/textures/weapons/<weapon>/<stem>.<tier>.ktx2` at the
    texture quality tier, as it does for the items. Nodes, skins and
    animations are left as they are.

Scenes the game does not use are left out: the compatibility copy of the
lower, the casting-only lower, and the preview sets of parts that are also
items of their own.

The ammunition (`ammo_556`, handoff W4) is one archive with a folder for each
asset and state (three detail levels in each) and one `Textures` folder all
of them share: its scenes go flat into `assets/models/weapons/ammo_556/`, so
that they share one folder of maps as the rifle's parts do.

The effect sheets (`WPN_FX_V1_01_Runtime.zip`, handoff W6b) are images
only: the archive is unpacked under `assets/source/weapons/effects/` and
nothing else is done with it here. `cargo test effects::grid` then checks
the sheets against the grid the engine draws from, before they are
compressed.

Then run `cargo run -p compress_textures --release -- --job "weapon_*"`.
"""
import fnmatch
import json
import shutil
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets" / "source" / "weapons"
MODELS = ROOT / "assets" / "models" / "weapons"

# Per weapon: its archives in merge order, the folder of scenes inside each,
# and the scenes that are not brought in.
WEAPONS = {
    "brn180": {
        "archives": [
            "Wormwood_BRN180_Gen3_V3.zip",
            "Wormwood_BRN180_Lower_Animated_V8.zip",
            "Wormwood_BRN180_PMAG_Animated.zip",
            "Wormwood_BRN180_SIG_CTR_Animated.zip",
            "Wormwood_BRN180_MBUS_Pro_Animated_4K.zip",
        ],
        "scenes": Path("assets") / "models" / "weapons" / "brn180",
        "left_out": ["WPN_AR_BRN180_RIG.gltf", "WPN_AR_BRN180_BODY.gltf", "SET_*.gltf"],
    },
    "ammo_556": {
        "archives": ["AMMO_556_V1_1_01_Runtime.zip"],
        # A folder for each asset at the top of the archive.
        "scenes": None,
        "left_out": [],
    },
}

# The sheets of frames the weapon effects are drawn from: no scenes.
EFFECTS = "WPN_FX_V1_01_Runtime.zip"


def unpack(archive: Path, weapon: str) -> Path:
    """Unpacks an archive under assets/source/weapons/<weapon>/<its name>."""
    out = SOURCE / weapon / archive.stem.removeprefix("Wormwood_")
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


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    folder = Path(sys.argv[1])
    for weapon, pack in WEAPONS.items():
        missing = [name for name in pack["archives"] if not (folder / name).is_file()]
        if missing:
            print(f"{weapon}: {', '.join(missing)} not there, skipped")
            continue
        # The copy of each scene that counts is the last archive's.
        current: dict[str, Path] = {}
        for name in pack["archives"]:
            unpacked = unpack(folder / name, weapon)
            found = (
                unpacked.glob("*/*.gltf")
                if pack["scenes"] is None
                else (unpacked / pack["scenes"]).glob("*.gltf")
            )
            for scene in sorted(found):
                current[scene.name] = scene
        out = MODELS / weapon
        if out.exists():
            for old in list(out.glob("*.gltf")) + list(out.glob("*.bin")):
                old.unlink()
        stems = set()
        done = 0
        for name, scene in sorted(current.items()):
            if any(fnmatch.fnmatch(name, pattern) for pattern in pack["left_out"]):
                continue
            stems.update(convert(scene, out))
            done += 1
            print(f"{name}  <-  {scene.relative_to(SOURCE / weapon).parts[0]}")
        print(f"{weapon}: {done} scenes written under {out.relative_to(ROOT)}")
        for stem in sorted(stems):
            copies = sorted((SOURCE / weapon).glob(f"*/**/{stem}.png"))
            print(f"  {stem}: {copies[-1].relative_to(ROOT) if copies else 'NO SOURCE'}")
    if (folder / EFFECTS).is_file():
        unpacked = unpack(folder / EFFECTS, "effects")
        sheets = sorted(sheet.name for sheet in unpacked.glob("*.png"))
        print(f"effects: {', '.join(sheets)} under {unpacked.relative_to(ROOT)}")
    else:
        print(f"effects: {EFFECTS} not there, skipped")


if __name__ == "__main__":
    main()
