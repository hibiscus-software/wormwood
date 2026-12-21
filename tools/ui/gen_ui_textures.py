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


if __name__ == "__main__":
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "assets/ui/textures")
    for sub in ("surfaces", "decals", "overlays", "icons"):
        (out / sub).mkdir(parents=True, exist_ok=True)
    make_surfaces(out)
    make_decals(out)
    make_overlays(out)
    make_hud(out)
    make_icons(out)
