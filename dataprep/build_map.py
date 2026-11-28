"""Builds engine/data/map_v1.bin, the map the engine carries (PLAN step 4).

Inputs (GLORYLAND/sources, see sources/SOURCES.md):
  etopo2022/derived/cell_counts_above_m150_to_p20_step5.npy  per 0.5 deg cell: points (of 900) above each level
  etopo2022/strait_<name>_15s.nc                             ETOPO 2022 15" windows round each strait
Run:  python -I build_map.py <sources dir> <output .bin>
Floats are used here, in data prep only; the engine reads whole numbers.

Layout (little-endian):
  "GLMP" u16 version=1 u16 rows=360 u16 cols=720 i16 level0=-150 u16 step=5 u16 levels=35 u16 points=900
  geometry: u32 north-south neighbour distance (m); u32 x 360 east-west distance per row (m);
            u32 x 359 diagonal distance between row r and r+1 (m)
  land: u8 x 259,200 class per cell (0 sea at every level, 1 land at every level, 2 mixed);
        u32 mixed count; then per mixed cell, in cell order, u16 x 35 points above each level
  straits: u16 count; per strait: u8 name length, name (ASCII), i32 sill (cm; the crossing is dry below it),
           u16 bridge cells, u32 x n cell ids (dry path at sill - 1 m, in order), u32 cut edges,
           (u32, u32) x n cell pairs that the water separates at sill + 0.5 m
Cell id = row x 720 + column; row 0 is -89.75 (south), column 0 is -179.75 (west).
"""
import hashlib
import math
import os
import struct
import sys
from collections import deque

import numpy as np
from scipy import ndimage
from scipy.io import netcdf_file

SRC, OUT = sys.argv[1:3]
ROWS, COLS, LEVEL0, STEP, NLEV, POINTS = 360, 720, -150, 5, 35, 900
R_EARTH = 6_371_008.8  # IUGG mean Earth radius, m

# Each strait: which two seas it joins (edges of its window) and which two lands it separates.
# Water is joined through 8 neighbours and land through 4, so exactly one of the two links its pair of edges
# at any sea level (a water path and a land path can never cross at a pixel corner).
STRAITS = [
    # name, water sides, land sides         seas joined / lands separated
    ("bab_el_mandeb", ("N", "S"), ("W", "E")),         # Red Sea / Gulf of Aden; Africa / Arabia
    ("hormuz", ("W", "E"), ("S", "N")),                # Persian Gulf / Gulf of Oman; Arabia / Iran
    ("gibraltar", ("W", "E"), ("S", "N")),             # Atlantic / Mediterranean; Africa / Europe
    ("bosporus_dardanelles", ("W", "E"), ("N", "S")),  # Aegean / Black Sea; Europe / Anatolia
    ("dover", ("W", "E"), ("N", "S")),                 # Channel / North Sea; Britain / France
    ("korea_tsushima", ("W", "E"), ("N", "S")),        # East China Sea / Sea of Japan; Korea / Kyushu
    ("bering", ("N", "S"), ("W", "E")),                # Arctic / Pacific; Asia / America
    ("lombok_wallace", ("N", "S"), ("W", "E")),        # Bali Sea / Indian Ocean; Bali / Lombok
    ("torres", ("W", "E"), ("N", "S")),                # Arafura Sea / Coral Sea; New Guinea / Australia
    ("bass", ("W", "E"), ("N", "S")),                  # Indian Ocean / Tasman Sea; Victoria / Tasmania
]


def great_circle(lat1, lon1, lat2, lon2):
    p1, p2, dl = math.radians(lat1), math.radians(lat2), math.radians(lon2 - lon1)
    c = math.sin(p1) * math.sin(p2) + math.cos(p1) * math.cos(p2) * math.cos(dl)
    return R_EARTH * math.acos(max(-1.0, min(1.0, c)))


lat_c = [-89.75 + 0.5 * r for r in range(ROWS)]
ns = round(great_circle(0.0, 0.0, 0.5, 0.0))
ew = [round(great_circle(lat_c[r], 0.0, lat_c[r], 0.5)) for r in range(ROWS)]
diag = [round(great_circle(lat_c[r], 0.0, lat_c[r + 1], 0.5)) for r in range(ROWS - 1)]

counts = np.load(os.path.join(SRC, "etopo2022", "derived", "cell_counts_above_m150_to_p20_step5.npy"))
assert counts.shape == (ROWS, COLS, NLEV) and counts.dtype == np.uint16
flat = counts.reshape(-1, NLEV)
assert (np.diff(flat.astype(np.int32), axis=1) <= 0).all(), "counts must not rise with sea level"
cls = np.full(ROWS * COLS, 2, np.uint8)
cls[(flat == 0).all(axis=1)] = 0
cls[(flat == POINTS).all(axis=1)] = 1
mixed = flat[cls == 2]


def load15(name):
    f = netcdf_file(os.path.join(SRC, "etopo2022", f"strait_{name}_15s.nc"), "r", mmap=False)
    z = f.variables["z"][:].astype(np.float64)
    la = f.variables["latitude"][:].copy()
    lo = f.variables["longitude"][:].copy()
    f.close()
    assert np.isfinite(z).all()
    return z, la, lo


def edge(arr, side):
    return {"N": arr[-1, :], "S": arr[0, :], "W": arr[:, 0], "E": arr[:, -1]}[side]


def water_linked(z, level, a, b):
    lab, _ = ndimage.label(z < level, structure=np.ones((3, 3)))
    ea, eb = edge(lab, a), edge(lab, b)
    return bool(set(ea[ea > 0]) & set(eb[eb > 0]))


def sill_of(z, water):
    lo, hi = -1000.0, 50.0
    if water_linked(z, lo, *water):
        return None
    assert water_linked(z, hi, *water)
    for _ in range(50):
        mid = (lo + hi) / 2
        lo, hi = (lo, mid) if water_linked(z, mid, *water) else (mid, hi)
    return hi


def cell_of(lat, lon):
    return int((lat + 90) // 0.5) * COLS + int((lon + 180) // 0.5)


def dry_path(z, level, land):
    """Shortest 4-connected path of dry pixels from land side A's edge to side B's edge (BFS, fixed order)."""
    dry = z > level
    h, w = dry.shape
    starts = {"N": [(h - 1, j) for j in range(w)], "S": [(0, j) for j in range(w)],
              "W": [(i, 0) for i in range(h)], "E": [(i, w - 1) for i in range(h)]}
    goal = set(starts[land[1]])
    prev = {}
    q = deque()
    for p in starts[land[0]]:
        if dry[p]:
            prev[p] = None
            q.append(p)
    while q:
        p = q.popleft()
        if p in goal:
            path = []
            while p is not None:
                path.append(p)
                p = prev[p]
            return path[::-1]
        for di, dj in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            n = (p[0] + di, p[1] + dj)
            if 0 <= n[0] < h and 0 <= n[1] < w and dry[n] and n not in prev:
                prev[n] = p
                q.append(n)
    return None


straits_out = []
for name, water, land in STRAITS:
    z, la, lo = load15(name)
    s = sill_of(z, water)
    if s is None:
        sill_cm, bridge, level = -100000, [], 20.0
        print(f"{name:22s} water linked even at -1000 m: the crossing is never dry")
    else:
        sill_cm = int(round(s * 100))
        path = dry_path(z, s - 1.0, land)
        assert path is not None, f"{name}: no dry path 1 m below the sill"
        bridge = []
        for i, j in path:
            c = cell_of(la[i], lo[j])
            if not bridge or bridge[-1] != c:  # back-to-back repeats only: each step is to a neighbour
                bridge.append(c)
        level = s + 0.5
    # Labels at the cut level: which land side each dry pixel belongs to.
    lab, _ = ndimage.label(z > level)  # land: 4-connected (water is 8-connected; the pair never cross)
    ea, eb = edge(lab, land[0]), edge(lab, land[1])
    side_a, side_b = set(ea[ea > 0]), set(eb[eb > 0])
    assert not (side_a & side_b), f"{name}: the land sides still touch above the sill"
    tag = np.zeros(lab.shape, np.int8)  # 0 water, 1 side A, 2 side B, 3 other land
    tag[lab > 0] = 3
    tag[np.isin(lab, sorted(side_a))] = 1
    tag[np.isin(lab, sorted(side_b))] = 2
    cells = {}
    for i in range(z.shape[0]):
        for j in range(z.shape[1]):
            cells.setdefault(cell_of(la[i], lo[j]), [0, 0, 0, 0])[tag[i, j]] += 1
    label = {}
    for c, n in cells.items():
        label[c] = 0 if n[1] + n[2] + n[3] == 0 else max((1, 2, 3), key=lambda k: (n[k], -k))
    cuts = set()
    for c in sorted(label):
        r, col = divmod(c, COLS)
        for dr in (-1, 0, 1):
            for dc in (-1, 0, 1):
                if dr or dc:
                    d = (r + dr) * COLS + (col + dc) % COLS
                    if d in label and label[d] != label[c]:
                        cuts.add((min(c, d), max(c, d)))
    cuts = sorted(cuts)
    print(f"{name:22s} sill {sill_cm / 100:9.2f} m  bridge cells {len(bridge):3d}  cut edges {len(cuts):4d}  "
          f"window cells {len(cells)}")
    straits_out.append((name, sill_cm, bridge, cuts))

b = bytearray()
b += b"GLMP" + struct.pack("<HHHhHHH", 1, ROWS, COLS, LEVEL0, STEP, NLEV, POINTS)
b += struct.pack("<I", ns) + struct.pack(f"<{ROWS}I", *ew) + struct.pack(f"<{ROWS - 1}I", *diag)
b += cls.tobytes() + struct.pack("<I", len(mixed)) + mixed.astype("<u2").tobytes()
b += struct.pack("<H", len(straits_out))
for name, sill_cm, bridge, cuts in straits_out:
    nb = name.encode("ascii")
    b += struct.pack("<B", len(nb)) + nb + struct.pack("<iH", sill_cm, len(bridge))
    b += struct.pack(f"<{len(bridge)}I", *bridge)
    b += struct.pack("<I", len(cuts)) + b"".join(struct.pack("<II", x, y) for x, y in cuts)
os.makedirs(os.path.dirname(os.path.abspath(OUT)), exist_ok=True)
with open(OUT, "wb") as f:
    f.write(bytes(b))
print(f"classes: sea {int((cls == 0).sum())}, land {int((cls == 1).sum())}, mixed {len(mixed)}")
print(f"ns {ns} m; ew row 179 {ew[179]} m, row 0 {ew[0]} m; diag row 179 {diag[179]} m")
print(f"{OUT}: {len(b)} bytes, sha256 {hashlib.sha256(bytes(b)).hexdigest()}")
