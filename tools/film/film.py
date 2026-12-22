# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Films the player doing what the scripts in `scripts/` say, in first
person and from a free camera beside the body, and makes an MP4 of each.

    python tools/film/film.py <out folder> [script names ...]
        [--character <id>] [--exe <game>] [--blender <blender>]
        [--quality <tier>] [--size <width>x<height>] [--keep <folder>]

Without names every script is filmed. The game is run once for each film,
one run at a time, with `WORMWOOD_FILM` (see `src/debug/film.rs`): the
clock is stepped a frame at a time, so the films are the same on any
machine however fast it draws. The frames go to a temporary folder (or
`--keep`) and are encoded by `encode.py`, which needs Blender: `--blender`,
the `BLENDER` variable, or `blender` on the path.

The films of stage 11 (`docs/screenshots/11/`):

    python tools/film/film.py docs/screenshots/11
    python tools/film/film.py docs/screenshots/11 --character pilot_female
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
RATE = 30

# The views: a suffix for the file and the free camera's place, metres to
# the right of, above and behind the player's feet (none: first person).
VIEWS = (("first_person", None), ("free_fly", "1.6,1.2,2.6"))
# Films that need the camera further off.
FAR = {"jump": "2.2,1.4,3.8", "prone": "2.0,1.3,2.8"}


def game(arguments):
    if arguments.exe:
        return os.path.abspath(arguments.exe)
    for profile in ("release", "debug"):
        for name in ("wormwood.exe", "wormwood"):
            path = os.path.join(ROOT, "target", profile, name)
            if os.path.exists(path):
                return path
    sys.exit("no game built: cargo build, or --exe")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("out")
    parser.add_argument("scripts", nargs="*")
    parser.add_argument("--character")
    parser.add_argument("--exe")
    parser.add_argument("--blender", default=os.environ.get("BLENDER", "blender"))
    parser.add_argument("--quality", default="High")
    parser.add_argument("--size", default="1280x720")
    parser.add_argument("--keep")
    arguments = parser.parse_args()

    names = arguments.scripts or sorted(
        name[: -len(".film")]
        for name in os.listdir(os.path.join(HERE, "scripts"))
        if name.endswith(".film")
    )
    exe = game(arguments)
    work = arguments.keep or tempfile.mkdtemp(prefix="wormwood_film_")
    for name in names:
        for view, camera in VIEWS:
            title = f"{name}_{view}"
            if arguments.character:
                title += f"_{arguments.character}"
            frames = os.path.join(work, title)
            shutil.rmtree(frames, ignore_errors=True)
            os.makedirs(frames)
            environment = dict(
                os.environ,
                WORMWOOD_CAPTURE=os.path.join(work, f"{title}.png"),
                WORMWOOD_CAPTURE_FRAMES="1000000",
                WORMWOOD_CAPTURE_WARMUP="100",
                WORMWOOD_CAPTURE_TIME="13",
                WORMWOOD_CAPTURE_WEATHER="scattered",
                WORMWOOD_CAPTURE_QUALITY=arguments.quality,
                WORMWOOD_CAPTURE_DISPLAY="windowed",
                WORMWOOD_CAPTURE_RESOLUTION=arguments.size,
                WORMWOOD_CAPTURE_VSYNC="0",
                WORMWOOD_FILM=frames,
                WORMWOOD_FILM_SCRIPT=os.path.join(HERE, "scripts", f"{name}.film"),
                WORMWOOD_FILM_FPS=str(RATE),
            )
            if camera:
                environment["WORMWOOD_FILM_CAMERA"] = FAR.get(name, camera)
            if arguments.character:
                environment["WORMWOOD_PLAYER_CHARACTER"] = arguments.character
            print(f"film: {title}", flush=True)
            with open(os.path.join(work, f"{title}.log"), "w") as log:
                subprocess.run([exe], cwd=ROOT, env=environment, stdout=log, stderr=log, check=True)
            subprocess.run(
                [
                    arguments.blender,
                    "--background",
                    "--factory-startup",
                    "--python",
                    os.path.join(HERE, "encode.py"),
                    "--",
                    frames,
                    os.path.join(os.path.abspath(arguments.out), f"{title}.mp4"),
                    str(RATE),
                ],
                check=True,
                stdout=subprocess.DEVNULL,
            )
    if not arguments.keep:
        shutil.rmtree(work, ignore_errors=True)


main()
