#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""One command for the MetaHuman pipeline.

Usage: python tools/metahuman/run.py [stage ...] [--preset <name>]

Without `--preset` every character in tools/metahuman/presets/ is done, one
after the other, except presets marked `"test": true` (they answer questions
about the pipeline, are run by name and are not shipped). Stages, run in this order when none is named: build,
export, convert, compress.

  build     creates and builds the character in Unreal from the preset
  export    writes the raw exports to assets/source/metahuman/<preset>/
  convert   turns the exports into a .glb and PNG texture sources with Blender
  compress  turns the PNG sources into tiered KTX2 textures
            (tools/compress_textures, jobs `character_<preset>_*`, and
            `character_shared_*` with pilot_male)
  review    renders the review pictures of the .glb to
            docs/screenshots/<stage>/<name>/
            (only when named; not part of a rebuild)
  topology  compares the raw meshes of the first two characters vertex for
            vertex and renders their blend (only when named; needs both
            exported)
  colour    compares pilot_male with the test build of him in another skin
            tone and eye colour (only when named; needs both converted)
  garment   renders the two test characters that wear the MetaHuman garment,
            with it on and removed (only when named; needs both converted)

Machine paths come from tools/metahuman/local.ron (see local.example.ron).
Close the Unreal editor first: a second instance on the same project can
fail on locked files. The build and export stages open the editor, run their
script and close it again; no clicks are needed. The build stage needs the
editor signed in to an Epic account; if it reports a sign-in failure, sign in
and run it again.
"""

import argparse
import json
import pathlib
import re
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
REBUILD = ("build", "export", "convert", "compress")
STAGES = (*REBUILD, "review")
# Checks that take two characters at once, not one preset at a time: the
# script and the pair it compares (`None`: the first two game characters).
CHECKS = {
    "topology": ("topology.py", None),
    "colour": ("colour.py", ("pilot_male", "test_male_tone")),
    "garment": ("garment.py", ("test_male_garment", "test_female_garment")),
}
# Folders the export stage fills; emptied first so nothing stale survives.
EXPORT_FOLDERS = ("built", "dcc", "dna", "grooms")
# Review pictures go to docs/screenshots/<this>/ (the handoff's number).
REVIEW_FOLDER = "09d"
# Longest an Unreal stage may take before the editor is stopped. The slowest
# measured part is the cloud rig and 8K texture download, a few minutes.
EDITOR_TIMEOUT_S = 3600


def read_local():
    path = HERE / "local.ron"
    if not path.exists():
        sys.exit(f"{path} is missing; copy local.example.ron and fill it in")
    values = dict(re.findall(r'^\s*(\w+)\s*:\s*"([^"]*)"', path.read_text("utf-8"), re.M))
    for key in ("engine_dir", "unreal_project", "blender"):
        if key not in values:
            sys.exit(f"{path} has no `{key}`")
    return values


def forward(path):
    """Unreal's commandlet reads `\\052` in a Windows path as an escape."""
    return str(path).replace("\\", "/")


# Renderer settings the MetaHuman face mesh asks for. Without them the editor
# shows a "Missing Project Settings" prompt on every start and may draw the
# face wrongly; they do not change what is exported.
RENDERER_SECTION = "[/Script/Engine.RendererSettings]"
RENDERER_SETTINGS = (
    "r.GPUSkin.Support16BitBoneIndex=True",
    "r.GPUSkin.UnlimitedBoneInfluences=True",
)


def ensure_project_settings(local):
    """Adds the renderer settings above to the Unreal project if missing."""
    path = pathlib.Path(local["unreal_project"]).parent / "Config/DefaultEngine.ini"
    text = path.read_text("utf-8") if path.exists() else ""
    present = {line.replace(" ", "").lower() for line in text.splitlines()}
    missing = [line for line in RENDERER_SETTINGS if line.lower() not in present]
    if not missing:
        return
    block = "\n".join(missing)
    if RENDERER_SECTION in text:
        text = text.replace(RENDERER_SECTION, f"{RENDERER_SECTION}\n{block}", 1)
    else:
        text = f"{text.rstrip()}\n\n{RENDERER_SECTION}\n{block}\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, "utf-8")
    print(f"  added to {path.name}: {', '.join(missing)}")


def run_unreal(local, script, arguments, report):
    """Runs a script in the full Unreal editor, which then closes by itself.

    The `-run=pythonscript` commandlet is not enough: the MetaHuman build
    bakes materials through the TextureGraph plugin, which only starts where
    Slate and rendering exist. In this mode a script error is logged, not
    returned as an exit code, so success is read from the script's report.
    """
    editor = pathlib.Path(local["engine_dir"]) / "Engine/Binaries/Win64/UnrealEditor.exe"
    if not editor.exists():
        sys.exit(f"no editor at {editor}")
    # Unreal reads the raw command line itself. The value has to be one quoted
    # string with every inner quote written as \\\" (see EditorPythonExecuter.cpp:
    # the launcher strips one level of escaping, the parser the next); anything
    # else parses as an empty script and the editor idles for ever. So the line
    # is built by hand, not from a list that Python would re-quote.
    escaped = '\\\\\\"'
    inner = " ".join(f"{escaped}{forward(argument)}{escaped}" for argument in [script, *arguments])
    command = (
        f'"{editor}" "{local["unreal_project"]}" '
        f'-ExecutePythonScript="{inner}" -unattended -nosplash'
    )
    ensure_project_settings(local)
    report.parent.mkdir(parents=True, exist_ok=True)
    report.unlink(missing_ok=True)
    try:
        code = subprocess.run(command, timeout=EDITOR_TIMEOUT_S).returncode
    except subprocess.TimeoutExpired:
        print(f"  editor stopped after {EDITOR_TIMEOUT_S} s without finishing")
        code = -1
    ok = False
    if report.exists():
        ok = bool(json.loads(report.read_text("utf-8")).get("ok"))
    project = pathlib.Path(local["unreal_project"])
    print(f"  editor exit {code}, report ok: {ok} ({report})")
    print(f"  editor log: {project.parent / 'Saved/Logs' / (project.stem + '.log')}")
    return 0 if ok else 1


def run_blender(local, script, arguments):
    """Runs one of the Blender scripts headless with absolute paths."""
    command = [
        local["blender"],
        "--background",
        "--factory-startup",
        "--python-exit-code",
        "1",
        "--python",
        str(HERE / "blender" / script),
        "--",
        *(forward(argument) for argument in arguments),
    ]
    return subprocess.run(command).returncode


# The character whose PNG sources the shared maps are compressed from
# (`character_shared_*` in assets/textures/compress.ron): the teeth maps and
# the eye normal are byte for byte the same for every character.
SHARED_FROM = "pilot_male"


def run_compress(name):
    """Builds the character's KTX2 tiers from the PNG sources.

    `name` is a character, or `shared` for the maps every character shares.
    """
    command = [
        "cargo",
        "run",
        "-p",
        "compress_textures",
        "--release",
        "--",
        "--force",
        "--job",
        f"character_{name}_*",
    ]
    return subprocess.run(command, cwd=ROOT).returncode


def is_test(name):
    """True for a preset that answers a pipeline question and is not shipped."""
    with open(HERE / "presets" / f"{name}.json", encoding="utf-8") as handle:
        return bool(json.load(handle).get("test"))


def game_presets():
    """The characters of the game: every preset not marked `"test": true`."""
    names = sorted(p.stem for p in (HERE / "presets").glob("*.json"))
    return [name for name in names if not is_test(name)]


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("stages", nargs="*", choices=[*STAGES, *CHECKS, []], default=[])
    parser.add_argument("--preset", action="append", default=[])
    options = parser.parse_args()
    stages = options.stages or list(REBUILD)
    names = options.preset or game_presets()

    local = read_local()
    if set(stages) - set(CHECKS) or not stages:
        for name in names:
            run_stages(local, name, [stage for stage in stages if stage in STAGES])
    for check, (script, pair) in CHECKS.items():
        if check not in stages:
            continue
        pair = pair or names[:2]
        if len(pair) < 2:
            sys.exit(f"the {check} check needs two characters")
        print(f"[{check}: {pair[0]}, {pair[1]}]")
        pictures = ROOT / "docs/screenshots" / REVIEW_FOLDER
        if run_blender(local, script, [pair[0], pair[1], ROOT, pictures]) != 0:
            sys.exit(f"the {check} check failed")
    print("done")


def run_stages(local, name, stages):
    preset = HERE / "presets" / f"{name}.json"
    if not preset.exists():
        sys.exit(f"no preset {preset}")
    source = ROOT / "assets/source/metahuman" / name
    source.mkdir(parents=True, exist_ok=True)

    for stage in STAGES:
        if stage not in stages:
            continue
        print(f"[{name}: {stage}]")
        if stage == "build":
            report = source / "build_report.json"
            code = run_unreal(local, HERE / "ue/build_character.py", [preset, report], report)
        elif stage == "export":
            for folder in EXPORT_FOLDERS:
                shutil.rmtree(source / folder, ignore_errors=True)
            report = source / "export_report.json"
            code = run_unreal(
                local, HERE / "ue/export_character.py", [preset, source, report], report
            )
        elif stage == "convert":
            code = run_blender(local, "convert.py", [preset, source, ROOT])
        elif stage == "compress":
            # Test characters have no compress jobs: Blender reads their PNG.
            code = 0 if is_test(name) else run_compress(name)
            if code == 0 and name == SHARED_FROM:
                code = run_compress("shared")
        else:
            pictures = ROOT / "docs/screenshots" / REVIEW_FOLDER / name
            code = run_blender(local, "review.py", [preset, ROOT, pictures])
        if code != 0:
            sys.exit(f"stage `{stage}` of {name} failed with exit code {code}")


if __name__ == "__main__":
    main()
