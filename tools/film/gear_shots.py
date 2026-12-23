# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Captures the Gear screen in each state the prototype has a preview of,
and sets each beside that preview.

    python tools/film/gear_shots.py <out folder> [state names ...]
        [--exe <game>] [--quality <tier>]

A state is a script in `gear/` (see `src/debug/gear.rs` for the commands)
named after the preview in `docs/ui/gear/drag-drop/previews/`. The game is
run once for each, one run at a time, borderless at the size of the
screen, and captures its frame once the script has played. Each picture
is written as `<out>/<State>.png`: the prototype on the left, the game on
the right. Needs Pillow.

The pictures of stage 18 (`docs/screenshots/18/gear/`):

    python tools/film/gear_shots.py docs/screenshots/18/gear
"""

import argparse
import os
import subprocess
import sys
import tempfile

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SCRIPTS = os.path.join(HERE, "gear")
PREVIEWS = os.path.join(ROOT, "docs", "ui", "gear", "drag-drop", "previews")
# What lies on the ground in front of the player in every state.
GROUND = "GEAR_PACK_RD54,MED_DRESS_GAUZE,MED_DRESS_IPP1,MED_SPLINT_KRAMER,MED_SPLINT_IMPROV"
# The frame captured: after the last command of any script.
FRAME = 900
# Each half of a picture.
HALF = (1280, 720)


def game(arguments):
    if arguments.exe:
        return os.path.abspath(arguments.exe)
    for profile in ("profiling", "release", "debug"):
        path = os.path.join(ROOT, "target", profile, "wormwood.exe")
        if os.path.exists(path):
            return path
    sys.exit("no game built: cargo build, or --exe")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("out")
    parser.add_argument("states", nargs="*")
    parser.add_argument("--exe")
    parser.add_argument("--quality", default="High")
    arguments = parser.parse_args()
    exe = game(arguments)
    states = arguments.states or sorted(
        name[:-4] for name in os.listdir(SCRIPTS) if name.endswith(".txt")
    )
    os.makedirs(arguments.out, exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        for state in states:
            shot = os.path.join(scratch, state + ".png")
            environment = dict(
                os.environ,
                WORMWOOD_CAPTURE=shot,
                WORMWOOD_CAPTURE_WARMUP=str(FRAME),
                WORMWOOD_CAPTURE_QUALITY=arguments.quality,
                WORMWOOD_CAPTURE_VSYNC="0",
                WORMWOOD_CAPTURE_OVERLAY="0",
                WORMWOOD_CAPTURE_TIME="13",
                WORMWOOD_CAPTURE_WEATHER="overcast",
                WORMWOOD_CAPTURE_DISPLAY="borderless",
                WORMWOOD_GEAR_SCRIPT=os.path.join(SCRIPTS, state + ".txt"),
                WORMWOOD_ITEMS=GROUND,
            )
            subprocess.run([exe], cwd=ROOT, env=environment, check=True, timeout=600)
            if not os.path.exists(shot):
                sys.exit(f"{state}: the game wrote no picture")
            pair = Image.new("RGB", (HALF[0] * 2, HALF[1]))
            preview = os.path.join(PREVIEWS, state + ".png")
            if os.path.exists(preview):
                pair.paste(Image.open(preview).convert("RGB").resize(HALF, Image.LANCZOS))
            pair.paste(
                Image.open(shot).convert("RGB").resize(HALF, Image.LANCZOS), (HALF[0], 0)
            )
            pair.save(os.path.join(arguments.out, state + ".png"), optimize=True)
            print(state, flush=True)


if __name__ == "__main__":
    main()
