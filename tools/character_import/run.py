#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""One command for a character delivered as .glb files.

Usage: python tools/character_import/run.py [stage ...] [--character <name>]

Without `--character` every character in tools/character_import/characters/
is done. Stages, run in this order when none is named: convert.

  convert   turns the sources in assets/source/characters/<name>/ into the
            engine's part files with Blender (convert.py)

Blender's path comes from tools/metahuman/local.ron (see local.example.ron
there). The sources are not in the repository: copy the character's files
into assets/source/characters/<name>/ first.
"""

import argparse
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
STAGES = ("convert",)


def blender():
    path = ROOT / "tools/metahuman/local.ron"
    if not path.exists():
        sys.exit(f"{path} is missing; copy local.example.ron beside it and fill it in")
    found = re.search(r'^\s*blender\s*:\s*"([^"]*)"', path.read_text("utf-8"), re.M)
    if not found:
        sys.exit(f"{path} has no `blender`")
    return found.group(1)


def run_blender(script, arguments):
    """Runs one of the scripts here headless with absolute paths."""
    command = [
        blender(),
        "--background",
        "--factory-startup",
        "--python-exit-code",
        "1",
        "--python",
        str(HERE / script),
        "--",
        *(str(argument).replace("\\", "/") for argument in arguments),
    ]
    return subprocess.run(command).returncode


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("stages", nargs="*", choices=[*STAGES, []], default=[])
    parser.add_argument("--character", action="append", default=[])
    options = parser.parse_args()
    stages = options.stages or list(STAGES)
    names = options.character or sorted(p.stem for p in (HERE / "characters").glob("*.json"))
    for name in names:
        spec = HERE / "characters" / f"{name}.json"
        if not spec.exists():
            sys.exit(f"no character {spec}")
        for stage in STAGES:
            if stage not in stages:
                continue
            print(f"[{name}: {stage}]", flush=True)
            code = run_blender("convert.py", [spec, ROOT])
            if code != 0:
                sys.exit(f"stage `{stage}` of {name} failed with exit code {code}")
    print("done")


if __name__ == "__main__":
    main()
