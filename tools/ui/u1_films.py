#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Writes the film scripts of the interaction placement and vehicle HUD
checks (handoff U1) and makes the films and stills in `docs/screenshots/32/`.

    python tools/ui/u1_films.py [run names ...] [--exe <game>]
        [--blender <blender>] [--logs <folder>] [--list]

A run is a film in one window size with one set of interface settings
(`WORMWOOD_HUD_EXAMPLE` of `src/debug/hud.rs`): `door@1080`, `door@720`,
`door@1080_s130`, `sky_offers@1080_above`. Without names every run is
made, one run of the game at a time. A film is kept of the plain 1080p
runs only; the others leave their stills.

The films: `prompt` (a thing to take, a dressing used, used with nothing
to treat and given up for a sprint), `door` (the selector on a door, by
the wheel), `hood` (the condition panel of a bare jeep with the hood
open, the check key tapped and held, a battery fitted with and without
its tools), `worn` (a jeep with its spare, a wheel gone and two fluids
out), `shift` (the strip from outside, the shifter held, a gear engaged,
and on the move in neutral third taken and first refused), `strip`
(through 100 km/h, the lights dipped and on main beam) and
`sky_<example>` (an example at the aim point over the grass and against
the sky). `menu` is no film: a still of Settings, Interface.
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools", "vehicles"))

import drive_films as base  # noqa: E402
import parts_films as parts  # noqa: E402
from drive_films import PAD, Script  # noqa: E402

base.HEADER = base.HEADER.replace("tools/vehicles/parts_films.py", "tools/ui/u1_films.py")

OUT = os.path.join(ROOT, "docs", "screenshots", "32")
RATE = 30
JEEP = {"WORMWOOD_VEHICLES": "uaz469:weathered:6,-6,0"}
# The spare on its carrier and the front left wheel gone.
WORN = {
    "WORMWOOD_VEHICLES": "uaz469:weathered:6,-6,0:-:only=battery+radiator+plugs+wheel_fr+wheel_rl+wheel_rr+spare"
}
GAUZE = dict(JEEP, WORMWOOD_ITEMS="MED_DRESS_GAUZE")
CLEAR = {"WORMWOOD_CAPTURE_WEATHER": "clear"}


def bleed(script, again=False):
    """A light bleed of the chosen zone, by the F9 panel (which keeps its
    row from one time to the next)."""
    script.do("vitals", 0.3)
    if not again:
        script.do("panel down", 0.2).do("panel down", 0.2)
    return script.do("panel enter", 0.3).do("vitals", 0.4)


def prompt():
    """One thing to take; a dressing used to its end; used again with
    nothing to treat; used and given up for a sprint."""
    script = Script(parts.PACK)
    script.wait(1.0).do("near MED_DRESS_GAUZE", 0.5).do("near MED_DRESS_GAUZE", 0.8)
    script.still("u1_offer")
    script.do("look 0 20 0.4", 0.8).still("u1_offer_lost")
    script.do("gear give MED_DRESS_IPP1", 0.5).do("gear shortcut MED_DRESS_IPP1", 0.5)
    script.do("look 90 -15 0.4", 0.8)
    bleed(script)
    script.do("quick 4", 0.4).still("u1_use_begun").wait(1.0).still("u1_use_half")
    script.wait(1.5).still("u1_use_result").wait(2.4).still("u1_use_cleared")
    script.do("quick 4", 0.4).still("u1_use_refused").wait(2.0)
    bleed(script, again=True)
    script.do("quick 4", 1.2).still("u1_use_again").do("sprint 1", 0.0).do("move 0 1", 0.5)
    script.still("u1_use_cancelled").do("sprint 0", 0.0).do("move 0 0", 2.4)
    script.still("u1_use_cancel_cleared")
    return script.end()


def door():
    """The driver's door: every line by the wheel, the door opened, the
    lines again and the target lost."""
    script = Script()
    script.wait(1.0).do("stand -2.0 -0.3", 0.5).do("aim col_door_fl", 0.3)
    script.do("aim col_door_fl", 0.8).still("u1_door_1")
    for line in range(2, 5):
        script.do("wheel -1", 0.5).still(f"u1_door_{line}")
    script.do("wheel 1", 0.4).do("wheel 1", 0.4).do("wheel 1", 0.5).still("u1_door_back")
    script.do("interact", 1.4).still("u1_door_open")
    script.do("look 270 30 0.4", 0.9).still("u1_door_lost")
    return script.end()


def hood():
    """A bare jeep with the hood open: the short list, the check key
    tapped and held, the look taken away; then a battery asked for
    without its tools, fitted with them, and the list again."""
    script = Script("kit", "tools 1", parts.PACK)
    script.wait(1.0)
    parts.at(script, "hood").still("u1_hood_closed")
    parts.press(script, then=1.6)
    parts.at(script, "battery").still("u1_condition_short")
    script.do("hud 0.1", 0.6).still("u1_condition_tap").wait(3.6).still("u1_condition_tap_over")
    script.do("hud 2.5", 1.5).still("u1_condition_hold").wait(1.6).still("u1_condition_let_go")
    script.do("look 270 0 0.4", 0.9).still("u1_condition_away")
    # In both hands, with no wrench set carried: refused.
    parts.take(script, "battery", line=1)
    parts.at(script, "battery").still("u1_fit_offer")
    script.do("interact", 0.5).still("u1_fit_refused").wait(2.0).still("u1_fit_refusal_over")
    parts.down(script)
    parts.take(script, "wrench")
    parts.take(script, "battery", line=1)
    parts.at(script, "battery")
    script.do("interact", 0.4).still("u1_fit_begun").wait(2.6).still("u1_fit_half")
    # A new offer comes before an old result: the look is taken off the
    # battery as the work ends, and brought back.
    script.wait(3.1).do("look 270 5 0", 0.5).still("u1_fit_result").wait(2.0)
    script.still("u1_fit_cleared")
    parts.at(script, "battery").still("u1_fit_offer_after")
    script.do("hud 0.1", 0.6).still("u1_condition_fitted")
    return script.end()


def worn():
    """A jeep with its spare but no front left wheel, no coolant and a dry
    right tank: the spare does not stand in for the wheel, and nothing
    in a tank is not a tank missing."""
    script = Script("open hood 1", "fluid coolant 0", "fluid right 0", "battery 4")
    script.wait(1.0)
    parts.at(script, "battery").still("u1_worn_short")
    script.do("hud 2.0", 1.0).still("u1_worn_full").wait(1.5)
    return script.end()


def lever(script, gear, name):
    """The lever dragged at a gear, in stills on its way and after."""
    script.do(f"drag {gear}", 0.2)
    for at in range(1, 4):
        script.still(f"{name}_{at}").wait(0.15)
    return script.wait(1.0).still(f"{name}_over")


def shift():
    """From the eyes and from outside: the shifter held, first and second
    engaged with the clutch; then on the move in neutral, third asked
    for (its synchromesh takes it) and first asked for and refused (it
    has none)."""
    script = Script("clutch_always 0", "seat driver", PAD)
    script.wait(1.5).still("u1_cockpit").start()
    script.do("hold shifter 1", 0.6).still("u1_shifter_held").do("hold shifter 0", 0.3)
    script.do("view", 0.8).do("look 20 -12 0.5", 1.0).still("u1_strip_outside")
    script.do("keys 0 0 0 1", 0.4).do("drag 1", 0.3).still("u1_shift_asking").wait(1.0)
    script.still("u1_shift_engaged").do("keys 0 1 0 1", 0.35).do("keys 0 1 0 0", 3.0)
    script.do("keys 0 0 0 1", 0.3).do("drag 2", 1.3).do("keys 0 1 0 0", 3.5)
    script.do("tap lights", 0.6).still("u1_strip_lights").do("tap lights", 0.6)
    script.still("u1_strip_main")
    script.do("keys 0 0 0 1", 0.3).do("drag n", 1.0).do("keys 0 0 0 0", 0.4)
    lever(script, "1", "u1_outside_refused")
    lever(script, "3", "u1_outside_third")
    script.do("keys 0 0 0 1", 0.3).do("drag n", 1.0).do("keys 0 0 0 0", 0.4)
    script.do("tap front", 0.8).still("u1_strip_4wd")
    script.do("view", 0.8)
    lever(script, "1", "u1_shift_refused")
    lever(script, "3", "u1_shift_third")
    script.do("keys 0 0 1 1", 4.0).do("view", 0.8).do("tap handbrake", 0.6)
    script.still("u1_strip_handbrake").do("keys 0 0 0 0", 0.5)
    return script.end()


def strip():
    """Flat out through 100 km/h in the view from outside, the lights
    dipped and then on main beam."""
    script = Script("seat driver", PAD)
    script.wait(1.0).do("view", 0.5).do("look 20 -12 0.5", 1.0).start()
    script.do("tap lights", 0.3)
    base.away(script, 100)
    script.go(12.0).do("tap lights", 1.0).go(1.0).brake(9.0).shift("n")
    return script.end()


def sky():
    """Whatever the examples put at the aim point, over the grass and
    against the sky; the wheel moves the selector's highlight."""
    script = Script()
    script.wait(0.8).do("look 0 -35 0.3", 0.9).still("grass")
    script.do("wheel -1", 0.4).do("wheel -1", 0.4).still("grass_scrolled")
    script.do("wheel -1", 0.3).do("wheel -1", 0.3).do("wheel -1", 0.4).still("grass_last")
    script.do("look 200 40 0.3", 0.9).still("sky")
    return script.end()


FILMS = {
    "prompt": (prompt(), GAUZE),
    "door": (door(), JEEP),
    "hood": (hood(), parts.BARE),
    "worn": (worn(), WORN),
    "shift": (shift(), JEEP),
    "strip": (strip(), JEEP),
    "sky": (sky(), CLEAR),
}
# A window as large as the monitor has to be borderless; the ultrawide one
# is 43:18 at the height of 720p, which fits a 1080p monitor.
SIZES = {
    "720": ("1280x720", "windowed"),
    "1080": ("1920x1080", "borderless"),
    "wide": ("1720x720", "windowed"),
}
SETTINGS = {
    "s80": "scale=0.8",
    "s130": "scale=1.3",
    "contrast": "contrast",
    "above": "placement=above",
    "offset": "placement=offset",
    "full": "condition=full",
    "off": "condition=off",
    "hudoff": "hud=off",
    "gate": "hud=off,gate",
    "noprompts": "prompts=off",
    "longkey": "longkey",
}
# The weather and the hour of a run, in place of a setting.
SKIES = {
    "rain": {"WORMWOOD_CAPTURE_WEATHER": "rain"},
    "night": {"WORMWOOD_CAPTURE_TIME": "23"},
}
EXAMPLES = {
    "offer": "prompt",
    "two": "offers=2",
    "offers": "offers=6",
    "work": "work",
    "refusal": "refusal",
    "result": "result",
}


# The stills kept of a run with settings: what the setting changes.
KEPT = {
    "prompt": ("u1_offer", "u1_use_half", "u1_use_result", "u1_use_refused"),
    "door": ("u1_door_1", "u1_door_2"),
    "hood": ("u1_condition_short", "u1_condition_hold", "u1_fit_refused", "u1_fit_half"),
    "shift": (
        "u1_cockpit",
        "u1_shifter_held",
        "u1_strip_outside",
        "u1_outside_refused_2",
        "u1_strip_main",
    ),
    "strip": (),
}


def kept(film, example, how):
    """Whether a still of that run goes to the stills folder."""
    if film == "sky":
        if how == "1080" and example == "offers":
            return lambda still: True
        if how in ("1080", "720", "1080_contrast", "1080_rain", "1080_night"):
            return lambda still: still in ("grass", "sky")
        return lambda still: still == "grass"
    if how in ("1080", "720", "wide"):
        return lambda still: True
    return lambda still: still in KEPT[film]


def runs():
    """Every run by name: the film, its window and its settings."""
    names = []
    for film in ("prompt", "door", "hood", "shift"):
        names += [f"{film}@1080", f"{film}@720"]
        names += [f"{film}@1080_{how}" for how in ("s80", "s130", "contrast")]
    names += ["worn@1080", "worn@720", "door@wide", "shift@wide", "strip@1080"]
    names += ["door@1080_above", "door@1080_offset", "door@1080_noprompts"]
    names += ["hood@1080_full", "hood@1080_off", "shift@1080_hudoff", "shift@1080_gate"]
    for example in EXAMPLES:
        names += [f"sky_{example}@1080"]
    names += [f"sky_{example}@720" for example in ("offer", "offers", "work")]
    names += ["sky_offer@1080_contrast", "sky_offers@1080_contrast"]
    for how in ("above", "offset", "longkey", "s80", "s130"):
        names += [f"sky_offer@1080_{how}", f"sky_offers@1080_{how}"]
    names += ["sky_work@1080_above", "sky_result@1080_above", "sky_offers@720_s80"]
    names += ["sky_offers@1080_rain", "sky_offers@1080_night", "sky_work@1080_rain"]
    names += ["shift@720_night"]
    names += ["menu@1080", "menu@720", "menu@wide"]
    return names


def menu(size, display, exe, out):
    """A still of Settings, Interface, over the game."""
    for profile in ("release", "debug"):
        built = os.path.join(ROOT, "target", profile, "wormwood.exe")
        if not exe and os.path.exists(built):
            exe = built
    environment = dict(
        os.environ,
        WORMWOOD_CAPTURE=out,
        WORMWOOD_CAPTURE_MENU="settings/interface",
        WORMWOOD_CAPTURE_OVERLAY="0",
        WORMWOOD_CAPTURE_TIME="13",
        WORMWOOD_CAPTURE_WEATHER="scattered",
        WORMWOOD_CAPTURE_QUALITY="High",
        WORMWOOD_CAPTURE_DISPLAY=display,
        WORMWOOD_CAPTURE_RESOLUTION=size,
    )
    subprocess.run([exe], cwd=ROOT, env=environment, check=True, stdout=subprocess.DEVNULL)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("runs", nargs="*")
    parser.add_argument("--exe")
    parser.add_argument("--blender", default=os.environ.get("BLENDER", "blender"))
    parser.add_argument("--logs")
    parser.add_argument("--list", action="store_true")
    arguments = parser.parse_args()
    if arguments.list:
        print("\n".join(runs()))
        return
    for name, (script, _) in FILMS.items():
        with open(os.path.join(base.SCRIPTS, f"u1_{name}.film"), "w", newline="\n") as file:
            file.write(script.text())
    os.makedirs(OUT, exist_ok=True)
    for run in arguments.runs or runs():
        film, _, how = run.partition("@")
        size, _, setting = how.partition("_")
        if film == "menu":
            print(f"run: {run}", flush=True)
            menu(*SIZES[size], arguments.exe, os.path.join(OUT, f"u1_settings_interface_{how}.png"))
            continue
        film, _, example = film.partition("_")
        script, variables = FILMS[film]
        wanted = [EXAMPLES[example]] if example else []
        if setting in SKIES:
            variables = dict(variables, **SKIES[setting])
        elif setting:
            wanted.append(SETTINGS[setting])
        # At 100% unless the run is of another scale, whatever the
        # settings file has.
        if not setting.startswith("s"):
            wanted.append("scale=1")
        variables = dict(variables, WORMWOOD_HUD_EXAMPLE=",".join(wanted))
        work = arguments.logs or tempfile.mkdtemp(prefix="wormwood_u1_")
        out = os.path.join(work, "films")
        os.makedirs(out, exist_ok=True)
        command = [
            sys.executable,
            os.path.join(ROOT, "tools", "film", "film.py"),
            out,
            f"u1_{film}",
            "--view",
            "scripted",
            "--fps",
            str(RATE),
            "--keep",
            work,
            "--size",
            SIZES[size][0],
            "--display",
            SIZES[size][1],
            "--blender",
            arguments.blender,
        ]
        if arguments.exe:
            command += ["--exe", arguments.exe]
        print(f"run: {run}", flush=True)
        subprocess.run(command, env=dict(os.environ, **variables), check=True)
        frames = os.path.join(work, f"u1_{film}")
        tag = run.replace("@", "_")
        keep = kept(film, example, how)
        for still, at in script.stills:
            if not keep(still):
                continue
            name = f"u1_{tag}_{still}" if example else f"{still}_{how}"
            shutil.copyfile(
                os.path.join(frames, f"{round(at * RATE):05}.png"),
                os.path.join(OUT, f"{name}.png"),
            )
        if how == "1080" and not example:
            shutil.copyfile(
                os.path.join(out, f"u1_{film}.mp4"), os.path.join(OUT, f"u1_{film}.mp4")
            )
        if arguments.logs:
            shutil.copyfile(
                os.path.join(work, f"u1_{film}.log"), os.path.join(work, f"{tag}.log")
            )
        else:
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
