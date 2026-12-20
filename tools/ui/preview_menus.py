#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Offline mock-ups of the menus, built the same way the game builds them.

Usage: python3 tools/ui/preview_menus.py [assets/ui] [docs/ui/img]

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
VOID, G900, G800, G700, G600, G500 = "#08090A", "#15181A", "#1E2224", "#2B3033", "#3D4447", "#586064"
STEEL, BONE, HOT, AMBER, RED = "#8E9699", "#D4D2C8", "#F2F0E8", "#C9A24A", "#B5523C"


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


def tiled(img, w, h):
    out = Image.new("RGBA", (w, h))
    for y in range(0, h, img.height):
        for x in range(0, w, img.width):
            out.paste(img, (x, y))
    return out


def font(weight, px):
    return ImageFont.truetype(str(FONTS / f"RobotoCondensed-{weight}.ttf"), px * D)


class Canvas:
    def __init__(self, img):
        self.img = img

    def box(self, x, y, w, h, fill=None, border=None, sheen=0.0, grain=0.0):
        x, y, w, h = (int(v * D) for v in (x, y, w, h))
        layer = Image.new("RGBA", (w, h), fill or (0, 0, 0, 0))
        if grain:
            layer.alpha_composite(tinted(tiled(tex("surfaces/noise_fine.png"), w, h), HOT, grain))
        if sheen:
            layer.alpha_composite(tinted(tex("surfaces/sheen_v.png").resize((w, h), Image.BILINEAR), HOT, sheen))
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

    def button(self, x, y, w, label, state="normal", danger=False):
        h = 32
        fill, border, colour = {
            "normal": (rgba(G900, 0.86), rgba(G600), BONE),
            "hover": (rgba(G700, 0.92), rgba(BONE), HOT),
            "pressed": (rgba(G800, 0.95), rgba(AMBER), AMBER),
            "disabled": (rgba(G900, 0.5), rgba(G700), G500),
        }[state]
        if danger and state in ("normal", "hover"):
            colour = RED
            border = rgba(RED) if state == "hover" else border
        self.box(x, y, w, h, fill, border, sheen={"hover": 0.07, "disabled": 0.0}.get(state, 0.03))
        self.text(x + 12, y + h / 2, label, font("SemiBold", 14), colour)
        if state in ("hover", "pressed"):
            self.decal("decals/chevron_right.png", x + w - 26, y + 8, colour)

    def action(self, x, y, label, primary=False, state="normal"):
        w, h = 96, 28
        fill, border, colour = {
            "normal": (rgba(G900, 0.86), rgba(STEEL if primary else G600), BONE),
            "hover": (rgba(G700, 0.92), rgba(BONE), HOT),
        }[state]
        self.box(x, y, w, h, fill, border, sheen=0.07 if state == "hover" else 0.03)
        self.text(x + w / 2, y + h / 2, label, font("SemiBold", 13), colour, anchor="mm")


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


def paused_frame():
    img = backdrop(W * D, H * D)
    img.alpha_composite(tex("overlays/vignette.png").resize((W * D, H * D), Image.BILINEAR))
    img.alpha_composite(tiled(tex("overlays/grain.png"), W * D, H * D))
    return img, Canvas(img)


def export(img, name, px, py, pw, ph, m=60):
    OUT.mkdir(parents=True, exist_ok=True)
    img.convert("RGB").resize((W, H), Image.LANCZOS).save(OUT / f"{name}_1080p.png")
    img.crop(((px - m) * D, (py - m) * D, (px + pw + m) * D, (py + ph + m) * D)).convert("RGB").save(
        OUT / f"{name}_detail.png")


def pause_menu():
    img, c = paused_frame()

    pw, pad, tab, bh, gap = 300, 12, 24, 32, 6
    ph = tab + pad + 3 * bh + 2 * gap + pad + 1 + 30
    px, py = (W - pw) // 2, (H - ph) // 2

    c.box(px, py, pw, ph, rgba(VOID, 0.84), rgba(G600), grain=0.03)
    c.box(px + 1, py + 1, pw - 2, tab - 1, rgba(G800), sheen=0.04)
    c.text(px + 10, py + tab / 2 + 0.5, "PAUSED", font("SemiBold", 13), BONE)

    y = py + tab + pad
    for label, state, danger in (("CONTINUE", "hover", False), ("SETTINGS", "normal", False),
                                 ("EXIT TO DESKTOP", "normal", True)):
        c.button(px + pad, y, pw - 2 * pad, label, state, danger)
        y += bh + gap
    y += pad - gap
    c.box(px + 1, y, pw - 2, 1, rgba(G600))
    c.box(px + pad, y + 8, 30, 16, None, rgba(G500))
    c.text(px + pad + 15, y + 16, "ESC", font("SemiBold", 10), STEEL, anchor="mm")
    c.text(px + pad + 38, y + 16, "CONTINUE", font("Regular", 11), STEEL)

    export(img, "pause_menu", px, py, pw, ph)


def settings_menu():
    img, c = paused_frame()
    pw, pad, tab, bar, tw, page, foot = 720, 12, 24, 32, 120, 340, 44
    ph = tab + bar + page + foot
    px, py = (W - pw) // 2, (H - ph) // 2

    c.box(px, py, pw, ph, rgba(VOID, 0.84), rgba(G600), grain=0.03)
    c.box(px + 1, py + 1, pw - 2, tab - 1, rgba(G800), sheen=0.04)
    c.text(px + 10, py + tab / 2 + 0.5, "SETTINGS", font("SemiBold", 13), BONE)

    y = py + tab
    c.box(px + 1, y, pw - 2, bar, rgba(G900, 0.6))
    c.box(px + 1, y + bar - 1, pw - 2, 1, rgba(G600))
    for i, (label, state) in enumerate((("GAMEPLAY", "selected"), ("GRAPHICS", "hover"), ("CONTROLS", "idle"))):
        tx = px + 1 + i * tw
        fill, colour = {"selected": (rgba(G700), HOT), "hover": (rgba(G900), BONE), "idle": (None, STEEL)}[state]
        c.box(tx, y, tw, bar - 1, fill)
        if state == "selected":
            c.box(tx, y + bar - 3, tw, 2, rgba(AMBER))
        c.text(tx + tw / 2, y + (bar - 1) / 2, label, font("SemiBold", 13), colour, anchor="mm")

    y = py + ph - foot
    c.box(px + 1, y, pw - 2, 1, rgba(G600))
    by = y + (foot - 28) / 2 + 0.5
    c.action(px + pad, by, "BACK")
    c.action(px + pw - pad - 96, by, "APPLY", primary=True)
    c.action(px + pw - pad - 96 - 6 - 96, by, "CANCEL")
    export(img, "settings_menu", px, py, pw, ph)


def button_states():
    w, m = 200, 16
    img = Image.new("RGBA", ((4 * w + 5 * m) * D, (2 * 32 + 3 * m) * D), rgba(VOID))
    c = Canvas(img)
    for i, s in enumerate(("normal", "hover", "pressed", "disabled")):
        c.button(m + i * (w + m), m, w, s.upper(), s)
        if s in ("normal", "hover"):
            c.button(m + i * (w + m), 2 * m + 32, w, "DESTRUCTIVE", s, danger=True)
    img.convert("RGB").save(OUT / "button_states.png")


if __name__ == "__main__":
    pause_menu()
    settings_menu()
    button_states()
    print("wrote previews to", OUT)
