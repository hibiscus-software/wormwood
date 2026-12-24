#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Draws review pictures of the slice from the generated data.
Usage: preview_slice01.py <data directory> <picture directory>"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

src, dst = Path(sys.argv[1]), Path(sys.argv[2])
dst.mkdir(parents=True, exist_ok=True)
meta = json.loads((src / "slice01.json").read_text())
roads = json.loads((src / "roads.json").read_text())
water = json.loads((src / "water.json").read_text())
hm = meta["height"]
h = np.asarray(Image.open(src / "height.png"), dtype=np.float32) / 65535 * (hm["max_m"] - hm["min_m"]) + hm["min_m"]
lu = np.asarray(Image.open(src / "landuse.png"))
rs = np.asarray(Image.open(src / "road_surface.png"))

COL = {0: (150, 152, 96), 1: (62, 86, 58), 2: (84, 106, 62), 3: (158, 140, 96), 4: (150, 146, 134),
       5: (150, 142, 118), 6: (112, 130, 92), 7: (92, 112, 70), 8: (58, 84, 98), 9: (196, 182, 142),
       10: (70, 98, 110), 11: (140, 134, 122)}
SURF = {1: (62, 62, 64), 2: (128, 120, 108), 3: (132, 108, 80), 4: (190, 172, 132), 5: (168, 146, 110),
        6: (110, 110, 112)}


def font(size):
    for p in ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",):
        try:
            return ImageFont.truetype(p, size)
        except OSError:
            pass
    return ImageFont.load_default()


def shade(hh, cell):
    gz, gx = np.gradient(hh, cell)
    n = np.dstack([-gx * 2.5, np.ones_like(hh), -gz * 2.5])
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    light = np.array([-0.55, 0.62, -0.56])
    return np.clip(n @ light / np.linalg.norm(light), 0, 1)


def render(x0, z0, x1, z1, px_per_m, name, labels=True, contours=1.0):
    c0, c1, r0, r1 = int(x0 + 1000), int(x1 + 1000), int(z0 + 1000), int(z1 + 1000)
    hh, ll = h[r0:r1, c0:c1], lu[r0:r1, c0:c1]
    rgb = np.zeros(hh.shape + (3,), np.float32)
    for k, c in COL.items():
        rgb[ll == k] = c
    depth = np.clip(-hh, 0, 4) / 4
    wet = (ll == 8)
    rgb[wet] = np.array([96, 118, 112]) * (1 - depth[wet, None]) + np.array([30, 52, 66]) * depth[wet, None]
    s = shade(hh, 1.0)
    rgb *= (0.45 + 0.75 * s)[..., None]
    if contours:
        lev = np.floor(hh / contours)
        edge = (lev != np.roll(lev, 1, 0)) | (lev != np.roll(lev, 1, 1))
        edge &= ~wet
        rgb[edge] *= 0.86
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8))
    scale = px_per_m
    img = img.resize((int(img.width * scale), int(img.height * scale)), Image.LANCZOS)
    # Road surfaces from the 0.5 m raster.
    sub = rs[r0 * 2:r1 * 2, c0 * 2:c1 * 2]
    over = np.zeros(sub.shape[:2] + (4,), np.uint8)
    sh = sub[..., 2] > 0
    over[sh, :3] = SURF[2]
    over[sh, 3] = sub[sh, 2]
    for k, c in SURF.items():
        mk = (sub[..., 0] == k) & (sub[..., 1] >= 128)
        over[mk, :3] = c
        over[mk, 3] = 255
    ov = Image.fromarray(over).resize(img.size, Image.LANCZOS)
    img = Image.alpha_composite(img.convert("RGBA"), ov)
    d = ImageDraw.Draw(img)
    to = lambda x, z: ((x - x0) * scale, (z - z0) * scale)
    if scale < 1.2:  # thin lines so narrow paths stay visible when zoomed out
        for r in roads["roads"]:
            pts = [to(p[0], p[2]) for p in r["points"]]
            col = {"path": (232, 214, 170), "track": (120, 92, 60), "forest_track": (200, 180, 140)}.get(r["class"])
            if col:
                d.line(pts, fill=col + (255,), width=1 if r["class"] == "path" else 2)
    if labels:
        f = font(max(int(11 * max(scale, 0.8)), 11))
        for p in meta["pois"]:
            if x0 <= p["x"] <= x1 and z0 <= p["z"] <= z1:
                x, y = to(p["x"], p["z"])
                d.ellipse([x - 3, y - 3, x + 3, y + 3], fill=(20, 20, 20, 255), outline=(255, 255, 255, 255))
                t = f"{p['name']}  {p['y']:+.1f} m"
                d.text((x + 7, y - 7), t, font=f, fill=(255, 255, 255, 255), stroke_width=2, stroke_fill=(20, 20, 20, 255))
        bar = 250 if (x1 - x0) > 900 else 50
        bx, by = 20, img.height - 28
        d.rectangle([bx, by, bx + bar * scale, by + 6], fill=(255, 255, 255, 255), outline=(0, 0, 0, 255))
        d.text((bx, by - 18), f"{bar} m   north is up", font=f, fill=(255, 255, 255, 255), stroke_width=2,
               stroke_fill=(20, 20, 20, 255))
    img.convert("RGB").save(dst / name, quality=90)


render(-1000, -1000, 1000, 1000, 0.8, "slice01_overview.jpg")
render(-80, -700, 680, 40, 2.0, "slice01_town_and_bridge.jpg", contours=0.5)
render(-520, -760, 80, -300, 2.4, "slice01_ford_and_mill.jpg", contours=0.5)
render(-900, 300, -150, 1000, 1.8, "slice01_kalynivka.jpg", contours=0.5)
render(250, 100, 1000, 700, 1.8, "slice01_fuel_station_and_lodge.jpg", contours=1.0)

# Height only, stretched, for a quick look at the relief.
g = np.clip((h + 4) / (h.max() + 4), 0, 1)
Image.fromarray((g * 255).astype(np.uint8)).resize((1024, 1024), Image.LANCZOS).save(dst / "slice01_height_grey.png")
