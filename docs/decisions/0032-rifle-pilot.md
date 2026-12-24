# 0032 · Edit the rifle pilot in Blender

The R4 EarFit rig and BRN-180 packages are the geometry reference. Retain the
round two finger library, event clock and rifle-space grips. Use Blender 4.4.3
two-bone IK with stretch disabled. The hands follow the weapon and the feet
follow floor targets. Lock the four handling boundaries to the Ready pose.
Only the pelvis translates on the exported skeleton.

Run `python tools/player_motion/rebuild.py --help` for local inputs. Build
into `target/player_motion/pilot3`. The nine takes share a marked timeline.
Save hand edits separately before rerunning the scripts. A reviewed Blender
file becomes the reference for subsequent work.

Inspect the baked glTF and the review videos together. Sampled contact gaps
and intersections stay visible in the report. A pouch socket cannot hide
the whole magazine from every view. Keep this pilot outside game assets
until Cody reviews it.
