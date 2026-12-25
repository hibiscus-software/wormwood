# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Downloads the animation sources into `assets/source/animations/`.

    python fetch.py <repo root>

Quaternius, Universal Animation Library 1 and 2 (CC0). The full libraries
(120 and 134 clips) are sold by their author on itch.io; being CC0 they are
also mirrored publicly, and that mirror is what is read here, pinned to one
commit and checked against the checksums below. The 86 clips the mirror
shares with the author's own free downloads were compared and are the same
bytes (docs/decisions/0037-animation-sources.md).

A file already there with the right checksum is left alone.
"""

import hashlib
import os
import sys
import urllib.request

MIRROR = (
    "https://raw.githubusercontent.com/tilakpatell/tilakverse-assets/"
    "85064399bbdacc0e8cc50807179490314bc4ff1c/quaternius/"
)
OUT_DIR = "assets/source/animations/quaternius"
# file: (path in the mirror, sha256)
FILES = {
    "UAL1.glb": (
        "universal-animation-library/Unreal-Godot/UAL1.glb",
        "d1cb4537efa4c06a953ca951e5935062f88c2580ac68e45045592d587bddb43d",
    ),
    "UAL1_RM.glb": (
        "universal-animation-library/Unreal-Godot/UAL1_RM.glb",
        "9caacb49bc1bf22457d9152288f2e5c37ff52e6546706bdf7755102108c55a53",
    ),
    "UAL2.glb": (
        "universal-animation-library-2/Unreal-Godot/UAL2.glb",
        "ad3ae049c7d3d4846133b59dba6218fdabebe05d3aec646caef6665f6c540684",
    ),
    "UAL2_RM.glb": (
        "universal-animation-library-2/Unreal-Godot/UAL2_RM.glb",
        "a295ddb1fe171ed225517e88aa1baeaa3939cd00c775b39c75745c3e6a57060d",
    ),
    "License.txt": (
        "universal-animation-library/License.txt",
        "d77329b05c4c206e76c83285ecdd1e5f2b3df2350ec80657ebdb5a706a0fc0de",
    ),
}


def checksum(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    out_dir = os.path.join(sys.argv[1], OUT_DIR)
    os.makedirs(out_dir, exist_ok=True)
    for name, (path, wanted) in FILES.items():
        target = os.path.join(out_dir, name)
        if os.path.isfile(target) and checksum(target) == wanted:
            print(f"[fetch] {name}: already there")
            continue
        print(f"[fetch] {name}: downloading")
        request = urllib.request.Request(MIRROR + path, headers={"User-Agent": "fetch"})
        partial = target + ".part"
        with urllib.request.urlopen(request) as response, open(partial, "wb") as handle:
            for block in iter(lambda: response.read(1 << 20), b""):
                handle.write(block)
        found = checksum(partial)
        if found != wanted:
            os.remove(partial)
            raise SystemExit(f"{name}: checksum {found}, expected {wanted}; not kept")
        os.replace(partial, target)
    print(f"[fetch] sources in {OUT_DIR}")


if __name__ == "__main__":
    main()
