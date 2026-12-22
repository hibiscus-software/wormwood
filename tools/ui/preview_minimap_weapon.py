#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Offline mock-up of the weapon block and minimap, built the same way the game builds it.

Usage: python3 tools/ui/preview_minimap_weapon.py [assets/ui] [docs/ui/img]

Layout numbers are logical pixels on the 1920x1080 canvas, mirrored from
src/ui/theme.rs. Rendered at 2x so the textures are seen at native density.
"""
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

UI = Path(sys.argv[1] if len(sys.argv) > 1 else "assets/ui")
OUT = Path(sys.argv[2] if len(sys.argv) > 2 else "docs/ui/img")
TEX, FONTS, D = UI / "textures", UI / "fonts", 2

# palette: keep in sync with src/ui/theme.rs
VOID, STEEL, BONE, HOT, AMBER, RED = "#08090A", "#8E9699", "#D4D2C8", "#F2F0E8", "#C9A24A", "#B5523C"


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


def shadow_text(c, x, y, s, f, colour, anchor="lm", a=1.0):
    """HUD text: 1px drop shadow, like theme::hud_shadow()."""
    target = c.img if a >= 1.0 else Image.new("RGBA", c.img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(target)
    d.text((x * D + D, y * D + D), s, font=f, fill=rgba(VOID, 0.75 * a), anchor=anchor)
    d.text((x * D, y * D), s, font=f, fill=rgba(colour, a), anchor=anchor)
    if target is not c.img:
        c.img.alpha_composite(target)


def level_colour(frac):
    """HUD warning ramp: amber at a quarter, red at a tenth."""
    return RED if frac <= 0.10 else AMBER if frac <= 0.25 else HOT


def draw_weapon(c, x, y, name, rounds, capacity, reserve, mode, modes, frag, smoke, calibre):
    w, r1, r2, pad = WEAPON_W, 34, 24, 10
    c.box(x, y, w, r1 + 2 * r2, rgba(VOID, 0.2), rgba(STEEL, 0.6))
    for dy in (r1, r1 + r2):
        c.box(x + 1, y + dy, w - 2, 1, rgba(STEEL, 0.6))
    # row 1: weapon, rounds in the magazine
    shadow_text(c, x + pad, y + r1 / 2 + 0.5, name, font("SemiBold", 12), HOT)
    cap = f"/ {capacity}"
    cw = ImageDraw.Draw(c.img).textlength(cap, font=font("Regular", 12)) / D
    shadow_text(c, x + w - pad, y + r1 / 2 + 2.5, cap, font("Regular", 12), BONE, "rm")
    shadow_text(c, x + w - pad - cw - 5, y + r1 / 2 + 0.5, str(rounds), font("SemiBold", 22),
                level_colour(rounds / capacity), "rm")
    # row 2: fire selector, reserve
    tx, cy = x + pad, y + r1 + r2 / 2 + 0.5
    for m in modes:
        f = font("SemiBold", 10)
        shadow_text(c, tx, cy, m, f, HOT if m == mode else BONE, a=1.0 if m == mode else 0.45)
        tx += ImageDraw.Draw(c.img).textlength(m, font=f) / D + 9
    rs = str(reserve)
    rw = ImageDraw.Draw(c.img).textlength(rs, font=font("SemiBold", 11)) / D
    shadow_text(c, x + w - pad, cy, rs, font("SemiBold", 11), HOT, "rm")
    shadow_text(c, x + w - pad - rw - 5, cy, "RESERVE", font("SemiBold", 10), BONE, "rm")
    # row 3: grenades, calibre
    cy = y + r1 + r2 + r2 / 2 + 0.5
    gx = x + pad - 2
    for icon, count in (("frag", frag), ("smoke", smoke)):
        a = 1.0 if count else 0.45
        c.decal(f"icons/grenade_{icon}.png", gx, cy - 8.5, HOT, a)
        shadow_text(c, gx + 18, cy, str(count), font("SemiBold", 11), HOT, a=a)
        gx += 40
    shadow_text(c, x + w - pad, cy, calibre, font("Regular", 10), BONE, "rm")


MINIMAP_R, SS = 88, 4  # logical radius; supersample for circles


def disc(size, r, width=None):
    """Antialiased filled disc, or ring of `width`, as an L mask (output px)."""
    big = Image.new("L", (size * SS, size * SS), 0)
    c = size * SS / 2
    box = [c - r * SS, c - r * SS, c + r * SS, c + r * SS]
    if width is None:
        ImageDraw.Draw(big).ellipse(box, fill=255)
    else:
        ImageDraw.Draw(big).ellipse(box, outline=255, width=max(1, round(width * SS)))
    return big.resize((size, size), Image.LANCZOS)


def paste_mask(c, mask, x, y, colour, alpha):
    layer = Image.new("RGBA", mask.size, rgba(colour, 1.0))
    layer.putalpha(mask.point(lambda v: int(v * alpha)))
    c.img.alpha_composite(layer, (int(x), int(y)))


def draw_minimap(c, cx, cy, heading, world=None, pos=(512, 512), coords=(1482, 937), metres=150, north_up=False):
    """world: north-up map image at 1 px per metre, or None for the empty state."""
    R = MINIMAP_R
    size, rp = (2 * R + 8) * D, R * D
    ox, oy = (cx - R - 4) * D, (cy - R - 4) * D
    turn = 0 if north_up else heading
    full = disc(size, rp)
    paste_mask(c, full, ox, oy, VOID, 0.38 if world else 0.2)
    if world:
        half = metres
        big = world.convert("RGBA").crop((pos[0] - half * 2, pos[1] - half * 2, pos[0] + half * 2, pos[1] + half * 2))
        view = big.rotate(turn, Image.BICUBIC).crop((half, half, 3 * half, 3 * half)).resize((2 * rp, 2 * rp), Image.LANCZOS)
        tile = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        tile.paste(view, (4 * D, 4 * D))
        tile.putalpha(ImageChops.multiply(tile.getchannel("A"), full).point(lambda v: int(v * 0.86)))
        c.img.alpha_composite(tile, (ox, oy))
        yy, xx = np.mgrid[0:size, 0:size]
        rr = np.hypot(xx - size / 2 + 0.5, yy - size / 2 + 0.5) / rp
        rim = (np.clip((rr - 0.72) / 0.28, 0, 1) ** 2 * 120).astype(np.uint8)   # darken toward the rim
        paste_mask(c, ImageChops.multiply(Image.fromarray(rim), full), ox, oy, VOID, 1.0)
    else:
        for i in (-2, -1, 1, 2):   # empty state: bare grid
            off = i * rp * 0.4
            span = math.sqrt(max(rp * rp - off * off, 0)) - 3 * D
            c.img.alpha_composite(Image.new("RGBA", (D, int(2 * span)), rgba(STEEL, 0.22)), (int(cx * D + off), int(cy * D - span)))
            c.img.alpha_composite(Image.new("RGBA", (int(2 * span), D), rgba(STEEL, 0.22)), (int(cx * D - span), int(cy * D + off)))
        shadow_text(c, cx, cy + 34, "NO MAP DATA", font("SemiBold", 9), BONE, "mm", 0.6)

    look = heading - turn   # which way the player faces on screen
    cone = tex("decals/view_cone.png").rotate(-look, Image.BICUBIC)
    c.img.alpha_composite(tinted(cone, HOT, 0.09), ((cx - R) * D, (cy - R) * D))
    paste_mask(c, disc(size, rp * 0.5, D), ox, oy, STEEL, 0.35)                        # half-range ring
    paste_mask(c, disc(size, rp, D), ox + D, oy + D, VOID, 0.6)                         # rim shadow
    paste_mask(c, disc(size, rp, D), ox, oy, BONE if world else STEEL, 0.75)            # rim

    for k, name in enumerate("NESW"):   # bearing ticks ride the rim; north is lettered
        ang = math.radians(k * 90 - turn)
        ux, uy = math.sin(ang), -math.cos(ang)
        if name == "N":
            shadow_text(c, cx + ux * (R - 11), cy + uy * (R - 11), "N", font("SemiBold", 12), AMBER, "mm")
        for step in range(4 if name == "N" else 9):
            c.box(round(cx + ux * (R - 1 - step * 0.8)), round(cy + uy * (R - 1 - step * 0.8)), 1, 1, rgba(HOT))

    arrow = tex("decals/player_arrow.png").rotate(-look, Image.BICUBIC)
    c.img.alpha_composite(tinted(arrow, VOID, 0.75), ((cx - 8) * D + D, (cy - 8) * D + D))
    c.img.alpha_composite(tinted(arrow, HOT, 1.0), ((cx - 8) * D, (cy - 8) * D))

    shadow_text(c, cx + R - 2, cy + R - 6, f"{metres} M", font("Regular", 10), BONE, "rm")
    f_l, f_v = font("SemiBold", 10), font("SemiBold", 13)
    parts = [("X", f_l, BONE, 5), (f"{coords[0]:04d}", f_v, HOT, 14), ("Y", f_l, BONE, 5), (f"{coords[1]:04d}", f_v, HOT, 0)]
    widths = [ImageDraw.Draw(c.img).textlength(t, font=f) / D for t, f, _, _ in parts]
    x = cx - (sum(widths) + sum(g for *_, g in parts)) / 2
    for (t, f, col, g), w in zip(parts, widths):
        shadow_text(c, x, cy + R + 14.5, t, f, col)
        x += w + g


WEAPON_W, WEAPON_H = 208, 82
RIFLE = dict(name="AK-74", capacity=30, modes=("SAFE", "SEMI", "AUTO"), calibre="5.45\u00d739")
STATES = (dict(rounds=24, reserve=90, mode="AUTO", frag=2, smoke=1), dict(rounds=6, reserve=30, mode="SEMI", frag=1, smoke=0),
          dict(rounds=0, reserve=0, mode="SAFE", frag=0, smoke=0))


def hud():
    world = Image.open(TEX / "maps/example_map.png")
    img = backdrop(W * D, H * D)
    c = Canvas(img)
    R = MINIMAP_R
    draw_minimap(c, W - 16 - R, 16 + R, 274, world)
    draw_weapon(c, W - 16 - WEAPON_W, H - 16 - WEAPON_H, **STATES[0], **RIFLE)
    OUT.mkdir(parents=True, exist_ok=True)
    img.convert("RGB").resize((W, H), Image.LANCZOS).save(OUT / "hud_minimap_weapon_1080p.png")

    bd = backdrop(W * D, H * D)

    def bands(name, cols, cell_w, cell_h, draw):
        """One row of states over bright sky, the same row over dark ground."""
        out = Image.new("RGB", (cols * cell_w * D, 2 * cell_h * D))
        for band, top in enumerate((0, 700)):
            tile = bd.crop((0, top * D, cols * cell_w * D, (top + cell_h) * D))
            tc = Canvas(tile)
            for i in range(cols):
                draw(tc, i, i * cell_w)
            out.paste(tile.convert("RGB"), (0, band * cell_h * D))
        out.save(OUT / name)

    bands("hud_weapon_states.png", 3, WEAPON_W + 16, WEAPON_H + 16,
          lambda tc, i, x: draw_weapon(tc, x + 8, 8, **STATES[i], **RIFLE))
    maps = (dict(world=world), dict(world=world, north_up=True), dict(world=None))
    bands("hud_minimap_states.png", 3, 2 * R + 40, 2 * R + 44,
          lambda tc, i, x: draw_minimap(tc, x + R + 20, R + 12, 274, **maps[i]))


if __name__ == "__main__":
    hud()
    print("wrote previews to", OUT)
