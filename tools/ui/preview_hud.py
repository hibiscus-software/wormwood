#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Offline mock-up of the HUD, built the same way the game builds it.

Usage: python3 tools/ui/preview_hud.py [assets/ui] [docs/ui/img]

Layout numbers are logical pixels on the 1920x1080 canvas, mirrored from
src/ui/theme.rs. Rendered at 2x so the textures are seen at native density.
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

UI = Path(sys.argv[1] if len(sys.argv) > 1 else "assets/ui")
OUT = Path(sys.argv[2] if len(sys.argv) > 2 else "docs/ui/img")
TEX, FONTS, D = UI / "textures", UI / "fonts", 2

# palette: keep in sync with src/ui/theme.rs
VOID, STEEL, BONE, HOT, AMBER = "#08090A", "#8E9699", "#D4D2C8", "#F2F0E8", "#C9A24A"


def rgba(hex_, a=1.0):
    h = hex_.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4)) + (int(a * 255 + 0.5),)


def tex(name):
    return Image.open(TEX / name).convert("RGBA")


def tinted(img, colour, alpha):
    """White-on-transparent texture -> colour * alpha, like ImageNode::color."""
    r, g, b, _ = rgba(colour)
    a = np.asarray(img, np.float32) / 255
    out = np.empty_like(a)
    out[..., 0], out[..., 1], out[..., 2] = a[..., 0] * r / 255, a[..., 1] * g / 255, a[..., 2] * b / 255
    out[..., 3] = a[..., 3] * alpha
    return Image.fromarray((out * 255 + 0.5).astype(np.uint8), "RGBA")


def font(weight, px):
    return ImageFont.truetype(str(FONTS / f"RobotoCondensed-{weight}.ttf"), px * D)


class Canvas:
    def __init__(self, img):
        self.img = img

    def box(self, x, y, w, h, fill=None, border=None):
        x, y, w, h = (int(v * D) for v in (x, y, w, h))
        layer = Image.new("RGBA", (w, h), fill or (0, 0, 0, 0))
        if border:
            d = ImageDraw.Draw(layer)
            for i in range(D):  # 1 logical px hairline
                d.rectangle([i, i, w - 1 - i, h - 1 - i], outline=border)
        self.img.alpha_composite(layer, (x, y))

    def text(self, x, y, s, f, colour, anchor="lm"):
        ImageDraw.Draw(self.img).text((x * D, y * D), s, font=f, fill=rgba(colour), anchor=anchor)

    def decal(self, name, x, y, colour, alpha=1.0, flip_x=False, flip_y=False):
        im = tex(name)
        if flip_x:
            im = im.transpose(Image.FLIP_LEFT_RIGHT)
        if flip_y:
            im = im.transpose(Image.FLIP_TOP_BOTTOM)
        self.img.alpha_composite(tinted(im, colour, alpha), (int(x * D), int(y * D)))


def backdrop(W, H):
    """Stand-in for the frozen game frame: overcast sky, tree line, short grass."""
    rng = np.random.default_rng(5)
    y = np.linspace(0, 1, H)[:, None]
    sky, fog, grass = np.array([150, 156, 152.]), np.array([122, 128, 118.]), np.array([62, 70, 44.])
    t = np.clip(y / 0.56, 0, 1)
    col = sky * (1 - t)[..., None] + fog * t[..., None]
    g = np.clip((y - 0.56) / 0.44, 0, 1)
    col = np.where((y > 0.56)[..., None], fog * (1 - g)[..., None] + grass * g[..., None], col)
    img = np.broadcast_to(col, (H, W, 3)).copy()
    ridge = 0.56 - 0.05 * np.abs(np.cumsum(rng.standard_normal(W)) / 60 % 2 - 1)
    trees = (y > ridge[None, :] - 0.05) & (y < 0.58)
    img[trees] = img[trees] * 0.55
    img += rng.standard_normal((H, W, 1)) * 5
    return Image.fromarray(np.clip(img, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(10)).convert("RGBA")


W, H = 1920, 1080


def compass_label(deg):
    """(text, weight, size, colour) for the label under a 15-degree tick."""
    deg %= 360
    if deg % 90 == 0:
        return "NESW"[deg // 90], "SemiBold", 13, HOT
    if deg % 45 == 0:
        return ("NE", "SE", "SW", "NW")[deg // 90], "SemiBold", 11, BONE
    return str(deg), "Regular", 10, STEEL


def shadow_text(c, x, y, s, f, colour, anchor="lm", a=1.0):
    """HUD text: 1px drop shadow, like theme::hud_shadow()."""
    d = ImageDraw.Draw(c.img)
    d.text((x * D + D, y * D + D), s, font=f, fill=rgba(VOID, 0.75 * a), anchor=anchor)
    d.text((x * D, y * D), s, font=f, fill=rgba(colour, a), anchor=anchor)


def draw_compass(c, cx, top, heading):
    ppd, half, fade_span = 4.0, 55.0, 25.0
    layer = Image.new("RGBA", c.img.size, (0, 0, 0, 0))
    lc = Canvas(layer)
    for deg in range(-90, 451, 5):
        off = deg - heading
        if abs(off) >= half:
            continue
        fade = min(1.0, (half - abs(off)) / fade_span)
        x = round(cx + off * ppd)
        mid = deg % 15 == 0
        th = 10 if deg % 90 == 0 else 7 if mid else 4
        lc.box(x + 1, top, 1, th, rgba(VOID, 0.75 * fade))
        lc.box(x, top, 1, th, rgba(HOT if mid else BONE, fade * (1.0 if mid else 0.7)))
        if mid:
            text, weight, size, colour = compass_label(deg)
            shadow_text(lc, x + 0.5, top + 20, text, font(weight, size), BONE if colour == STEEL else colour, "mm", fade)
    c.img.alpha_composite(layer)
    c.decal("decals/caret_down.png", cx - 4.5, top - 8, AMBER)
    shadow_text(c, cx + 0.5, top + 40, f"{int(round(heading)) % 360:03d}\u00b0", font("SemiBold", 13), HOT, "mm")


def draw_status(c, x, y, clock, date, weather, season):
    w, r1, r2, pad = 208, 34, 24, 10
    c.box(x, y, w, r1 + r2, rgba(VOID, 0.2), rgba(STEEL, 0.6))
    c.box(x + 1, y + r1, w - 2, 1, rgba(STEEL, 0.6))
    shadow_text(c, x + pad, y + r1 / 2 + 0.5, clock, font("SemiBold", 22), HOT)
    shadow_text(c, x + w - pad, y + r1 / 2 + 0.5, date, font("Regular", 12), HOT, "rm")
    c.decal(f"icons/weather_{weather}.png", x + pad - 1, y + r1 + 4.5, HOT)
    shadow_text(c, x + pad + 21, y + r1 + r2 / 2 + 0.5, weather.upper(), font("SemiBold", 11), HOT)
    shadow_text(c, x + w - pad, y + r1 + r2 / 2 + 0.5, season.upper(), font("SemiBold", 11), BONE, "rm")


def hud():
    img = backdrop(W * D, H * D)
    c = Canvas(img)
    draw_compass(c, W // 2, 22, 274)
    draw_status(c, W - 16 - 208, 16, "06:40", "14 OCT", "overcast", "autumn")
    OUT.mkdir(parents=True, exist_ok=True)
    img.convert("RGB").resize((W, H), Image.LANCZOS).save(OUT / "hud_1080p.png")
    img.crop(((W // 2 - 260) * D, 0, (W // 2 + 260) * D, 90 * D)).convert("RGB").save(OUT / "hud_compass_detail.png")
    img.crop(((W - 260) * D, 0, W * D, 90 * D)).convert("RGB").save(OUT / "hud_status_detail.png")

    # every weather state on dark and on bright sky, for the style guide
    sheet = backdrop(W * D, H * D).crop((0, 0, (3 * 224 + 16) * D, (2 * 74 + 16) * D))
    sc = Canvas(sheet)
    states = (("clear", "summer", "13:05"), ("overcast", "autumn", "06:40"), ("fog", "autumn", "05:12"),
              ("rain", "spring", "17:48"), ("storm", "summer", "21:30"), ("snow", "winter", "08:15"))
    for i, (weather, season, clock) in enumerate(states):
        draw_status(sc, 16 + (i % 3) * 224, 16 + (i // 3) * 74, clock, "14 OCT", weather, season)
    sheet.convert("RGB").save(OUT / "hud_status_states.png")


if __name__ == "__main__":
    hud()
    print("wrote previews to", OUT)
