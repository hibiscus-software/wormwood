# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Makes an MP4 (H.264) of a folder of numbered PNG frames, with Blender.

    blender --background --factory-startup --python encode.py -- \
        <frames folder> <out.mp4> [frames a second]

The machine has no ffmpeg of its own; Blender carries one. The frames are
the ones `WORMWOOD_FILM` writes (see `film.py`).
"""

import os
import sys

import bpy


def main():
    arguments = sys.argv[sys.argv.index("--") + 1:]
    folder, out = os.path.abspath(arguments[0]), os.path.abspath(arguments[1])
    rate = int(arguments[2]) if len(arguments) > 2 else 30
    frames = sorted(name for name in os.listdir(folder) if name.endswith(".png"))
    if not frames:
        sys.exit(f"no frames in {folder}")

    scene = bpy.context.scene
    scene.sequence_editor_create()
    strip = scene.sequence_editor.sequences.new_image(
        "film", os.path.join(folder, frames[0]), channel=1, frame_start=1
    )
    for name in frames[1:]:
        strip.elements.append(name)
    width, height = strip.elements[0].orig_width, strip.elements[0].orig_height

    render = scene.render
    render.resolution_x, render.resolution_y = width, height
    render.resolution_percentage = 100
    render.fps, render.fps_base = rate, 1.0
    scene.frame_start, scene.frame_end = 1, len(frames)
    # The frames are finished pictures: no view transform on top of them.
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.look = "None"
    render.image_settings.file_format = "FFMPEG"
    render.ffmpeg.format = "MPEG4"
    render.ffmpeg.codec = "H264"
    render.ffmpeg.constant_rate_factor = "LOW"
    render.ffmpeg.ffmpeg_preset = "GOOD"
    render.ffmpeg.gopsize = rate
    render.ffmpeg.audio_codec = "NONE"
    render.use_file_extension = False
    render.filepath = out
    os.makedirs(os.path.dirname(out), exist_ok=True)
    bpy.ops.render.render(animation=True)
    print(f"encode: {len(frames)} frames, {width}x{height}, to {out}")


main()
