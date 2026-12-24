#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes the film scripts of the driving controls' checks (handoff V5) and
makes the films and stills in `docs/screenshots/30/`.

    python tools/vehicles/drive_films.py [film names ...] [--exe <game>]
        [--blender <blender>] [--logs <folder>] [--frames] [--scripts-only]
        [--quality <tier>] [--size <width>x<height>]

Each film is a UAZ-469 with the player in it, driven by the player's own
driving keys (`keys`, `tap`, `hold`, `shift` of `src/debug/film.rs`), on
the debug course's tarmac (`course`) or on the meadow where it is placed.
The scripts go to `tools/film/scripts/drive_*.film`; `tools/film/film.py`
films them, one run of the game at a time. `--logs` keeps each run's log
there (the film writes what the jeep is doing four times a second: the
measurements are read from it), and with `--frames` its frames.

A film is in first person from the seat unless it has a `cab`, `watch` or
`tripod` camera. The stills are frames of the films, saved as PNGs beside
them.
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SCRIPTS = os.path.join(ROOT, "tools", "film", "scripts")
OUT = os.path.join(ROOT, "docs", "screenshots", "30")
HEADER = """# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
# Written by tools/vehicles/drive_films.py; change it there.
"""
JEEP = {"WORMWOOD_VEHICLES": "uaz469:weathered:6,-6,0"}
NIGHT = {"WORMWOOD_CAPTURE_TIME": "23", "WORMWOOD_CAPTURE_WEATHER": "clear"}
RAIN = {"WORMWOOD_CAPTURE_WEATHER": "rain"}
# The pad's near end, facing along it.
# To the right of the pad's middle, clear of the kerb: with a driver
# alone the jeep pulls gently to the left (decision 0030), and half a
# kilometre of that is 30 m.
PAD = "course 20 40 0"
STRIP = "course -44 40 0"

# Cameras fixed to the vehicle (its own frame: +X right, +Y up, -Z ahead).
LEVERS = "cab 0.38 1.30 0.12 -0.04 0.80 -0.16"
PEDALS = "cab -0.20 1.12 -0.02 -0.42 0.95 -0.48"
ACROSS = "cab 0.62 1.25 0.15 -0.45 0.85 -0.05"
UNDER = "cab -0.40 0.22 -1.50 -0.40 0.55 -0.20"
DASH = "cab -0.05 1.22 0.05 -0.10 1.02 -0.75"
BEHIND = "watch 0 2.2 7.5"
AHEAD = "watch 1.5 1.6 -8"


class Script:
    """Commands at a running time."""

    def __init__(self, *first):
        self.at = 0.2
        self.lines = []
        self.stills = []
        for command in first:
            self.do(command, 0.0)
        self.wait(0.3)

    def do(self, command, then=0.1):
        self.lines.append((round(self.at, 2), command))
        self.at += then
        return self

    def wait(self, seconds):
        self.at += seconds
        return self

    def still(self, name):
        self.stills.append((name, self.at))
        return self.wait(0.2)

    def end(self):
        return self.wait(0.5).do("end")

    def text(self):
        return HEADER + "".join(f"{at} {command}\n" for at, command in self.lines)

    # The driver's hands and feet.

    def start(self):
        """The key on, the starter until it runs, the handbrake off."""
        self.do("tap ignition", 0.8).do("hold ignition 1", 2.5).do("hold ignition 0", 1.5)
        return self.do("tap handbrake", 0.5)

    def shift(self, gear, lift=True, then=1.6):
        """Lifts off, moves the lever, and gets back on the throttle."""
        if lift:
            self.do("keys 0 0", 0.15)
        self.do(f"shift {gear}", then)
        return self

    def go(self, seconds, right=0):
        return self.do(f"keys {right} 1", seconds)

    def coast(self, seconds, right=0):
        return self.do(f"keys {right} 0", seconds)

    def brake(self, seconds, right=0):
        return self.do(f"keys {right} 0 1", seconds)


def away(script, kmh, right=0):
    """From a standstill in neutral, flat out through the gears to about
    that speed (changing up near 3,800 rpm), and off the throttle."""
    script.shift("1", lift=False)
    # Seconds flat out in each gear before the next, and the speed there.
    for gear, seconds, reached in (("2", 3.4, 25), ("3", 3.0, 39), ("4", 7.0, 65), (None, 30.0, 100)):
        if kmh <= reached:
            last = {"2": 0, "3": 25, "4": 39, None: 65}[gear]
            script.go(max(0.4, seconds * (kmh - last) / (reached - last)), right)
            break
        script.go(seconds, right)
        script.shift(gear, then=1.3)
    return script.coast(0.1, right)


def through_the_gears(script):
    """Away in first, up to fourth, down to second and to a stop."""
    away(script, 75)
    script.shift("3", then=1.3).go(2.0)
    script.shift("2", then=1.3).go(1.5)
    script.brake(4.5).shift("n")
    return script


def start_and_gears(camera=None, view=False):
    """Cold start with the key, away, all four gears up and down, stop,
    reverse, park, engine off, out."""
    script = Script("seat driver", PAD, *([camera] if camera else []))
    if view:
        script.do("view", 0.5).do("look 20 -12 1", 1.0)
    script.wait(1.5).start()
    through_the_gears(script)
    script.shift("r", lift=False).go(2.5).brake(2.5).shift("n")
    script.do("keys 0 0", 0.2).do("tap handbrake", 0.8).do("tap ignition", 2.0)
    script.do("hold_interact 0.6", 3.0)
    return script.end()


def manual(camera=None):
    """`automatic_clutch_always` off, the clutch on its key: a clean
    pull-away, a stall, and a gear ground."""
    script = Script("clutch_always 0", "seat driver", PAD, *([camera] if camera else []))
    script.wait(1.5).start()
    # Clean: clutch down, first, revs up, clutch let up under power.
    script.do("keys 0 0 0 1", 0.4).do("shift 1", 1.3)
    script.do("keys 0 1 0 1", 0.35).do("keys 0 1 0 0", 3.0)
    # Second with the pedal, properly.
    script.do("keys 0 0 0 1", 0.3).do("shift 2", 1.3).do("keys 0 1 0 0", 2.5)
    # Third with the pedal let up before the lever is home: it grinds.
    script.do("keys 0 0 0 1", 0.25).do("shift 3", 0.3).do("keys 0 0 0 0", 2.0)
    script.do("keys 0 0 0 1", 0.3).do("shift 3", 1.3).do("keys 0 1 0 0", 2.0)
    # To a stop on the brake with the clutch down, and out of gear.
    script.do("keys 0 0 1 1", 5.0).do("shift n", 1.2).do("keys 0 0 0 0", 1.0)
    # The stall: first, no throttle, the pedal let straight up.
    script.do("keys 0 0 0 1", 0.4).do("shift 1", 1.3).do("keys 0 0 0 0", 3.0)
    # Braked to a stop in gear with no clutch: it stalls again.
    script.do("keys 0 0 0 1", 0.3).do("shift n", 1.2).do("keys 0 0 0 0", 0.3)
    script.do("hold ignition 1", 2.5).do("hold ignition 0", 1.0)
    script.do("keys 0 0 0 1", 0.4).do("shift 1", 1.3).do("keys 0 1 0 1", 0.35)
    script.do("keys 0 1 0 0", 2.5).do("keys 0 0 1 0", 4.0)
    return script.end()


def refusals(camera=None):
    """Reverse at 20 km/h; low range in two wheel drive and at 20 km/h;
    then low range as it should be taken."""
    script = Script("seat driver", PAD, *([camera] if camera else []))
    script.wait(1.5).start()
    away(script, 22)
    script.do("shift r", 3.5).do("shift n", 1.2)
    script.do("tap range", 2.5)
    script.do("tap front", 1.0).do("tap range", 2.5)
    script.brake(3.5).do("tap range", 1.5)
    script.shift("1", lift=False).go(3.0).brake(3.0).shift("n")
    script.do("tap range", 1.0).do("tap front", 1.0)
    return script.end()


def slalom(kmh, swing, camera=BEHIND):
    """The wheel from side to side by the keys at a steady speed, then
    let go: it centres by itself."""
    script = Script("seat driver", PAD, camera)
    script.wait(1.0).start()
    # The keys are all or nothing: the speed climbs through the slalom,
    # so it is begun below the speed it is named for.
    away(script, kmh - 10)
    # Half a swing first and last, so that the weave is about the line
    # the jeep came in on and it leaves along it.
    script.go(0.5 * swing, -1)
    for _ in range(2):
        script.go(swing, 1).go(swing, -1)
    script.go(swing, 1).go(0.5 * swing, -1)
    # Hands off: the wheel comes back.
    script.go(3.0).brake(5.0).shift("n")
    return script.end()


def hold_80(camera=BEHIND):
    """A steering key held at 80 km/h, then let go."""
    script = Script("seat driver", PAD, camera)
    script.wait(1.0).start()
    away(script, 78)
    # Getting to 80 km/h takes most of the pad, and by then the jeep has
    # pulled to its left side: one key, to the right, let go, and the
    # brakes.
    script.go(1.2, 1).go(1.5).brake(7.0).shift("n")
    return script.end()


def night(camera=None, view=False):
    """Dim, bright, the brake lights, the indicators, the hazards."""
    script = Script("seat driver", PAD, *([camera] if camera else []))
    if view:
        script.do("view", 0.5).do("look 0 -10 1", 1.0)
    script.wait(1.5).start()
    script.do("tap lights", 3.0).still(f"night_dim{'_outside' if camera or view else ''}")
    script.do("tap lights", 3.0).still(f"night_bright{'_outside' if camera or view else ''}")
    script.do("tap lights", 1.5).do("tap lights", 1.5)
    away(script, 35)
    script.do("tap lights", 3.0).do("tap lights", 0.3).do("tap lights", 2.0)
    # Short turns off the throttle: at this speed a second of key is
    # most of a right angle, and the pad is 60 m wide.
    script.do("tap left", 0.5).coast(0.6, -1).coast(2.0)
    script.do("tap right", 0.5).coast(0.9, 1).coast(2.0)
    script.brake(1.0).coast(1.0).brake(3.0).shift("n")
    script.do("keys 0 0", 0.2).do("aim ctrl_hazard", 0.6).do("interact", 4.0).do("interact", 1.5)
    script.do("hold horn 1", 1.0).do("hold horn 0", 0.5)
    return script.end()


def night_front():
    """The lamps from in front of the jeep: off, dipped, main."""
    script = Script("seat driver", PAD, AHEAD)
    script.wait(1.5).do("tap ignition", 1.5)
    script.do("tap lights", 2.5).still("night_dim_front")
    script.do("tap lights", 2.5).still("night_bright_front")
    script.do("tap lights", 1.5)
    return script.end()


def passing():
    """From a tripod on the pad: the jeep comes from 420 m off on dipped
    beams, goes to main beam at about 200 m and passes, braking: the pad
    ends 60 m behind the tripod."""
    script = Script("seat driver", "course 4 -420 180", "tripod 0 1.6 0")
    script.wait(1.0).start().do("tap lights", 1.0)
    away(script, 60)
    script.go(2.0).do("tap lights", 0.1).go(8.5).brake(6.0).shift("n")
    return script.end()


def flat_battery(camera=None):
    """The lights left on: the lamps dim as the battery goes, then go
    out, and the starter does nothing. (The rate is the unit test's: 20 A
    from 60 Ah is three hours. Here the charge is set, not waited for.)"""
    script = Script("seat driver", PAD, *([camera] if camera else []))
    script.wait(1.5).do("tap ignition", 0.8).do("tap lights", 0.5).do("tap lights", 3.0)
    for percent in (30, 20, 14, 8, 4, 2):
        script.do(f"battery {percent}", 2.5)
    script.still(f"flat_battery{'_outside' if camera else ''}")
    script.do("hold ignition 1", 3.0).do("hold ignition 0", 1.5)
    return script.end()


def wipers(folded=False):
    """In the rain from the seat: the wipers on, off (they park), and
    refused with the windshield folded."""
    script = Script("seat driver")
    script.wait(2.0).do("tap ignition", 1.0)
    if folded:
        script.do("open windshield 1", 3.0).do("tap wipers", 3.0)
        script.do("aim ctrl_wiper", 0.6).do("interact", 3.0)
        return script.end()
    script.do("tap wipers", 6.5).still("wipers_rain")
    script.wait(2.0).do("tap wipers", 4.0)
    script.do("aim ctrl_wiper", 0.6).do("interact", 4.0).do("interact", 3.0)
    return script.end()


CONTROLS = ("ctrl_ignition", "ctrl_lights", "ctrl_wiper", "ctrl_hazard", "ctrl_fuel_sel", "ctrl_choke", "ctrl_throttle")


CLOSE_USE = {
    "ctrl_ignition": ["ignition"],
    "ctrl_lights": ["lights"],
    "ctrl_wiper": ["wipers"],
    "ctrl_hazard": ["hazard"],
    "ctrl_fuel_sel": ["tank_r", "tank_l"],
    "ctrl_choke": ["choke"],
    "ctrl_throttle": ["throttle"],
}


def dash_controls(camera=None):
    """Every dashboard control with F from the driver's seat, the lights
    from the passenger's, and the passenger pressing the driving keys."""
    script = Script("seat driver", *([camera] if camera else []))
    script.wait(2.0)
    for control in CONTROLS:
        presses = 3 if control == "ctrl_lights" else 2
        if not camera:
            script.do(f"aim {control}", 0.8)
            script.still(f"control_{control}")
        for press in range(presses):
            if camera:
                # F cannot be aimed from a camera that is not the eyes.
                use = CLOSE_USE[control]
                script.do(f"use {use[press % len(use)]}", 1.2)
                script.still(f"control_{control}_{press + 1}")
            else:
                script.do("interact", 1.2)
    # Back off, and the key and starter by F and by the key.
    script.do("aim ctrl_ignition", 0.6).do("interact", 1.0)
    script.do("seat passenger", 1.5)
    for _ in range(3):
        script.do("aim ctrl_lights", 0.8).do("interact", 1.2)
    script.do("aim ctrl_ignition", 0.8).wait(1.0)
    # The passenger has no controls: none of this does anything.
    script.do("look 0 0 0.5", 0.8).do("keys 1 1", 1.5).do("tap handbrake", 0.5)
    script.do("tap lights", 0.5).do("hold ignition 1", 1.5).do("hold ignition 0", 0.5)
    script.do("shift 1", 2.0).do("keys 0 0", 1.0)
    return script.end()


def legs():
    """The driver's legs against the pedals, the column and the gear
    lever in every gear, from the seat and from below."""
    script = Script("seat driver")
    script.wait(1.0).do("look 0 -55", 0.6).still("legs_from_seat")
    for name, camera in (("levers", LEVERS), ("pedals", PEDALS), ("across", ACROSS), ("under", UNDER)):
        script.do(camera, 1.0).still(f"legs_{name}")
    script.do(LEVERS, 0.3)
    for gear in ("1", "2", "3", "4", "r", "n"):
        script.do(f"shift {gear}", 1.6).still(f"legs_gear_{gear}")
    script.do(UNDER, 0.3)
    for gear in ("1", "3", "r", "n"):
        script.do(f"shift {gear}", 1.6).still(f"legs_under_gear_{gear}")
    return script.end()


def wheel_and_pedals():
    """The steering wheel and the pedals under the keys, from the seat
    and at the pedals."""
    script = Script("seat driver")
    script.wait(1.0).do("look 0 -30", 0.6)
    script.do("keys -1 0", 1.5).do("keys 1 0", 2.0).do("keys 0 0", 1.0)
    script.do(PEDALS, 0.5).do("keys 0 1", 1.0).do("keys 0 0 1", 1.0).do("keys 0 0 0 1", 1.0)
    script.do("keys 0 0", 1.0)
    return script.end()


# name: (script, the game's variables)
FILMS = {
    "drive_start_gears": (start_and_gears(), JEEP),
    "drive_start_gears_levers": (start_and_gears(LEVERS), JEEP),
    "drive_start_gears_outside": (start_and_gears(BEHIND), JEEP),
    "drive_third_person": (start_and_gears(view=True), JEEP),
    "drive_manual": (manual(), JEEP),
    "drive_manual_levers": (manual(LEVERS), JEEP),
    "drive_refusals": (refusals(), JEEP),
    "drive_slalom_40": (slalom(40, 1.0), JEEP),
    "drive_slalom_60": (slalom(60, 0.9), JEEP),
    "drive_slalom_60_seat": (slalom(60, 0.9, "look 0 -8"), JEEP),
    "drive_hold_80": (hold_80(), JEEP),
    "drive_night": (night(), dict(JEEP, **NIGHT)),
    "drive_night_outside": (night(BEHIND), dict(JEEP, **NIGHT)),
    "drive_night_front": (night_front(), dict(JEEP, **NIGHT)),
    "drive_night_third_person": (night(view=True), dict(JEEP, **NIGHT)),
    "drive_night_passing": (passing(), dict(JEEP, **NIGHT)),
    "drive_flat_battery": (flat_battery(), dict(JEEP, **NIGHT)),
    "drive_flat_battery_outside": (flat_battery(AHEAD), dict(JEEP, **NIGHT)),
    "drive_wipers_rain": (wipers(), dict(JEEP, **RAIN)),
    "drive_wipers_folded": (wipers(folded=True), dict(JEEP, **RAIN)),
    "drive_dash_controls": (dash_controls(), JEEP),
    "drive_dash_controls_close": (dash_controls(DASH), JEEP),
    "drive_legs": (legs(), JEEP),
    "drive_wheel_pedals": (wheel_and_pedals(), JEEP),
}


def main(films=None, out=OUT, description=None):
    """Writes the scripts of `films` (this file's own if none are given)
    and films them into `out`."""
    films = films or FILMS
    parser = argparse.ArgumentParser(description=description or __doc__.split("\n")[0])
    parser.add_argument("films", nargs="*")
    parser.add_argument("--exe")
    parser.add_argument(
        "--blender",
        default=os.environ.get("BLENDER", "blender"),
    )
    parser.add_argument("--logs")
    parser.add_argument("--frames", action="store_true")
    parser.add_argument("--scripts-only", action="store_true")
    parser.add_argument("--quality", default="High")
    parser.add_argument("--size", default="1280x720")
    arguments = parser.parse_args()
    for name, (script, _) in films.items():
        with open(os.path.join(SCRIPTS, f"{name}.film"), "w", newline="\n") as file:
            file.write(script.text())
    if arguments.scripts_only:
        return
    os.makedirs(out, exist_ok=True)
    for name in arguments.films or films:
        script, variables = films[name]
        rate = 144 if name.endswith("_144") else 30
        work = arguments.logs or tempfile.mkdtemp(prefix="wormwood_drive_")
        command = [
            sys.executable,
            os.path.join(ROOT, "tools", "film", "film.py"),
            out,
            name,
            "--view",
            "scripted",
            "--fps",
            str(rate),
            "--keep",
            work,
            "--quality",
            arguments.quality,
            "--size",
            arguments.size,
            "--blender",
            arguments.blender,
        ]
        if arguments.exe:
            command += ["--exe", arguments.exe]
        subprocess.run(command, env=dict(os.environ, **variables), check=True)
        frames = os.path.join(work, name)
        for still, at in script.stills:
            shutil.copyfile(
                os.path.join(frames, f"{round(at * rate):05}.png"),
                os.path.join(out, f"{still}.png"),
            )
        # The frames are not kept unless asked, only what the game said.
        if not (arguments.logs and arguments.frames):
            shutil.rmtree(frames if arguments.logs else work, ignore_errors=True)


if __name__ == "__main__":
    main()
