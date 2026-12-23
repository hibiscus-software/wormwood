#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Procedural generator for the gunmetal-wireframe UI texture set (menus and HUD).

Usage: python3 tools/ui/gen_ui_textures.py [assets/ui/textures]

Rules from docs/ui/UI_STYLE.md and docs/ui/HUD_STYLE.md that this file enforces:
  * textures are authored at 2x the 1080p logical canvas;
  * fills, decals and icons are white-on-transparent and get their colour in code;
  * hairlines are never baked into a texture (Bevy node borders draw them).
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

D = 2  # texture pixels per logical pixel


def pnoise(h, w, beta, seed):
    """1/f^beta noise, exactly periodic over (h, w), normalised to 0..1."""
    rng = np.random.default_rng(seed)
    spec = np.fft.fft2(rng.standard_normal((h, w)))
    fy, fx = np.fft.fftfreq(h)[:, None], np.fft.fftfreq(w)[None, :]
    f = np.sqrt(fy * fy + fx * fx)
    f[0, 0] = 1.0
    out = np.real(np.fft.ifft2(spec / f ** beta))
    lo, hi = np.percentile(out, [0.5, 99.5])
    return np.clip((out - lo) / (hi - lo), 0, 1).astype(np.float32)


def save_white(alpha, path, value=1.0):
    """Write a white (or grey) RGBA image whose only information is alpha."""
    h, w = alpha.shape
    out = np.empty((h, w, 4), np.float32)
    out[..., :3] = value if np.isscalar(value) else value[..., None]
    out[..., 3] = np.clip(alpha, 0, 1)
    Image.fromarray((out * 255 + 0.5).astype(np.uint8), "RGBA").save(path)
    print("wrote", path)


def make_surfaces(out):
    # noise_fine: gunmetal grain, seamless 128x128 logical tile
    S = 128 * D
    n = 0.6 * pnoise(S, S, 0.5, 3) + 0.4 * pnoise(S, S, 1.6, 4)
    save_white(np.ones((S, S), np.float32), out / "surfaces/noise_fine.png", value=n)

    # sheen_v: top-lit gradient for tabs and buttons, stretched to fit
    H = 32 * D
    g = np.linspace(1, 0, H, dtype=np.float32) ** 1.6
    g += (np.random.default_rng(5).random(H).astype(np.float32) - 0.5) / 255
    save_white(np.repeat(g[:, None], 4, 1), out / "surfaces/sheen_v.png")


def stroke(size, pts, width, k=4, closed=False):
    img = Image.new("L", (size * k, size * k), 0)
    ImageDraw.Draw(img).line([(px * k, py * k) for px, py in pts] + ([(pts[0][0] * k, pts[0][1] * k)] if closed else []),
                             fill=255, width=int(width * k), joint="curve")
    return np.asarray(img.resize((size, size), Image.LANCZOS), np.float32) / 255


def make_decals(out):
    # chevron_right: 16x16 logical, 1.5 logical px stroke
    S = 16 * D
    save_white(stroke(S, [(S * 0.36, S * 0.22), (S * 0.66, S * 0.5), (S * 0.36, S * 0.78)], 1.5 * D),
               out / "decals/chevron_right.png")


def make_overlays(out):
    # vignette: stretched full-screen behind every menu; dithered so it never bands
    W, H = 640, 360
    y, x = np.mgrid[0:H, 0:W].astype(np.float32)
    r = np.hypot((x - W / 2) / (W / 2), (y - H / 2) / (H / 2)) / np.sqrt(2)
    a = 0.62 + 0.34 * np.clip(r, 0, 1) ** 1.8
    a += (np.random.default_rng(41).random((H, W)).astype(np.float32) - 0.5) * 2 / 255
    save_white(a, out / "overlays/vignette.png", value=0.03)
    # grain: film grain over the dimmed frame, seamless 128x128 logical tile
    S = 128 * D
    save_white(0.05 + 0.05 * pnoise(S, S, 0.3, 44), out / "overlays/grain.png", value=pnoise(S, S, 0.15, 43))


def make_hud(out):
    # caret_down: 10x6 logical solid pointer for the compass centre
    w, h, k = 10 * D, 6 * D, 8
    img = Image.new("L", (w * k, h * k), 0)
    ImageDraw.Draw(img).polygon([(0, 0), (w * k, 0), (w * k / 2, h * k)], fill=255)
    save_white(np.asarray(img.resize((w, h), Image.LANCZOS), np.float32) / 255, out / "decals/caret_down.png")


# ---- icons: 16x16 logical, 1.5 logical px stroke, same weight as the chevron ----
ICON, IK, ISTROKE = 16, 8, 1.5


def _icon_canvas():
    return Image.new("L", (ICON * IK, ICON * IK), 0)


def _line(d, pts, width=ISTROKE):
    d.line([(x * IK, y * IK) for x, y in pts], fill=255, width=int(width * IK), joint="curve")
    r = width * IK / 2
    for x, y in (pts[0], pts[-1]):  # round caps
        d.ellipse([x * IK - r, y * IK - r, x * IK + r, y * IK + r], fill=255)


def _cloud(img, dy=0.0):
    """Outlined cloud: union of discs and a slab, minus the same shape eroded by the stroke."""
    solid = Image.new("L", img.size, 0)
    d = ImageDraw.Draw(solid)
    for cx, cy, r in ((5.2, 7.6, 2.9), (8.6, 5.6, 3.6), (11.6, 7.9, 2.6)):
        d.ellipse([(cx - r) * IK, (cy + dy - r) * IK, (cx + r) * IK, (cy + dy + r) * IK], fill=255)
    d.rounded_rectangle([2.3 * IK, (6.6 + dy) * IK, 14.2 * IK, (10.5 + dy) * IK], radius=1.9 * IK, fill=255)
    inner = solid.filter(ImageFilter.MinFilter(int(ISTROKE * IK) * 2 + 1))
    img.paste(255, mask=Image.fromarray(np.asarray(solid) - np.asarray(inner)))


def _finish(img, out, name):
    a = np.asarray(img.resize((ICON * D, ICON * D), Image.LANCZOS), np.float32) / 255
    save_white(a, out / f"icons/weather_{name}.png")


def make_icons(out):
    # clear: disc outline and eight rays
    img = _icon_canvas()
    d = ImageDraw.Draw(img)
    d.ellipse([5 * IK, 5 * IK, 11 * IK, 11 * IK], outline=255, width=int(ISTROKE * IK))
    for i in range(8):
        c, s_ = np.cos(i * np.pi / 4), np.sin(i * np.pi / 4)
        _line(d, [(8 + c * 4.9, 8 + s_ * 4.9), (8 + c * 6.6, 8 + s_ * 6.6)])
    _finish(img, out, "clear")

    img = _icon_canvas()
    _cloud(img, dy=0.6)
    _finish(img, out, "overcast")

    # fog: staggered horizontal bars on the pixel grid
    img = _icon_canvas()
    d = ImageDraw.Draw(img)
    for y, x0, x1 in ((4, 3, 11), (7, 5, 14), (10, 2, 12), (13, 6, 13)):
        _line(d, [(x0, y), (x1, y)])
    _finish(img, out, "fog")

    img = _icon_canvas()
    _cloud(img, dy=-2.0)
    d = ImageDraw.Draw(img)
    for x in (5.2, 8.4, 11.6):
        _line(d, [(x, 11.2), (x - 1.3, 14.2)])
    _finish(img, out, "rain")

    img = _icon_canvas()
    _cloud(img, dy=-2.0)
    d = ImageDraw.Draw(img)
    _line(d, [(9.4, 9.6), (7.0, 12.2), (9.0, 12.2), (7.2, 15.0)], width=1.3)
    _finish(img, out, "storm")

    img = _icon_canvas()
    _cloud(img, dy=-2.0)
    d = ImageDraw.Draw(img)
    for x, y in ((5.0, 11.6), (8.2, 13.6), (11.4, 11.6)):
        d.ellipse([(x - 0.95) * IK, (y - 0.95) * IK, (x + 0.95) * IK, (y + 0.95) * IK], fill=255)
    _finish(img, out, "snow")


def make_grenade_icons(out):
    # grenades, 16x16 logical outline icons
    img = _icon_canvas()
    d = ImageDraw.Draw(img)
    d.ellipse([3.6 * IK, 5.6 * IK, 12.4 * IK, 14.6 * IK], outline=255, width=int(ISTROKE * IK))
    d.rectangle([6.4 * IK, 2.6 * IK, 9.6 * IK, 5.4 * IK], fill=255)
    _line(d, [(9.6, 3.4), (12.6, 4.6), (13.4, 8.0)], width=1.3)
    a = np.asarray(img.resize((ICON * D, ICON * D), Image.LANCZOS), np.float32) / 255
    save_white(a, out / "icons/grenade_frag.png")

    img = _icon_canvas()
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([4.6 * IK, 5.6 * IK, 11.4 * IK, 14.6 * IK], radius=1.2 * IK, outline=255, width=int(ISTROKE * IK))
    _line(d, [(4.8, 8.6), (11.2, 8.6)], width=1.0)
    d.rectangle([6.4 * IK, 2.6 * IK, 9.6 * IK, 5.4 * IK], fill=255)
    _line(d, [(9.6, 3.4), (12.8, 4.6), (13.2, 9.0)], width=1.3)
    a = np.asarray(img.resize((ICON * D, ICON * D), Image.LANCZOS), np.float32) / 255
    save_white(a, out / "icons/grenade_smoke.png")


def make_minimap(out):
    # player_arrow: 16x16 logical solid arrowhead, pointing up
    k = 8
    img = Image.new("L", (16 * k, 16 * k), 0)
    ImageDraw.Draw(img).polygon([(8 * k, 1.5 * k), (13.5 * k, 14 * k), (8 * k, 10.8 * k), (2.5 * k, 14 * k)], fill=255)
    save_white(np.asarray(img.resize((16 * D, 16 * D), Image.LANCZOS), np.float32) / 255, out / "decals/player_arrow.png")

    # view_cone: 176x176 logical, a 66 degree wedge from the centre, pointing up
    size, k = 176 * D, 2
    img = Image.new("L", (size * k, size * k), 0)
    r = size * k / 2 * 0.98
    c = size * k / 2
    ImageDraw.Draw(img).pieslice([c - r, c - r, c + r, c + r], 270 - 33, 270 + 33, fill=255)
    save_white(np.asarray(img.resize((size, size), Image.LANCZOS), np.float32) / 255, out / "decals/view_cone.png")


def _fnoise(n, beta, seed):
    rng = np.random.default_rng(seed)
    spec = np.fft.fft2(rng.standard_normal((n, n)))
    fy, fx = np.fft.fftfreq(n)[:, None], np.fft.fftfreq(n)[None, :]
    f = np.sqrt(fy * fy + fx * fx)
    f[0, 0] = 1
    field = np.real(np.fft.ifft2(spec / f ** beta))
    lo, hi = np.percentile(field, [1, 99])
    return np.clip((field - lo) / (hi - lo), 0, 1)


def make_example_map(out, n=1024):
    """Stand-in map sheet, 1 px = 1 m, north up: relief, contours, water, woods,
    roads, a village and a 100 m grid, in the muted map palette of the style guide."""
    h = _fnoise(n, 2.3, 21)
    yy, xx = np.mgrid[0:n, 0:n]
    h = np.clip(h + 0.30 * np.exp(-((xx - 500) ** 2 + (yy - 520) ** 2) / (2 * 190 ** 2)), 0, 1)  # dry ground under the village
    woods = _fnoise(n, 1.9, 22) > 0.56
    water = h < 0.27
    gy, gx = np.gradient(h)
    shade = np.clip(0.5 + (gx + gy) * 60, 0, 1)[..., None]
    land, wood, wet = np.array([52, 57, 52.0]), np.array([47, 62, 45.0]), np.array([40, 62, 78.0])
    rgb = np.where(woods[..., None], wood, land) * (0.82 + 0.36 * shade)
    rgb = np.where(water[..., None], wet, rgb)
    t = h / 0.045
    dist = np.abs(t - np.round(t)) / (np.hypot(*np.gradient(t)) + 1e-6)
    line = np.clip(1.2 - dist, 0, 1) * ~water
    rgb = rgb + line[..., None] * np.where((np.round(t) % 5 == 0)[..., None], 46, 24)
    shore = np.clip(1.5 - np.abs(h - 0.27) / (np.hypot(gx, gy) + 1e-6), 0, 1)
    rgb = rgb * (1 - shore[..., None] * 0.5) + np.array([120, 150, 165.0]) * shore[..., None] * 0.5
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8)).convert("RGBA")
    d = ImageDraw.Draw(img)
    for g in range(0, n, 100):
        d.line([(g, 0), (g, n)], fill=(142, 150, 153, 46), width=1)
        d.line([(0, g), (n, g)], fill=(142, 150, 153, 46), width=1)
    road, track = (196, 192, 176, 255), (150, 146, 132, 255)
    main = [(0, 610), (180, 590), (330, 540), (470, 520), (560, 470), (700, 455), (860, 380), (1024, 360)]
    d.line(main, fill=(20, 22, 20, 255), width=9, joint="curve")
    d.line(main, fill=road, width=5, joint="curve")
    for tr in ([(470, 520), (455, 640), (500, 760), (480, 900), (520, 1024)],
               [(560, 470), (590, 380), (560, 260), (600, 120), (580, 0)],
               [(455, 640), (340, 690), (250, 780)]):
        d.line(tr, fill=track, width=3, joint="curve")
    rng = np.random.default_rng(3)
    for bx, by in [(430, 478), (462, 468), (498, 484), (520, 540), (486, 556), (440, 548), (548, 500), (590, 432),
                   (612, 474), (418, 600), (470, 610), (520, 590), (400, 520), (570, 548), (628, 430), (500, 440)]:
        w, hh = int(rng.integers(12, 24)), int(rng.integers(9, 16))
        d.rectangle([bx, by, bx + w, by + hh], fill=(24, 27, 28, 255), outline=(190, 188, 176, 255))
    img.convert("RGB").save(out / "maps/example_map.png")
    print("wrote", out / "maps/example_map.png")



# ---- Gear screen glyphs: the prototype's 24-unit outline symbols ----
# (docs/ui/gear/drag-drop/src/actions.js). Drawn from the same SVG paths,
# 1.7 units of stroke with round caps and joins, at 2x of a 24 px glyph.
GEAR_GLYPHS = {
    "inspect": [("circle", 10, 10, 6.6), "m15 15 6 6"],
    "open": ["M3 10V5h7l2 3h9v3M3 19l-1-8h20l-4 8Z"],
    "equip": ["m4 7 4-3 3 2h2l3-2 4 3-2 5-2-1v9H8v-9l-2 1Z"],
    "pose": ["M3 9v9h16V9M6 9V3m-2 3h4M12 9V3m-2 0h4M18 9V4m-3 0h6M7 12v4m4-4v4m4-4v4"],
    "take": ["M3 13v7h18v-7M12 3v12m-5-5 5 5 5-5"],
    "pack": ["M9 5V3h6v2M5 19V9a4 4 0 0 1 4-4h6a4 4 0 0 1 4 4v10a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2Z"
             "M8 21v-8h8v8M8 9h8"],
    "pocket": ["M4 5h16v12l-8 4-8-4ZM4 9h16"],
    "drop": ["M12 3v13m-6-6 6 6 6-6M4 21h16"],
    "bind": ["M3 5h18v14H3zM7 9h1m3 0h1m3 0h1m-9 6h10"],
    "close": ["m5 5 14 14m0-14L5 19"],
    "reset": ["M4 4v6h6M4 10a8 8 0 1 1 1 7"],
    "rotate": ["M12 2a7 7 0 0 1 7 7v6a7 7 0 0 1-14 0V9a7 7 0 0 1 7-7Z",
               ("wide", "M5 10h14M12 2v8M9 5v2")],
    "zoom": ["M12 2a7 7 0 0 1 7 7v6a7 7 0 0 1-14 0V9a7 7 0 0 1 7-7Z", ("wide", "M12 6v5")],
    # Not in the prototype, which has nothing to use: a cross in a ring.
    "use": [("circle", 12, 12, 8.6), "M12 8v8M8 12h8"],
}
# The vitals: filled, about the middle of a 24-unit box.
GEAR_FILLED = {
    "health": "M-3 -8H3V-3H8V3H3V8H-3V3H-8V-3H-3Z",
    "hydration": "M0 -10Q-7 0 -7 3A7 7 0 0 0 7 3Q7 0 0 -10Z",
    "energy": "M2 -10L-7 2H-1L-3 10L7 -3H1Z",
}


def _arc(x1, y1, rx, ry, large, sweep, x2, y2, steps=24):
    """Points along an SVG elliptical arc (no rotation), end included."""
    import math
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    lam = dx * dx / (rx * rx) + dy * dy / (ry * ry)
    if lam > 1:
        rx, ry = rx * math.sqrt(lam), ry * math.sqrt(lam)
    num = rx * rx * ry * ry - rx * rx * dy * dy - ry * ry * dx * dx
    den = rx * rx * dy * dy + ry * ry * dx * dx
    co = math.sqrt(max(0.0, num / den)) * (1 if large != sweep else -1)
    cxp, cyp = co * rx * dy / ry, -co * ry * dx / rx
    cx, cy = cxp + (x1 + x2) / 2, cyp + (y1 + y2) / 2
    a1 = math.atan2((dy - cyp) / ry, (dx - cxp) / rx)
    a2 = math.atan2((-dy - cyp) / ry, (-dx - cxp) / rx)
    da = a2 - a1
    if sweep and da < 0:
        da += 2 * math.pi
    if not sweep and da > 0:
        da -= 2 * math.pi
    return [(cx + rx * math.cos(a1 + da * i / steps), cy + ry * math.sin(a1 + da * i / steps))
            for i in range(1, steps + 1)]


def _flatten(path):
    """An SVG path (M L H V Q A Z, either case) as (points, closed) runs."""
    import re
    tokens = re.findall(r"[MmLlHhVvQqAaZz]|-?\d*\.?\d+", path)
    runs, pts, i, cmd = [], [], 0, None
    x = y = sx = sy = 0.0

    def num():
        nonlocal i
        i += 1
        return float(tokens[i - 1])

    while i < len(tokens):
        if tokens[i].isalpha():
            cmd = tokens[i]
            i += 1
            if cmd in "Zz":
                if pts:
                    runs.append((pts, True))
                pts, x, y = [], sx, sy
                continue
        rel = cmd.islower()
        c = cmd.upper()
        if c == "M":
            if pts:
                runs.append((pts, False))
            nx, ny = num(), num()
            x, y = (x + nx, y + ny) if rel else (nx, ny)
            sx, sy, pts = x, y, [(x, y)]
            cmd = "l" if rel else "L"  # further pairs are lines
            continue
        if not pts:
            pts = [(x, y)]
        if c == "L":
            nx, ny = num(), num()
            x, y = (x + nx, y + ny) if rel else (nx, ny)
            pts.append((x, y))
        elif c == "H":
            nx = num()
            x = x + nx if rel else nx
            pts.append((x, y))
        elif c == "V":
            ny = num()
            y = y + ny if rel else ny
            pts.append((x, y))
        elif c == "Q":
            qx, qy, nx, ny = num(), num(), num(), num()
            if rel:
                qx, qy, nx, ny = x + qx, y + qy, x + nx, y + ny
            for t in (k / 16 for k in range(1, 17)):
                pts.append(((1 - t) ** 2 * x + 2 * (1 - t) * t * qx + t * t * nx,
                            (1 - t) ** 2 * y + 2 * (1 - t) * t * qy + t * t * ny))
            x, y = nx, ny
        elif c == "A":
            rx, ry, _, large, sweep, nx, ny = (num() for _ in range(7))
            if rel:
                nx, ny = x + nx, y + ny
            pts.extend(_arc(x, y, rx, ry, int(large), int(sweep), nx, ny))
            x, y = nx, ny
    if pts:
        runs.append((pts, False))
    return runs


def make_gear_icons(out):
    import math
    unit, k = 24, 16  # 24 units, drawn 16x and brought down to 2x
    for name, parts in GEAR_GLYPHS.items():
        img = Image.new("L", (unit * k, unit * k), 0)
        d = ImageDraw.Draw(img)
        for part in parts:
            width = 1.7
            if isinstance(part, tuple) and part[0] == "circle":
                _, cx, cy, r = part
                runs = [([(cx + r * math.cos(a * math.pi / 32), cy + r * math.sin(a * math.pi / 32))
                          for a in range(64)], True)]
            elif isinstance(part, tuple):
                width, runs = 3.0, _flatten(part[1])
            else:
                runs = _flatten(part)
            for pts, closed in runs:
                line = pts + [pts[0]] if closed else pts
                d.line([(x * k, y * k) for x, y in line], fill=255, width=round(width * k), joint="curve")
                r = width * k / 2
                for x, y in line:  # round caps and joins
                    d.ellipse([x * k - r, y * k - r, x * k + r, y * k + r], fill=255)
        a = np.asarray(img.resize((unit * D, unit * D), Image.LANCZOS), np.float32) / 255
        save_white(a, out / f"icons/gear_{name}.png")
    for name, path in GEAR_FILLED.items():
        img = Image.new("L", (unit * k, unit * k), 0)
        d = ImageDraw.Draw(img)
        for pts, _ in _flatten(path):
            d.polygon([((x + 12) * k, (y + 12) * k) for x, y in pts], fill=255)
        a = np.asarray(img.resize((unit * D, unit * D), Image.LANCZOS), np.float32) / 255
        save_white(a, out / f"icons/vital_{name}.png")


if __name__ == "__main__":
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "assets/ui/textures")
    for sub in ("surfaces", "decals", "overlays", "icons", "maps"):
        (out / sub).mkdir(parents=True, exist_ok=True)
    make_surfaces(out)
    make_decals(out)
    make_overlays(out)
    make_hud(out)
    make_icons(out)
    make_grenade_icons(out)
    make_minimap(out)
    make_example_map(out)
    make_gear_icons(out)
