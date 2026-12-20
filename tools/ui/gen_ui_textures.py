#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Procedural generator for the gunmetal-wireframe UI texture set.

Usage: python3 tools/ui/gen_ui_textures.py [assets/ui/textures]

Rules from docs/ui/UI_STYLE.md that this file enforces:
  * textures are authored at 2x the 1080p logical canvas;
  * fills and decals are white-on-transparent and get their colour in code;
  * hairlines are never baked into a texture (Bevy node borders draw them).
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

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


if __name__ == "__main__":
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "assets/ui/textures")
    for sub in ("surfaces", "decals", "overlays"):
        (out / sub).mkdir(parents=True, exist_ok=True)
    make_surfaces(out)
    make_decals(out)
    make_overlays(out)
