#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""One command for a character delivered as .glb files.

Usage: python tools/character_import/run.py [stage ...] [--character <name>]

Without `--character` every character in tools/character_import/characters/
is done. Stages, run in this order when none is named: convert, compress.

  convert   turns the sources in assets/source/characters/<name>/ into the
            engine's part files with Blender (convert.py), and writes
            their maps as PNG beside the sources
  compress  turns those maps into the tiered KTX2 files the engine loads
            (the `characters_<name>_*` jobs of assets/textures/compress.ron)
  preview   only when named: renders stills of the converted files with
            Blender into --out (preview.py), to check a conversion by eye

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
STAGES = ("convert", "compress", "preview")
DEFAULT = ("convert", "compress")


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


def compress(name):
    """Runs the texture jobs of a character."""
    text = (ROOT / "assets/textures/compress.ron").read_text("utf-8")
    jobs = []
    for found in re.finditer(r'name: "(characters_\{\}_\w+)",(.*?)output:', text, re.S):
        each = re.search(r"each: Some\(\[(.*?)\]\)", found.group(2), re.S)
        if each and f'"{name}"' in each.group(1):
            jobs.append(found.group(1).replace("{}", name))
    if not jobs:
        sys.exit(f"assets/textures/compress.ron has no job for {name}")
    command = ["cargo", "run", "-p", "compress_textures", "--release", "--"]
    for job in jobs:
        command += ["--job", job]
    return subprocess.run(command, cwd=ROOT).returncode


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("stages", nargs="*", choices=[*STAGES, []], default=[])
    parser.add_argument("--character", action="append", default=[])
    parser.add_argument("--out", default=str(ROOT / "docs/screenshots/11b"), help="where `preview` writes")
    parser.add_argument("--view", action="append", default=[], help="a view of preview.py (default: all)")
    options = parser.parse_args()
    stages = options.stages or list(DEFAULT)
    names = options.character or sorted(p.stem for p in (HERE / "characters").glob("*.json"))
    for name in names:
        spec = HERE / "characters" / f"{name}.json"
        if not spec.exists():
            sys.exit(f"no character {spec}")
        for stage in STAGES:
            if stage not in stages:
                continue
            print(f"[{name}: {stage}]", flush=True)
            if stage == "convert":
                code = run_blender("convert.py", [spec, ROOT])
            elif stage == "compress":
                code = compress(name)
            else:
                code = run_blender("preview.py", [spec, ROOT, options.out, *options.view])
            if code != 0:
                sys.exit(f"stage `{stage}` of {name} failed with exit code {code}")
    print("done")


if __name__ == "__main__":
    main()
