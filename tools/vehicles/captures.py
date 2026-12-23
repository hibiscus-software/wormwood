#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""The stills and the frame-time figures of the vehicle import (handoff V1).

    python tools/vehicles/captures.py stills [names ...] [--exe <game>]
    python tools/vehicles/captures.py measure [--exe <game>] [--tiers High,Ultra]

`stills` saves to `docs/screenshots/26/`: each finish of the UAZ-469 and of
its wreck with every detail level held side by side (level 0 on the left),
at noon and at night (seven stops over, or it is black), dry and in rain, and the glass from outside and from
the driver's seat. Names pick some of them (a prefix is enough).

`measure` runs the usual open-field view (`WORMWOOD_CAPTURE_SHOT=field`,
13:00, clear, vsync off, 900 frames of warm-up and 600 measured) at
1920 x 1080 offscreen with 0, 1, 10 and 50 parked UAZ-469s in view, and
prints the frame time, the GPU time and the most video memory in use (from
`nvidia-smi`, the whole card: read it against the empty scene's).

The game is run once for each, one run at a time, and never while another
copy of it is running. Without `--exe` the release build is used.
"""

import argparse
import math
import os
import re
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "docs", "screenshots", "26")
SIZE = "1920x1080"

# Time of day and weather of each still: (name, hour, preset, wetness,
# exposure). 23:00 has no light but the stars and is black as the game
# exposes it, so the night stills are seven stops over: enough to see the
# paint, and that nothing glows.
CONDITIONS = (
    ("noon_dry", "13", "scattered", None, None),
    ("noon_rain", "13", "rain", "1", None),
    ("night_dry", "23", "clear", None, "7"),
    ("night_rain", "23", "rain", "1", "7"),
)
VEHICLES = (
    ("uaz469", ("weathered", "clean", "civilian", "dark_green"), 4),
    ("uaz469_wreck", ("burnt", "rusted"), 3),
)


def running():
    listed = subprocess.run(
        ["tasklist", "/FI", "IMAGENAME eq wormwood.exe", "/NH"],
        capture_output=True,
        text=True,
        check=True,
    )
    return "wormwood.exe" in listed.stdout


def run(exe, variables, log):
    """One run of the game, with what it logged."""
    if running():
        sys.exit("the game is already running: one capture at a time")
    with open(log, "w") as file:
        subprocess.run(
            [exe],
            cwd=ROOT,
            env=dict(os.environ, **variables),
            stdout=file,
            stderr=file,
            check=True,
        )
    with open(log, errors="replace") as file:
        return file.read()


# Level ground (under 5 degrees) in the open field east of the start.
FLAT = (88.0, -24.0)


def row(vehicle, finish, levels):
    """Every level of one finish, side by side on the level ground, noses
    to the north-west, level 0 to the north (the left of a view to the
    east)."""
    spacing = 4.5
    width = spacing * (levels - 1)
    return ";".join(
        f"{vehicle}:{finish}:{FLAT[0]},{FLAT[1] + spacing * level - width / 2:.2f},55:{level}"
        for level in range(levels)
    )


def stills():
    """Name, vehicles, camera place, view and conditions of every still."""
    shots = []
    for vehicle, finishes, levels in VEHICLES:
        for finish in finishes:
            for condition in CONDITIONS:
                shots.append(
                    (
                        f"{vehicle}_{finish}_{condition[0]}",
                        row(vehicle, finish, levels),
                        f"{FLAT[0] - 7.5},{FLAT[1]},1.6",
                        "90,-5",
                        condition,
                    )
                )
    # The glass: a UAZ-469 on the level ground, nose to the east.
    parked = f"uaz469:weathered:{FLAT[0]},{FLAT[1]},270"
    for condition in CONDITIONS[:2]:
        shots.append((f"glass_outside_{condition[0]}", parked, f"{FLAT[0] + 3.2},{FLAT[1] - 2.6},1.5", "231,-6", condition))
        shots.append((f"glass_inside_{condition[0]}", parked, f"{FLAT[0] - 0.35},{FLAT[1] - 0.42},1.42", "90,-4", condition))
    return shots


def take_stills(arguments):
    os.makedirs(OUT, exist_ok=True)
    work = tempfile.mkdtemp(prefix="wormwood_vehicle_stills_")
    for name, vehicles, place, view, (_, hour, weather, wetness, exposure) in stills():
        if arguments.names and not any(name.startswith(prefix) for prefix in arguments.names):
            continue
        variables = dict(
            WORMWOOD_CAPTURE=os.path.join(OUT, f"{name}.png"),
            WORMWOOD_CAPTURE_SIZE=SIZE,
            WORMWOOD_CAPTURE_POS=place,
            WORMWOOD_CAPTURE_VIEW=view,
            WORMWOOD_CAPTURE_TIME=hour,
            WORMWOOD_CAPTURE_WEATHER=weather,
            WORMWOOD_CAPTURE_QUALITY=arguments.quality,
            WORMWOOD_CAPTURE_WARMUP="360",
            WORMWOOD_CAPTURE_FRAMES="30",
            WORMWOOD_VEHICLES=vehicles,
        )
        if wetness:
            variables["WORMWOOD_CAPTURE_WETNESS"] = wetness
        if exposure:
            variables["WORMWOOD_CAPTURE_EV"] = exposure
        print(f"still: {name}", flush=True)
        run(arguments.exe, variables, os.path.join(work, f"{name}.log"))


def parked(count):
    """`count` UAZ-469s in rows of five in front of the field view (azimuth
    135), the first row 10 m out and the rows 6 m apart."""
    azimuth = math.radians(135.0)
    forward = (math.sin(azimuth), -math.cos(azimuth))
    right = (math.cos(azimuth), math.sin(azimuth))
    places = []
    for at in range(count):
        along = 10.0 + 6.0 * (at // 5)
        across = 4.0 * (at % 5 - 2) if count > 1 else 0.0
        x = forward[0] * along + right[0] * across
        z = forward[1] * along + right[1] * across
        places.append(f"uaz469:weathered:{x:.2f},{z:.2f},20")
    return ";".join(places)


class VideoMemory:
    """The most video memory in use on the card while a run lasts, MiB."""

    def __init__(self):
        self.most = 0
        self.stop = threading.Event()
        self.thread = threading.Thread(target=self.watch, daemon=True)

    def read(self):
        try:
            out = subprocess.run(
                ["nvidia-smi", "--query-gpu=memory.used", "--format=csv,noheader,nounits"],
                capture_output=True,
                text=True,
                check=True,
            )
            return int(out.stdout.split()[0])
        except (OSError, subprocess.CalledProcessError, ValueError, IndexError):
            return 0

    def watch(self):
        while not self.stop.is_set():
            self.most = max(self.most, self.read())
            time.sleep(1.0)

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *_):
        self.stop.set()
        self.thread.join()


def measure(arguments):
    os.makedirs(OUT, exist_ok=True)
    work = tempfile.mkdtemp(prefix="wormwood_vehicle_measure_")
    print("| Tier | UAZ-469s | Frame, mean | p99 | GPU, mean | Video memory in use |")
    print("| --- | --- | --- | --- | --- | --- |")
    for tier in arguments.tiers.split(","):
        for count in (0, 1, 10, 50):
            name = f"field_{tier.lower()}_{count}"
            variables = dict(
                WORMWOOD_CAPTURE=os.path.join(OUT, f"{name}.png"),
                WORMWOOD_CAPTURE_SIZE=SIZE,
                WORMWOOD_CAPTURE_SHOT="field",
                WORMWOOD_CAPTURE_TIME="13",
                WORMWOOD_CAPTURE_WEATHER="clear",
                WORMWOOD_CAPTURE_QUALITY=tier,
                WORMWOOD_CAPTURE_VSYNC="0",
                WORMWOOD_CAPTURE_WARMUP="900",
                WORMWOOD_CAPTURE_FRAMES="600",
            )
            if count:
                variables["WORMWOOD_VEHICLES"] = parked(count)
            before = VideoMemory().read()
            with VideoMemory() as memory:
                log = run(arguments.exe, variables, os.path.join(work, f"{name}.log"))
            frame = re.search(r"capture: \d+ frames, mean ([\d.]+) ms.*?p99 ([\d.]+) ms", log)
            gpu = re.search(r"capture gpu: mean ([\d.]+) ms", log)
            print(
                f"| {tier} | {count} | {frame.group(1) if frame else '?'} ms "
                f"| {frame.group(2) if frame else '?'} ms "
                f"| {gpu.group(1) if gpu else '?'} ms "
                f"| {memory.most} MiB ({before} MiB before the run) |",
                flush=True,
            )


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("what", choices=("stills", "measure"))
    parser.add_argument("names", nargs="*")
    parser.add_argument("--exe", default=os.path.join(ROOT, "target", "release", "wormwood.exe"))
    parser.add_argument("--quality", default="Ultra")
    parser.add_argument("--tiers", default="High,Ultra")
    arguments = parser.parse_args()
    arguments.exe = os.path.abspath(arguments.exe)
    if arguments.what == "stills":
        take_stills(arguments)
    else:
        measure(arguments)


if __name__ == "__main__":
    main()
