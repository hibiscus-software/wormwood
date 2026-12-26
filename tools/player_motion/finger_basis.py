# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""The straight finger of the pilot's stated angles.

A finger pose states each joint as degrees of flexion, of spread and of
twist (`assets/data/hand_poses.ron`, `angles`). Those are measured from a
straight digit, not from the rest pose, in which the fingers are curled:
a joint's turn in its parent's space is

    rest x STRAIGHT[joint] x about Y (spread) x about Z (flexion) x about X (twist)

`STRAIGHT` was read off the ten poses of pilot 03, whose file states both
the turns and the angles; they agree to 0.04 degrees. The base of the
thumb is not in it: its angles are the turn from rest itself, about Z,
then Y, then X.
"""

STRAIGHT = {
    "index_01_l": (-0.152849, -0.009105, -0.191592, 0.969457),
    "index_01_r": (-0.152850, -0.009105, -0.191592, 0.969457),
    "index_02_l": (0.000000, 0.000000, -0.104528, 0.994522),
    "index_02_r": (0.000000, 0.000000, -0.104528, 0.994522),
    "index_03_l": (0.000000, 0.000000, -0.034899, 0.999391),
    "index_03_r": (0.000000, 0.000000, -0.034899, 0.999391),
    "middle_01_l": (-0.081380, 0.041324, -0.182070, 0.979040),
    "middle_01_r": (-0.081381, 0.041324, -0.182070, 0.979040),
    "middle_02_l": (-0.000000, -0.000000, -0.173648, 0.984808),
    "middle_02_r": (0.000000, -0.000000, -0.173648, 0.984808),
    "middle_03_l": (-0.000000, 0.000000, -0.034899, 0.999391),
    "middle_03_r": (-0.000000, -0.000000, -0.034899, 0.999391),
    "pinky_01_l": (0.008008, 0.206725, -0.190834, 0.959575),
    "pinky_01_r": (0.008007, 0.206725, -0.190834, 0.959575),
    "pinky_02_l": (0.000000, 0.000000, -0.173648, 0.984808),
    "pinky_02_r": (0.000000, -0.000000, -0.173648, 0.984808),
    "pinky_03_l": (-0.000000, -0.000000, -0.034900, 0.999391),
    "pinky_03_r": (-0.000000, 0.000000, -0.034899, 0.999391),
    "ring_01_l": (-0.045027, 0.131034, -0.162711, 0.976897),
    "ring_01_r": (-0.045028, 0.131034, -0.162711, 0.976897),
    "ring_02_l": (-0.000000, -0.000000, -0.216440, 0.976296),
    "ring_02_r": (-0.000000, -0.000000, -0.216440, 0.976296),
    "ring_03_l": (0.000000, 0.000000, -0.043619, 0.999048),
    "ring_03_r": (-0.000000, -0.000000, -0.043619, 0.999048),
    "thumb_02_l": (-0.000000, -0.000000, -0.173648, 0.984808),
    "thumb_02_r": (0.000000, 0.000000, -0.173648, 0.984808),
    "thumb_03_l": (-0.000000, -0.000000, -0.087156, 0.996195),
    "thumb_03_r": (-0.000000, -0.000000, -0.087156, 0.996195),
}
