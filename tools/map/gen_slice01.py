#!/usr/bin/env python3
# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Generates the first-slice map data for Wormwood: the 2 km square around
Pervomaisk.

Everything follows from the layout tables below and one seed, so the map can
be rebuilt and edited: move a control point, run again.

Conventions (the engine's): metres, +X east, +Z south (north is -Z), +Y up.
The square is 2048 m: X and Z run from -1000 to +1048 (2049 height samples
a metre apart, the first at -1000), so it is not centred on the origin.
Y = 0 is the surface of the Tysna. Rasters are north-up: row 0 is Z = -1000,
column 0 is X = -1000.

Usage: gen_slice01.py <output directory>
Needs numpy, scipy, Pillow.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage
from scipy.spatial import cKDTree

SEED = 0x51CE01
HALF = 1000.0  # the first sample lies at -HALF on both axes
N = 2049  # height samples per side, 1 m apart
SIZE = N - 1.0  # metres a side
FAR = SIZE - HALF  # the south and east edges: +1048
DECK = 7.0  # road level on the Tysna bridge, metres above the water

# --------------------------------------------------------------------------
# Layout tables (world X, Z in metres)
# --------------------------------------------------------------------------

# Centre line of the Tysna, flowing west to east.
RIVER = [(-1150, -428), (-1000, -436), (-800, -430), (-600, -452), (-420, -475),
         (-300, -484), (-150, -508), (0, -526), (150, -531), (300, -530),
         (450, -527), (560, -516), (680, -500), (780, -505), (880, -528),
         (1000, -562), (1150, -600)]
FORD_X, BRIDGE_X = -300.0, 300.0
BRIDGE_Z = (-570.0, -490.0)  # abutment faces, north and south

# The mill brook: from the south edge down to the Tysna beside the old mill.
BROOK = [(-150, 1080), (-150, 1000), (-172, 800), (-138, 600), (-165, 400),
         (-118, 200), (-150, 20), (-128, -150), (-112, -265), (-70, -370),
         (-32, -440), (-24, -490), (-22, -520)]
BROOK_SOURCE_Y = 9.5  # bed height where it enters the map

# An old channel of the Tysna on the north floodplain, now a marshy hollow.
OXBOW = [(-800, -545), (-730, -605), (-640, -632), (-550, -612), (-495, -560)]

# Town plan: 640 x 520 m. Plan metres (mx east, mz south) map to the world by
# X = TOWN_X0 + mx, Z = TOWN_Z0 + mz.
TOWN_X0, TOWN_Z0 = -20.0, -526.0
TOWN_RECT = (-20.0, -476.0, 620.0, -6.0)  # built ground: x0, z0, x1, z1
VILLAGE_RECT = (-750.0, 562.0, -490.0, 760.0)
FIELD_RECT = (-899.0, 350.0, -199.0, 948.0)

# Flat yards: name, centre X, Z, half sizes, level (None = as the ground lies)
YARDS = [
    ("bridge_checkpoint", 300.0, -618.0, 34.0, 34.0, 6.3),
    ("fuel_station_ruin", 522.0, 392.0, 22.0, 17.0, None),
    ("farm_yard", -380.0, 792.0, 58.0, 44.0, None),
    ("forester_lodge", 849.0, 300.0, 24.0, 18.0, None),
]

# Road classes: carriageway width, shoulder, how far the cut or fill runs out
# at the least, how smooth the profile is along the road (metres), height
# above the ground.
CLASSES = {
    "paved_main":   dict(width=7.0, shoulder=1.5, batter=7.0, smooth=45.0, lift=0.35, surface="asphalt"),
    "paved_street": dict(width=5.5, shoulder=0.8, batter=3.0, smooth=30.0, lift=0.10, surface="asphalt"),
    "track":        dict(width=3.2, shoulder=0.4, batter=2.5, smooth=14.0, lift=-0.08, surface="dirt"),
    "forest_track": dict(width=3.0, shoulder=0.3, batter=2.0, smooth=12.0, lift=-0.10, surface="sand"),
    "path":         dict(width=0.9, shoulder=0.0, batter=1.2, smooth=9.0, lift=-0.03, surface="footpath"),
}

# No side of a cut or a fill is steeper than 1 in SIDE_RUN / 1.5: the batter
# runs out further where the road stands higher above the ground or lies
# deeper in it, up to SIDE_MOST metres.
SIDE_RUN, SIDE_MOST = 3.0, 15.0
# Where a road meets a greater one its height comes to the greater one's over
# this many times its own smoothing length (at least JOIN_LEAST metres).
JOIN_RUN, JOIN_LEAST = 1.4, 12.0
# The ground may not change its slope by more than the first of these in one
# metre (a crease); by the second it is eased altogether.
CREASE = (0.10, 0.22)
# A roadside ditch and its far lip are left alone by that easing: whole to
# the first distance from the shoulder's edge, eased again from the second.
DITCH_GUARD = (8.5, 11.5)

# name, class, control points, straight (True = polyline, False = smooth curve)
ROADS = [
    # Footpaths first, then tracks, then paved: later ones win where they meet.
    ("ford_path_south", "path", [(20, -446), (-10, -449), (-27, -452), (-60, -447), (-130, -436),
                                 (-215, -428), (-290, -433)], False),
    ("ford_crossing", "path", [(-290, -433), (-303, -460), (-312, -500), (-316, -536)], False),
    ("ford_path_north", "path", [(-316, -536), (-314, -585), (-292, -640), (-215, -678), (-100, -700),
                                 (40, -722), (180, -716), (296, -700)], False),
    # The riverbank path keeps to dry ground, 10 m or more from the water.
    ("riverbank_path", "path", [(580, -446), (640, -452), (680, -447), (720, -446), (800, -452),
                                (890, -474), (1000, -508), (1060, -522)], False),
    ("lodge_river_path", "path", [(852, 282), (870, 150), (835, 0), (850, -160), (815, -320),
                                  (800, -452)], False),
    ("field_path", "path", [(-505, 572), (-470, 380), (-520, 200), (-500, 20), (-420, -180),
                            (-330, -330), (-292, -430)], False),
    ("kalynivka_track", "track", [(-14, -267), (-70, -264), (-112, -265), (-170, -240), (-255, -130),
                                  (-330, 40), (-395, 240), (-450, 420), (-500, 565), (-565, 636),
                                  (-650, 672), (-750, 700), (-860, 728), (-1000, 752)], False),
    ("farm_yard_track", "track", [(-488, 532), (-452, 630), (-405, 720), (-384, 762)], False),
    ("farm_track_south", "track", [(-608, 657), (-618, 740), (-640, 850), (-625, 930), (-600, 1000),
                                   (-579, 1060)], False),
    ("west_lane", "track", [(40, -267), (38, -176), (43, -95), (40, -40)], False),
    ("garden_lane", "track", [(130, -176), (62, -178), (2, -172)], False),
    ("lodge_track", "forest_track", [(470, 372), (540, 372), (640, 352), (740, 318), (826, 300)], False),
    ("embankment_street", "paved_street", [(20, -446), (580, -446)], True),
    ("central_street", "paved_street", [(-14, -267), (580, -267)], True),
    ("west_street", "paved_street", [(130, -446), (130, -86)], True),
    ("east_street", "paved_street", [(470, -446), (470, -86)], True),
    ("south_street", "paved_street", [(130, -86), (470, -86)], True),
    ("plant_road_north", "paved_main", [(338, -1000), (322, -900), (306, -800), (300, -700),
                                        (300, -630), (300, -570)], False),
    ("tysna_bridge", "paved_main", [(300, -570), (300, -490)], True),
    ("bridge_street", "paved_main", [(300, -490), (300, -21)], True),
    ("plant_road_south", "paved_main", [(300, -21), (303, 60), (335, 170), (405, 280), (470, 372),
                                        (535, 520), (590, 700), (640, 860), (690, 1000),
                                        (711, 1060)], False),
]

# Planted shelterbelts (straight double rows of trees) on the field edges.
SHELTERBELTS = [((-899, 350), (-215, 350)), ((-215, 365), (-215, 930)), ((-540, 365), (-540, 555))]
SPAWN = (300.0, 12.0)

POIS = [
    ("Tysna bridge (deck +7.0)", 300, -530), ("Bridge checkpoint", 300, -618), ("Old ford", -303, -484),
    ("Old mill", -12, -466), ("Market Square", 300, -267), ("West gate", -14, -267),
    ("South gate", 300, -21), ("Kalynivka", -620, 661), ("Farm yard", -380, 792),
    ("Fuel station ruin", 522, 392), ("Forester lodge", 849, 300),
    ("Mill brook bridge", -112, -265),
]

# --------------------------------------------------------------------------
# Helpers
# --------------------------------------------------------------------------

rng_master = np.random.SeedSequence(SEED)


def rng_for(tag):
    return np.random.default_rng([SEED, sum(tag.encode())])


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def value_noise(wavelength, tag, n=N):
    """Smooth noise with roughly unit spread and the given wavelength."""
    rng = rng_for(tag)
    cells = int(np.ceil((n - 1) / wavelength)) + 4
    grid = rng.standard_normal((cells, cells)).astype(np.float32)
    factor = wavelength
    big = ndimage.zoom(grid, factor, order=3, mode="reflect")
    off = int(wavelength)
    out = big[off:off + n, off:off + n]
    return out / (out.std() + 1e-6)


def fbm(wavelength, octaves, tag, gain=0.5):
    total, amp, norm = 0.0, 1.0, 0.0
    for o in range(octaves):
        total = total + amp * value_noise(wavelength / (2 ** o), f"{tag}{o}")
        norm += amp * amp
        amp *= gain
    return (total / np.sqrt(norm)).astype(np.float32)


def catmull_rom(points, step=1.0):
    """Centripetal Catmull-Rom through the points, resampled every `step` m."""
    p = np.asarray(points, dtype=np.float64)
    p = np.vstack([2 * p[0] - p[1], p, 2 * p[-1] - p[-2]])
    out = []
    for i in range(1, len(p) - 2):
        p0, p1, p2, p3 = p[i - 1], p[i], p[i + 1], p[i + 2]
        t0 = 0.0
        t1 = t0 + np.linalg.norm(p1 - p0) ** 0.5
        t2 = t1 + np.linalg.norm(p2 - p1) ** 0.5
        t3 = t2 + np.linalg.norm(p3 - p2) ** 0.5
        ts = np.linspace(t1, t2, max(int(np.linalg.norm(p2 - p1) * 4), 8), endpoint=False)[:, None]
        a1 = (t1 - ts) / (t1 - t0) * p0 + (ts - t0) / (t1 - t0) * p1
        a2 = (t2 - ts) / (t2 - t1) * p1 + (ts - t1) / (t2 - t1) * p2
        a3 = (t3 - ts) / (t3 - t2) * p2 + (ts - t2) / (t3 - t2) * p3
        b1 = (t2 - ts) / (t2 - t0) * a1 + (ts - t0) / (t2 - t0) * a2
        b2 = (t3 - ts) / (t3 - t1) * a2 + (ts - t1) / (t3 - t1) * a3
        out.append((t2 - ts) / (t2 - t1) * b1 + (ts - t1) / (t2 - t1) * b2)
    dense = np.vstack(out + [p[-2][None]])
    return resample(dense, step)


def resample(poly, step=1.0):
    poly = np.asarray(poly, dtype=np.float64)
    seg = np.linalg.norm(np.diff(poly, axis=0), axis=1)
    s = np.concatenate([[0.0], np.cumsum(seg)])
    count = max(int(round(s[-1] / step)), 1)
    target = np.linspace(0.0, s[-1], count + 1)
    return np.column_stack([np.interp(target, s, poly[:, 0]), np.interp(target, s, poly[:, 1])])


def clip_to_square(pts):
    """The line as far as the edge of the square, ending on it. Lines that
    stay inside are returned as they are."""
    out = (pts < -HALF).any(axis=1) | (pts > FAR).any(axis=1)
    if not out.any():
        return pts
    k = int(np.argmax(out))  # the first point outside; the one before it is inside
    a, b = pts[k - 1], pts[k]
    t = 1.0
    for axis in (0, 1):
        for edge in (-HALF, FAR):
            if (a[axis] - edge) * (b[axis] - edge) < 0.0:
                t = min(t, (edge - a[axis]) / (b[axis] - a[axis]))
    return resample(np.vstack([pts[:k], a + t * (b - a)]))


def tangents(line):
    t = np.gradient(line, axis=0)
    return t / np.linalg.norm(t, axis=1, keepdims=True)


class Line:
    """A dense centre line with a nearest-point lookup."""

    def __init__(self, pts):
        self.pts = pts
        self.tan = tangents(pts)
        self.nrm = np.column_stack([-self.tan[:, 1], self.tan[:, 0]])  # to the right of travel
        seg = np.linalg.norm(np.diff(pts, axis=0), axis=1)
        self.s = np.concatenate([[0.0], np.cumsum(seg)])
        self.tree = cKDTree(pts)

    def nearest(self, x, z, reach=np.inf):
        """Index of the nearest point, distance, and signed offset to its right."""
        q = np.column_stack([x.ravel(), z.ravel()])
        dist, idx = self.tree.query(q, distance_upper_bound=reach, workers=-1)
        ok = np.isfinite(dist)
        idx = np.where(ok, idx, 0)
        d = q - self.pts[idx]
        off = np.einsum("ij,ij->i", d, self.nrm[idx])
        # Distance along the line, continuous between its points.
        self.along = (self.s[idx] + np.einsum("ij,ij->i", d, self.tan[idx])).reshape(x.shape)
        dist = np.where(ok, dist, np.inf)
        return idx.reshape(x.shape), dist.reshape(x.shape), off.reshape(x.shape), ok.reshape(x.shape)

    def at(self, values, along=None):
        """Values given per point, read at a continuous distance along."""
        return np.interp(self.along if along is None else along, self.s, values)

    def noise(self, wavelength, tag):
        """Smooth unit noise along the line."""
        v = ndimage.gaussian_filter1d(rng_for(tag).standard_normal(len(self.pts)), wavelength / 2.5, mode="wrap")
        return v / (v.std() + 1e-9)


def bilinear(h, x, z):
    gx = np.clip(np.asarray(x) + HALF, 0, N - 1.001)
    gz = np.clip(np.asarray(z) + HALF, 0, N - 1.001)
    c, r = gx.astype(int), gz.astype(int)
    fx, fz = gx - c, gz - r
    return (h[r, c] * (1 - fx) * (1 - fz) + h[r, c + 1] * fx * (1 - fz)
            + h[r + 1, c] * (1 - fx) * fz + h[r + 1, c + 1] * fx * fz)


def on_terrain(h, x, z):
    """Height of the terrain's surface as the engine has it: each square of
    the grid is two triangles, split from (x1, z0) to (x0, z1)."""
    gx = np.clip(np.asarray(x, np.float64) + HALF, 0, N - 1)
    gz = np.clip(np.asarray(z, np.float64) + HALF, 0, N - 1)
    c = np.minimum(gx.astype(int), N - 2)
    r = np.minimum(gz.astype(int), N - 2)
    fx, fz = gx - c, gz - r
    h00, h01, h10, h11 = h[r, c], h[r, c + 1], h[r + 1, c], h[r + 1, c + 1]
    return np.where(fx + fz <= 1.0,
                    h00 + fx * (h01 - h00) + fz * (h10 - h00),
                    h11 + (1.0 - fx) * (h10 - h11) + (1.0 - fz) * (h01 - h11))


def rect_weight(x, z, rect, fall):
    """1 inside the rectangle, falling smoothly to 0 `fall` metres outside."""
    x0, z0, x1, z1 = rect
    dx = np.maximum(np.maximum(x0 - x, x - x1), 0.0)
    dz = np.maximum(np.maximum(z0 - z, z - z1), 0.0)
    return 1.0 - smoothstep(0.0, fall, np.hypot(dx, dz))


def plot_depth(x, z, rect, corner):
    """Metres inside a rectangle whose corners are rounded to `corner` (negative outside)."""
    x0, z0, x1, z1 = rect
    qx = np.abs(x - 0.5 * (x0 + x1)) - (0.5 * (x1 - x0) - corner)
    qz = np.abs(z - 0.5 * (z0 + z1)) - (0.5 * (z1 - z0) - corner)
    outside = np.hypot(np.maximum(qx, 0.0), np.maximum(qz, 0.0))
    return corner - outside - np.minimum(np.maximum(qx, qz), 0.0)


def bump(x, centre, width):
    return np.exp(-((x - centre) / width) ** 2)


def along_profile(ground, sigma, meet=(True, True)):
    """The ground along a line smoothed over `sigma` metres. At an end that
    is to `meet` the ground the profile comes to the ground's own height
    there: a road that begins or ends does so on the land, not on the mean
    of the land ahead of it. The other ends are held level beyond."""
    n, pad = len(ground), int(4 * sigma) + 1
    k = np.minimum(np.arange(1, pad + 1), n - 1)
    local = ndimage.gaussian_filter1d(ground, min(sigma, 4.0), mode="nearest")
    # Carried past such an end as its mirror image through the end's height.
    before = (2 * local[0] - ground[k])[::-1] if meet[0] else np.full(pad, ground[0])
    after = 2 * local[-1] - ground[n - 1 - k] if meet[1] else np.full(pad, ground[-1])
    return ndimage.gaussian_filter1d(np.concatenate([before, ground, after]), sigma, mode="nearest")[pad:pad + n]


def ease_to(s, change, run):
    """`change` is given where a line lies on another road (nan elsewhere).
    Returns it for every point, held between such places and dying away
    over `run` metres along the line from the nearest of them, and how
    near such a place each point is (1 on it, 0 from `run` metres off)."""
    tied = np.isfinite(change)
    if not tied.any():
        return np.zeros(len(s)), np.zeros(len(s))
    st = s[tied]
    held = np.interp(s, st, change[tied])
    j = np.searchsorted(st, s)
    last = len(st) - 1
    away = np.minimum(np.abs(s - st[np.clip(j - 1, 0, last)]), np.abs(s - st[np.clip(j, 0, last)]))
    near = 1.0 - smoothstep(0.0, run, away)
    return held * near, near


def creases(h):
    """How much the slope changes from one metre to the next, along X or Z."""
    out = np.zeros(h.shape, np.float32)
    out[:, 1:-1] = np.abs(h[:, 2:] - 2.0 * h[:, 1:-1] + h[:, :-2])
    out[1:-1, :] = np.maximum(out[1:-1, :], np.abs(h[2:, :] - 2.0 * h[1:-1, :] + h[:-2, :]))
    return out


# --------------------------------------------------------------------------
# Terrain
# --------------------------------------------------------------------------

def build():
    axis = np.arange(N, dtype=np.float32) - HALF
    X, Z = np.meshgrid(axis, axis)  # row = Z, column = X

    # ---- The upland: what the land would be without the river valley ----
    up = 9.5 + 4.6 * fbm(950, 3, "broad") + 1.9 * fbm(260, 4, "medium") + 0.32 * fbm(42, 3, "small")
    # The south-east forest stands on a long rise; the lodge is near its top.
    up += 8.5 * np.exp(-(((X - 800) / 330) ** 2 + ((Z - 380) / 420) ** 2))
    # Old wind-blown sand ridges under the western pine forest.
    dunes = 1.0 - np.abs(fbm(130, 2, "dunes"))
    west = smoothstep(-470, -620, X) * smoothstep(-380, -260, Z) * smoothstep(380, 260, Z)
    up += 3.2 * west * (dunes - 0.45)
    # The north bank climbs into the forest.
    up += 3.0 * smoothstep(-700, -950, Z)
    # Kalynivka's fields: a broad, even shelf.
    field_w = rect_weight(X, Z, FIELD_RECT, 120.0)
    up = up * (1 - 0.55 * field_w) + (12.0 + 1.6 * fbm(420, 2, "fields")) * 0.55 * field_w
    up = np.maximum(up, 4.2)

    # The town stands on a terrace that tilts gently down to the river.
    town_w = rect_weight(X, Z, TOWN_RECT, 70.0)
    town_plane = 5.0 + (Z + 476.0) * (2.6 / 470.0) + 0.0012 * (X - 300.0)
    up = up * (1 - 0.88 * town_w) + town_plane * 0.88 * town_w
    # High ground on the north bank at the bridge: bridges go where both
    # banks are firm.
    nb = np.exp(-(((X - 300) / 150) ** 2 + ((Z + 640) / 90) ** 2))
    up = up * (1 - 0.9 * nb) + 6.3 * 0.9 * nb
    village_w = rect_weight(X, Z, VILLAGE_RECT, 60.0)
    up = up * (1 - 0.6 * village_w) + ndimage.gaussian_filter(up, 35) * 0.6 * village_w
    up = up.astype(np.float32)

    # ---- The Tysna ----
    river = Line(catmull_rom(RIVER))
    idx, dist, off, _ = river.nearest(X, Z)  # off > 0 is south of the centre line
    ralong = river.along
    rx = river.at(river.pts[:, 0]).astype(np.float32)
    ford = bump(rx, FORD_X, 75.0)
    bridge = bump(rx, BRIDGE_X, 70.0)
    wobble = 3.5 * river.at(river.noise(160, "width"))
    half_w = 0.5 * (84.0 + wobble + 18.0 * ford - 6.0 * bridge)
    # The deep line swings to the outside of each bend.
    curv = np.gradient(np.arctan2(river.tan[:, 1], river.tan[:, 0]))
    curv = ndimage.gaussian_filter1d(curv, 60) * 900.0
    shift = np.clip(river.at(curv), -0.45, 0.45)
    t = np.clip(off / half_w, -1.0, 1.0)
    tt = np.clip((t - shift) / np.where(t > shift, 1.0 - shift, 1.0 + shift), -1.0, 1.0)
    # (Cody, after M4: 3.3 m was too shallow for a river this wide.)
    depth_max = 5.6 + 0.5 * river.at(river.noise(300, "depth")) + 0.8 * bridge
    # The ford: a sand and gravel bar lying slantwise across, knee deep at most.
    fd = rx - FORD_X + 0.35 * off
    ford_bar = smoothstep(-100.0, -42.0, fd) * smoothstep(100.0, 42.0, fd)
    depth_max = depth_max * (1 - ford_bar) + 0.5 * ford_bar
    bed_noise = 0.12 * fbm(18, 2, "bed") * (1 - 0.6 * ford_bar)
    bed = -depth_max * (1.0 - np.abs(tt) ** 2.4) - 0.05 + bed_noise * (1.0 - np.abs(t) ** 4)
    bed = np.minimum(bed, -0.04)
    in_river = np.abs(off) < half_w

    # ---- Banks, floodplain and the scarp up to the upland ----
    dl = np.abs(off) - half_w  # metres from the water's edge
    south = off > 0
    town_reach = smoothstep(-230, -40, rx) * smoothstep(850, 640, rx)
    bridge_reach = smoothstep(40, 230, rx) * smoothstep(560, 370, rx)
    n1 = river.at(river.noise(260, "ws"))
    n2 = river.at(river.noise(260, "wn"))
    w_south = (95.0 + 28.0 * n1 + 30.0 * ford) * (1 - town_reach) + 1.0 * town_reach
    w_north = (215.0 + 40.0 * n2) * (1 - bridge_reach) + 5.0 * bridge_reach
    flood_w = np.where(south, w_south, w_north)
    scarp_w = np.where(south, 40.0 * (1 - town_reach) + 15.0 * town_reach,
                       55.0 * (1 - bridge_reach) + 26.0 * bridge_reach)
    edge_warp = 14.0 * fbm(90, 2, "scarp") * np.where(south, 1 - town_reach, 1 - bridge_reach)
    gentle = np.clip(ford_bar + smoothstep(0.06, 0.2, -np.sign(off) * shift), 0.0, 1.0)  # inside of bends
    bank = (1.25 * smoothstep(0.0, 4.5, dl)) * (1 - gentle) + (0.9 * smoothstep(0.0, 16.0, dl)) * gentle
    flood = bank + (0.55 + 0.35 * fbm(110, 2, "flood")) * smoothstep(4.0, 45.0, dl) \
        + 0.3 * np.exp(-np.maximum(dl, 0) / 14.0) * (1 - gentle) + 0.07 * fbm(9, 2, "micro")
    oxbow = Line(catmull_rom(OXBOW))
    _, od, _, _ = oxbow.nearest(X, Z, reach=80.0)
    ox = np.where(np.isfinite(od), 1.0 - smoothstep(9.0, 30.0, od), 0.0)
    flood = flood - 1.45 * ox
    w = smoothstep(flood_w + edge_warp, flood_w + edge_warp + scarp_w, dl)
    land = flood * (1 - w) + np.maximum(up, flood + 0.8) * w
    h = np.where(in_river, bed, land).astype(np.float32)

    # ---- The mill brook ----
    brook = Line(catmull_rom(BROOK))
    # Small meanders on top of the drawn course, dying out at the mouth.
    wig = (10.0 * np.sin(brook.s / 34.0) + 5.5 * np.sin(brook.s / 15.0 + 1.3)) \
        * smoothstep(0.0, 120.0, brook.s[-1] - brook.s) * smoothstep(0.0, 60.0, brook.s)
    near_track = bump(brook.pts[:, 1], -265.0, 25.0)  # straight under the track bridge
    brook = Line(resample(brook.pts + brook.nrm * (wig * (1 - near_track))[:, None]))
    ground_c = ndimage.gaussian_filter1d(bilinear(h, brook.pts[:, 0], brook.pts[:, 1]), 25)
    frac = 1.0 - brook.s / brook.s[-1]
    bed_c = np.minimum(BROOK_SOURCE_Y * frac ** 0.8 - 0.35, ground_c - 0.9)
    bed_c = np.minimum.accumulate(bed_c)  # never runs uphill
    bed_c = ndimage.gaussian_filter1d(bed_c, 8)
    bed_c = np.minimum.accumulate(bed_c)
    brook_y = bed_c + 0.32  # water surface
    brook_y = np.maximum(brook_y, 0.0)
    bidx, bd, boff, bok = brook.nearest(X, Z, reach=70.0)
    brook_half = brook.at(1.9 + 0.5 * np.sin(brook.s / 37.0))
    bdl = bd - brook_half
    brook_surface = brook.at(brook_y)
    profile = brook.at(bed_c) + 0.06 * fbm(6, 1, "brookbed") \
        + 0.55 * smoothstep(-0.6, 1.2, bdl) + np.maximum(bdl - 1.2, 0.0) * (0.10 + 0.05 * fbm(70, 1, "bval") )
    carved = np.minimum(h, profile)
    # Blend the cut back into the land so the valley sides have no crease.
    soft = smoothstep(70.0, 20.0, np.where(bok, bd, 70.0))
    h = np.where(bok & ~in_river, h * (1 - soft) + carved * soft, h).astype(np.float32)
    in_brook = bok & (bdl < 0.0) & ~in_river & (h < brook_surface + 0.02)

    # ---- Ease anything steeper than a sandy bank can stand ----
    keep = in_river | (np.hypot(X - BRIDGE_X, Z + 530.0) < 60.0)
    for _ in range(6):
        gz, gx = np.gradient(h)
        steep = smoothstep(0.50, 0.70, np.hypot(gx, gz))  # about 27 to 35 degrees
        steep = ndimage.gaussian_filter(np.where(keep, 0.0, steep), 1.5)
        h = (h * (1 - steep) + ndimage.gaussian_filter(h, 3.0) * steep).astype(np.float32)
    h = np.where(in_river, bed, h).astype(np.float32)

    # ---- Yards ----
    for name, cx, cz, hx, hz, level in YARDS:
        wy = rect_weight(X, Z, (cx - hx, cz - hz, cx + hx, cz + hz), 14.0)
        if level is None:
            level = float(bilinear(ndimage.gaussian_filter(h, 12), cx, cz))
        h = (h * (1 - 0.95 * wy) + level * 0.95 * wy).astype(np.float32)

    land = h.copy()  # the land as it lies without the roads: what grows where is decided on it

    # ---- Roads: their lines ----
    # Control points beyond the square carry a line off it; the baked line
    # stops on the edge.
    built = [(name, cls, pts, straight, Line(clip_to_square(resample(pts) if straight else catmull_rom(pts))))
             for name, cls, pts, straight in ROADS]
    near_bridge = lambda x, z: np.hypot(x - BRIDGE_X, z + 530.0) < 60.0
    on_edge = lambda p: min(p[0] + HALF, p[1] + HALF, FAR - p[0], FAR - p[1]) < 0.5

    def clear_of(name, x, z, paved_only, reach=40.0):
        """Metres from the outer edge of the nearest other road (carriageway
        and shoulder), at most `reach`."""
        best = np.full(np.shape(x), reach)
        for other, cls, _, _, line in built:
            if other == name or (paved_only and not cls.startswith("paved")):
                continue
            c = CLASSES[cls]
            _, d, _, _ = line.nearest(x, z, reach=reach)
            best = np.minimum(best, d - 0.5 * c["width"] - c["shoulder"])
        return best

    def camber(name, cls, x, z, o):
        """A little camber on paved roads, none where two of them meet (the
        bridge's abutments keep theirs); ruts are left to the surface maps."""
        if not cls.startswith("paved"):
            return 0.0
        c = CLASSES[cls]
        flat = smoothstep(1.0, 9.0, clear_of(name, x, z, paved_only=True))
        flat = np.where(near_bridge(x, z), 1.0, flat)
        return -0.02 * np.minimum(np.abs(o), 0.5 * c["width"] + c["shoulder"]) * flat

    # ---- Roads: their heights along the line ----
    # Decided on the land as it lay before any road, the greatest road
    # first (the last in the table); each lesser one comes to the height of
    # a greater one wherever it lies on it, so no join has a step.
    plan = {}
    for name, cls, pts, straight, line in reversed(built):
        c = CLASSES[cls]
        px, pz = line.pts[:, 0], line.pts[:, 1]
        ground = bilinear(h, px, pz)
        # An end meets the ground unless the line runs off the square there
        # or it is one of the two at the bridge, which are ramped to the
        # deck below, not laid on the river's bank.
        meet = (not on_edge(line.pts[0]) and name != "bridge_street",
                not on_edge(line.pts[-1]) and name != "plant_road_north")
        prof = along_profile(ground, c["smooth"], meet) + c["lift"]
        skip = np.zeros(len(px), bool)
        if name == "tysna_bridge":
            prof[:] = DECK
            skip[:] = True
        if name in ("plant_road_north", "bridge_street"):
            # Ramps up to the deck.
            end = np.array([BRIDGE_X, BRIDGE_Z[0] if name == "plant_road_north" else BRIDGE_Z[1]])
            d = np.hypot(px - end[0], pz - end[1])
            k = np.exp(-(d / (70.0 if name == "plant_road_north" else 45.0)) ** 2)
            prof = prof * (1 - k) + DECK * k
        if cls in ("track", "forest_track", "path"):
            # Water crossings: the brook is bridged, the ford is waded.
            _, d_b, _, _ = brook.nearest(px, pz)
            near = d_b < 7.0
            if near.any() and name != "ford_crossing":
                skip |= d_b < 4.5
                level = prof[near].max()
                k = np.exp(-(d_b / 10.0) ** 2)
                prof = prof * (1 - k) + np.maximum(prof, level + 0.25) * k
            skip |= ground < 0.15
        joined = np.zeros(len(px))
        if name != "tysna_bridge":
            tie = np.full(len(px), np.nan)
            for other, q in plan.items():
                qc = CLASSES[q["cls"]]
                i, d, o, ok = q["line"].nearest(px, pz, reach=0.5 * qc["width"] + qc["shoulder"])
                there = q["line"].at(q["prof"]) + camber(other, q["cls"], px, pz, o)
                hit = ok & ~q["skip"][i] & np.isnan(tie)
                tie[hit] = there[hit]
            change, joined = ease_to(line.s, tie - prof, max(JOIN_RUN * c["smooth"], JOIN_LEAST))
            prof = prof + change
            # Round the corner where the tie begins: a road that comes off a
            # level one onto a slope turns down over a few strides.
            rounded = ndimage.gaussian_filter1d(prof, float(np.clip(0.5 * c["smooth"], 4.0, 8.0)), mode="nearest")
            share = smoothstep(0.0, 0.3, joined)
            prof = prof * (1 - share) + rounded * share
        plan[name] = dict(cls=cls, line=line, prof=prof, skip=skip, joined=joined)

    # ---- Roads: cut and fill ----
    road_data = []
    guard = np.zeros(h.shape, np.float32)  # 1 where a road or its ditch is, not to be eased below
    for name, cls, pts, straight, line in built:
        c = CLASSES[cls]
        prof, skip = plan[name]["prof"], plan[name]["skip"]
        px, pz = line.pts[:, 0], line.pts[:, 1]
        half = 0.5 * c["width"] + c["shoulder"]
        # How far the sides run out, by how far the road's edge stands from
        # the ground on each side (left, right of travel).
        runs = []
        for side in (-1.0, 1.0):
            edge = bilinear(h, px + side * half * line.nrm[:, 0], pz + side * half * line.nrm[:, 1])
            run = np.clip(SIDE_RUN * np.abs(prof - edge), c["batter"], SIDE_MOST)
            run = np.where(near_bridge(px, pz) | skip, c["batter"], run)  # the abutments stay as they are
            runs.append(np.maximum(ndimage.gaussian_filter1d(run, 4.0, mode="nearest"), c["batter"]))
        # Round an end both sides are one.
        ends = np.clip(bump(line.s, 0.0, 6.0) + bump(line.s, line.s[-1], 6.0), 0.0, 1.0)
        widest = np.maximum(runs[0], runs[1])
        runs = [run * (1 - ends) + widest * ends for run in runs]
        ditched = cls == "paved_main" and name != "bridge_street" and name != "tysna_bridge"
        reach = half + max(float(widest.max()), DITCH_GUARD[1] if ditched else 0.0)
        x0, x1 = px.min() - reach - 2, px.max() + reach + 2
        z0, z1 = pz.min() - reach - 2, pz.max() + reach + 2
        c0, c1 = max(int(np.floor(x0 + HALF)), 0), min(int(np.ceil(x1 + HALF)), N - 1)
        r0, r1 = max(int(np.floor(z0 + HALF)), 0), min(int(np.ceil(z1 + HALF)), N - 1)
        sx, sz = X[r0:r1 + 1, c0:c1 + 1], Z[r0:r1 + 1, c0:c1 + 1]
        i, d, o, ok = line.nearest(sx, sz, reach=reach)
        along = line.along
        batter = np.where(o > 0, line.at(runs[1]), line.at(runs[0]))
        wgt = np.where(ok, 1.0 - smoothstep(half, half + batter, d), 0.0)
        if cls == "path":
            # A footpath is trodden into the ground more than built, but
            # for the last of it before a road, which it has to reach.
            wgt *= 0.7 + 0.3 * line.at(plan[name]["joined"])
        wgt = np.where(skip[i], 0.0, wgt)
        prof_here = line.at(prof)
        target = prof_here + camber(name, cls, sx, sz, o)
        sub = h[r0:r1 + 1, c0:c1 + 1]
        sub[...] = sub * (1 - wgt) + target * wgt
        held = np.where(ok & ~skip[i], 1.0 - smoothstep(half, half + 1.5, d), 0.0)
        if ditched:
            # Roadside ditches, where the road is on dry ground. They stop
            # short of the road's own ends inside the map and of every
            # other road that joins it: a track does not dip through one.
            ditch = np.where(ok, bump(np.abs(o), half + 3.4, 1.5), 0.0)
            dry = smoothstep(2.6, 4.0, prof_here) * (1 - np.exp(-(np.hypot(sx - BRIDGE_X, sz + 530) / 150.0) ** 2))
            dug = dry * (1 - skip[i]) * smoothstep(2.0, 9.0, clear_of(name, sx, sz, paved_only=False))
            for end, s_end in ((line.pts[0], along), (line.pts[-1], line.s[-1] - along)):
                if not on_edge(end):
                    dug = dug * smoothstep(0.0, 12.0, s_end)
            sub[...] = sub - 0.45 * ditch * dug
            held = np.maximum(held, np.where(ok, 1.0 - smoothstep(half + DITCH_GUARD[0], half + DITCH_GUARD[1], d), 0.0)
                              * np.clip(dug / 0.1, 0.0, 1.0))
        guard[r0:r1 + 1, c0:c1 + 1] = np.maximum(guard[r0:r1 + 1, c0:c1 + 1], held)
        road_data.append((name, cls, pts, straight, line, prof, skip))

    # ---- Ease the creases that are left ----
    # A seam in the land (the scarp's foot jumps where the nearest point of
    # the river does), the foot of a cut. Roads, ditches, the water's edges
    # and the bridge's abutments keep their shape.
    guard = np.maximum(guard, 1.0 - smoothstep(12.0, 18.0, dl))
    guard = np.maximum(guard, np.where(bok, 1.0 - smoothstep(8.0, 14.0, bd), 0.0))
    guard = np.maximum(guard, 1.0 - smoothstep(60.0, 70.0, np.hypot(X - BRIDGE_X, Z + 530.0)))
    for _ in range(6):
        sharp = ndimage.gaussian_filter(smoothstep(CREASE[0], CREASE[1], creases(h)), 1.5)
        sharp = np.clip(2.0 * sharp, 0.0, 1.0) * (1.0 - guard)
        h = (h * (1 - sharp) + ndimage.gaussian_filter(h, 2.0) * sharp).astype(np.float32)

    # The river keeps its bed whatever the roads did near it.
    h = np.where(in_river, np.minimum(h, bed), h).astype(np.float32)
    return dict(X=X, Z=Z, h=h, land=land, river=river, half_w=half_w, off=off, idx=idx, in_river=in_river,
                dl=dl, w=w, ox=ox, brook=brook, brook_y=brook_y, in_brook=in_brook, bd=bd, bok=bok,
                roads=road_data, town_reach=town_reach, bridge_reach=bridge_reach, gentle=gentle,
                shift=shift, depth_max=depth_max, bridge=bridge)


# --------------------------------------------------------------------------
# Land use, road surfaces, flow
# --------------------------------------------------------------------------

LAND = ["meadow", "pine_forest", "mixed_forest", "field", "town", "village", "wet_meadow",
        "riparian", "river", "sandbar", "brook", "yard"]


def land_use(m):
    X, Z, h = m["X"], m["Z"], m["land"]
    warp = 34.0 * fbm(150, 2, "fedge") + 9.0 * fbm(32, 2, "fedge2")
    upland = m["w"] > 0.55
    north = m["off"] < 0

    def depth_rect(x0, z0, x1, z1):
        return np.minimum(np.minimum(X - x0, x1 - X), np.minimum(Z - z0, z1 - Z))

    # Forest depth in metres (positive inside), before the wandering edge.
    road_gap = 150.0 + 0.10 * (Z + 1000)
    d_north = np.where(north & upland, np.minimum(np.abs(X - 312) - road_gap * 0.75, m["dl"] - 250.0 * 0 ), -500.0)
    d_north = np.where(north, np.minimum(d_north, -Z - 590.0), -500.0)
    d_west = depth_rect(-1100, -300, -550, 298)
    # South-east: east of a line from (303, 150) to (503, 1000), south of Z = 150.
    line_d = ((X - 303.0) - (Z - 150.0) * (200.0 / 850.0)) * 0.973
    d_se = np.minimum(line_d, Z - 150.0)
    depth = np.maximum(np.maximum(d_north, d_west), d_se) + warp
    depth = np.where(upland | (d_se + warp > 0), depth, np.minimum(depth, -5.0))
    forest = depth > 0

    lu = np.zeros(h.shape, np.uint8)
    wet = (~upland) & (h < 1.75 + 0.3 * fbm(60, 2, "wet"))
    lu[wet] = 6
    lu[(m["ox"] > 0.3)] = 6
    pine = fbm(190, 2, "pine") + 0.25 * (h - 12.0) > -0.15
    lu[forest & pine] = 1
    lu[forest & ~pine] = 2
    fx0, fz0, fx1, fz1 = FIELD_RECT
    fields = (depth_rect(fx0, fz0, fx1, fz1) + 6.0 * fbm(200, 1, "fieldedge") > 0) & ~forest
    lu[fields] = 3
    # Built ground and yards end as worn ground does, in a wandering line with
    # no square corner: a ruled edge shows from any height.
    settled = 11.0 * fbm(85, 2, "plotedge") + 4.0 * fbm(19, 2, "plotedge2")
    lu[plot_depth(X, Z, TOWN_RECT, 45.0) + settled > 0] = 4
    lu[plot_depth(X, Z, VILLAGE_RECT, 45.0) + settled > 0] = 5
    rip = (m["dl"] > 0) & (m["dl"] < 9.0 + 5.0 * fbm(40, 1, "rip")) & (m["town_reach"] < 0.5) & (m["bridge_reach"] < 0.5)
    lu[rip] = 7
    lu[m["bok"] & (m["bd"] < 6.5) & (lu != 4) & (lu != 3)] = 7
    lu[(m["dl"] > 0) & (m["dl"] < 11.0) & (m["gentle"] > 0.5) & (h < 0.75)] = 9
    for name, cx, cz, hx, hz, _ in YARDS:
        worn = 3.0 * fbm(27, 2, "yardedge") + 1.2 * fbm(8, 2, "yardedge2")
        lu[plot_depth(X, Z, (cx - hx, cz - hz, cx + hx, cz + hz), 0.45 * min(hx, hz)) + worn > 0] = 11
    lu[m["in_brook"]] = 10
    lu[m["in_river"]] = 8
    depth = np.where(lu == 11, np.minimum(depth, -4.0), depth)
    depth = np.where((lu == 4) | (lu == 5) | (lu == 3) | (lu == 8), np.minimum(depth, -1.0), depth)
    lu[(lu == 1) & (depth <= 0)] = 0
    lu[(lu == 2) & (depth <= 0)] = 0
    return lu, depth.astype(np.float32)


SURF = {"none": 0, "asphalt": 1, "shoulder": 2, "dirt": 3, "sand": 4, "footpath": 5, "bridge": 6}


def road_surfaces(m, scale=2):
    """Road surfaces at 0.5 m per texel.

    R: surface class of the nearest road. G: signed distance to the edge of
    its carriageway, 128 on the edge, 63.5 steps per metre, higher inside
    (so 0 is 2 m outside, 255 is 2 m inside). Sampled with filtering this
    gives a clean edge at any zoom. B: gravel shoulder, 0..255.
    """
    side = (N - 1) * scale
    cls_img = np.zeros((side, side), np.uint8)
    sdf_img = np.zeros((side, side), np.uint8)
    sh_img = np.zeros((side, side), np.uint8)
    texel = 1.0 / scale
    for name, cls, pts, straight, line, prof, skip in m["roads"]:
        c = CLASSES[cls]
        half = 0.5 * c["width"]
        reach = half + max(c["shoulder"] + 0.8, 2.1)
        px, pz = line.pts[:, 0], line.pts[:, 1]
        c0 = max(int((px.min() - reach + HALF) * scale), 0)
        c1 = min(int((px.max() + reach + HALF) * scale) + 1, side - 1)
        r0 = max(int((pz.min() - reach + HALF) * scale), 0)
        r1 = min(int((pz.max() + reach + HALF) * scale) + 1, side - 1)
        xs = (np.arange(c0, c1 + 1) + 0.5) * texel - HALF
        zs = (np.arange(r0, r1 + 1) + 0.5) * texel - HALF
        sx, sz = np.meshgrid(xs, zs)
        i, d, o, ok = line.nearest(sx, sz, reach=reach)
        gap = skip[i] & (name != "tysna_bridge")
        sd = np.where(ok & ~gap, d - half, 99.0)
        v = np.clip(128.0 - sd * 63.5, 0, 255).astype(np.uint8)
        code = SURF["bridge"] if name == "tysna_bridge" else SURF[c["surface"]]
        sub_c, sub_v, sub_s = (a[r0:r1 + 1, c0:c1 + 1] for a in (cls_img, sdf_img, sh_img))
        win = (v > sub_v) | ((v >= 128) & (sd < 90))
        sub_c[win] = code
        sub_v[win] = v[win]
        if c["shoulder"] > 0 and name != "tysna_bridge":
            band = 1.0 - smoothstep(c["shoulder"], c["shoulder"] + 0.7, sd)
            band = np.where((sd > -0.3) & (sd < 90), band, 0.0)
            sub_s[...] = np.maximum(sub_s, (255 * band).astype(np.uint8))
        sub_s[v >= 128] = 0
    return cls_img, sdf_img, sh_img


def flow_map(m, step=4):
    """Surface flow of the Tysna: R, G = velocity X, Z in m/s mapped from
    -1.5..1.5 to 0..255; B = depth, 0..5 m to 0..255."""
    idx, off, half_w = m["idx"][::step, ::step], m["off"][::step, ::step], m["half_w"][::step, ::step]
    h = m["h"][::step, ::step]
    river = m["river"]
    t = np.clip(off / half_w, -1.2, 1.2)
    # Under the bridge the piers and abutments take two fifths of the section
    # and the scour hole between them carries nothing, so the water runs fast
    # there although the bed is deeper.
    bridge = m["bridge"][::step, ::step]
    area = (half_w * 2) * (0.62 * (m["depth_max"][::step, ::step] - 0.6 * bridge)) * (1.0 - 0.4 * bridge)
    speed = np.clip(95.0 / area, 0.25, 1.35) * (1.0 - 0.75 * np.clip(np.abs(t), 0, 1) ** 2.5)
    vx, vz = river.tan[idx, 0] * speed, river.tan[idx, 1] * speed
    inside = m["in_river"][::step, ::step]
    enc = lambda v: np.clip((v / 1.5) * 127.5 + 127.5, 0, 255).astype(np.uint8)
    depth = np.clip(-h, 0, 5) / 5 * 255
    out = np.dstack([enc(vx), enc(vz), np.where(inside, depth, 0).astype(np.uint8)])
    return out[:-1, :-1]


# --------------------------------------------------------------------------
# Output
# --------------------------------------------------------------------------

def write(out, m):
    out.mkdir(parents=True, exist_ok=True)
    h = m["h"]
    lo, hi = float(np.floor(h.min() - 0.5)), float(np.ceil(h.max() + 0.5))
    q = np.round((h - lo) / (hi - lo) * 65535.0).astype(np.uint16)
    Image.fromarray(q).save(out / "height.png")
    lu, depth = land_use(m)
    Image.fromarray(lu[:-1, :-1]).save(out / "landuse.png")
    fd = np.clip(depth[:-1, :-1], -127.0, 127.0)
    Image.fromarray((fd + 128.0).astype(np.uint8)).save(out / "forest_depth.png")
    cls_img, sdf_img, sh_img = road_surfaces(m)
    Image.fromarray(np.dstack([cls_img, sdf_img, sh_img])).save(out / "road_surface.png")
    Image.fromarray(flow_map(m)).save(out / "river_flow.png")

    hq = lo + q.astype(np.float64) / 65535.0 * (hi - lo)  # heights as the engine will read them
    roads = []
    for name, cls, pts, straight, line, prof, skip in m["roads"]:
        c = CLASSES[cls]
        keep = np.arange(0, len(line.pts), 2)
        if keep[-1] != len(line.pts) - 1:
            keep = np.append(keep, len(line.pts) - 1)
        # Where the file will say they are, and on the ground as the engine has it.
        px, pz = np.round(line.pts[keep, 0], 2), np.round(line.pts[keep, 1], 2)
        y = on_terrain(hq, px, pz)
        if name == "tysna_bridge":
            y = np.full(len(keep), DECK)
        roads.append(dict(
            name=name, **{"class": cls}, surface=c["surface"], width=c["width"], shoulder=c["shoulder"],
            length=round(float(line.s[-1]), 1), bridge=name == "tysna_bridge",
            control=[[float(a), float(b)] for a, b in pts], straight=straight,
            points=[[round(float(a), 2), round(float(b), 3), round(float(c2), 2), int(s)]
                    for a, b, c2, s in zip(px, y, pz, skip[keep])],
        ))
    (out / "roads.json").write_text(json.dumps(dict(
        note="points are [x, y, z, gap]: centre line every 2 m, y on the terrain (deck level on the bridge); "
             "gap = 1 where no road surface is laid (bridge deck, brook crossings, the ford)",
        classes=CLASSES, roads=roads), separators=(",", ":")))

    river, brook = m["river"], m["brook"]
    rk = np.arange(0, len(river.pts), 4)
    half_c = np.zeros(len(river.pts))
    cnt = np.zeros(len(river.pts))
    np.add.at(half_c, m["idx"].ravel(), m["half_w"].ravel())
    np.add.at(cnt, m["idx"].ravel(), 1)
    half_c = half_c / np.maximum(cnt, 1)
    bk = np.arange(0, len(brook.pts), 2)
    inside = (np.abs(brook.pts[:, 0]) <= HALF) & (np.abs(brook.pts[:, 1]) <= HALF)
    water = dict(
        river=dict(name="Tysna", level=0.0, flows="west to east",
                   note="centre is [x, z, half width]; the water surface is flat at `level`; "
                        "depth is -height inside the river mask (landuse 8)",
                   ford=dict(x=FORD_X, z=-484.0, length=100.0, max_depth=0.55),
                   centre=[[round(float(river.pts[i, 0]), 1), round(float(river.pts[i, 1]), 1),
                            round(float(half_c[i]), 1)] for i in rk if cnt[i] > 0]),
        brook=dict(name="Mill brook", flows="south to north, into the Tysna beside the old mill",
                   note="centre is [x, surface y, z, half width]; the surface follows the bed down",
                   centre=[[round(float(brook.pts[i, 0]), 1), round(float(m["brook_y"][i]), 2),
                            round(float(brook.pts[i, 1]), 1),
                            round(float(1.9 + 0.5 * np.sin(brook.s[i] / 37.0)), 2)] for i in bk if inside[i]]),
    )
    (out / "water.json").write_text(json.dumps(water, separators=(",", ":")))

    counts = np.bincount(lu[:-1, :-1].ravel(), minlength=len(LAND))
    meta = dict(
        name="slice01", title="First slice: Pervomaisk", seed=SEED,
        size_m=SIZE, origin_xz=[-HALF, -HALF], axes="+X east, +Z south, +Y up; rasters are north-up",
        datum="Y = 0 is the Tysna's surface; add 104.0 for metres above sea level",
        height=dict(file="height.png", side=N, spacing_m=1.0, format="16-bit grey PNG",
                    min_m=lo, max_m=hi, decode="y = min_m + value / 65535 * (max_m - min_m)",
                    lowest=round(float(h.min()), 2), highest=round(float(h.max()), 2)),
        landuse=dict(file="landuse.png", side=N - 1, texel_m=1.0, classes=LAND,
                     area_km2={n: round(float(c) / 1e6, 3) for n, c in zip(LAND, counts)}),
        forest_depth=dict(file="forest_depth.png", side=N - 1, texel_m=1.0,
                          decode="metres into the forest = value - 128 (negative outside, clamped)"),
        road_surface=dict(file="road_surface.png", side=(N - 1) * 2, texel_m=0.5,
                          channels="R = surface class of the nearest road; G = signed distance to its "
                                   "carriageway edge: metres inside = (value - 128) / 63.5; "
                                   "B = gravel shoulder 0..255", classes=SURF),
        river_flow=dict(file="river_flow.png", side=(N - 1) // 4, texel_m=4.0,
                        channels="R, G = surface velocity X, Z: v = (value - 127.5) / 127.5 * 1.5 m/s; "
                                 "B = depth: value / 255 * 5 m"),
        town=dict(plan_origin_xz=[TOWN_X0, TOWN_Z0], note="plan metres (mx east, mz south) to world: "
                  "X = plan_origin.x + mx, Z = plan_origin.z + mz; plan px to plan m: "
                  "mx = (px - 42) * 0.565, mz = (py - 99) * 0.565", rect=TOWN_RECT),
        village=dict(rect=VILLAGE_RECT), fields=dict(rect=FIELD_RECT),
        shelterbelts=[dict(from_xz=list(a), to_xz=list(b)) for a, b in SHELTERBELTS],
        spawn=dict(x=SPAWN[0], z=SPAWN[1], y=round(float(bilinear(hq, SPAWN[0], SPAWN[1])), 2),
                   faces="north (-Z)", note="on Plant Road just outside the south gate"),
        bridge=dict(x=BRIDGE_X, z_north=BRIDGE_Z[0], z_south=BRIDGE_Z[1], length=BRIDGE_Z[1] - BRIDGE_Z[0],
                    deck_y=DECK, water_width=round(float(2 * m["half_w"][np.abs(m["Z"] + 530) < 1][
                        np.argmin(np.abs(m["X"][np.abs(m["Z"] + 530) < 1] - 300))]), 1)),
        yards=[dict(name=n, x=cx, z=cz, half_x=hx, half_z=hz,
                    y=round(float(bilinear(hq, cx, cz)), 2)) for n, cx, cz, hx, hz, _ in YARDS],
        pois=[dict(name=n, x=x, z=z, y=round(float(bilinear(hq, x, z)), 2)) for n, x, z in POIS],
        files=["height.png", "landuse.png", "forest_depth.png", "road_surface.png", "river_flow.png",
               "roads.json", "water.json"],
    )
    (out / "slice01.json").write_text(json.dumps(meta, indent=1))
    return meta


if __name__ == "__main__":
    target = Path(sys.argv[1])
    model = build()
    info = write(target, model)
    print(json.dumps({k: info[k] for k in ("height", "bridge", "yards", "pois")}, indent=1))
    print(info["landuse"]["area_km2"])
    for name, cls, pts, straight, line, prof, skip in model["roads"]:
        g = np.abs(np.gradient(prof)) * 100
        k = int(g.argmax())
        print(f"{name:20s} {cls:13s} {line.s[-1]:7.0f} m  y {prof.min():5.1f}..{prof.max():5.1f}  "
              f"max grade {g.max():4.1f}% at ({line.pts[k, 0]:.0f}, {line.pts[k, 1]:.0f})")
