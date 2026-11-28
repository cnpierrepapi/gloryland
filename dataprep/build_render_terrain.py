"""Builds web/public/terrain.bin, the 3D world's land (session 5, the dev3pack slice). Render data only: the laws
never read it (they use data/map_v1.bin).

Source: ETOPO 2022 60 arc-second surface (sources/etopo2022/full60s, see sources/SOURCES.md), averaged onto the law
grid's 0.5 degree cells over lon -28..158, lat -46..82 (Africa, Europe and Asia with a sea margin).

Per cell: mean height (whole metres), the share of its 900 points above the start sea level (-42.88 m, Spratt &
Lisiecki 2016 short stack), and a kind, by public rule:
  sea  = less than half the points above the sea, AND joined (8 neighbours) to the region's edge through such cells;
  lake = less than half above the sea, not joined to the edge, and the cell's mean below -100 m (a deep closed
         basin that holds water today: the Caspian, the Dead Sea);
  land = everything else (a shallow closed hollow such as Qattara is drawn as land at the sea's height, so no false
         sea shows; the law map's own water rule is map v2, after the submission).

Colour (his direction, 28 Nov: the world mimics the real Earth): each cell's mean colour in NASA's Blue Marble
"Whole world - land and oceans 12000" (24000 x 12000, public domain, sources/bluemarble/, see SOURCES.md). It is
today's Earth, so it stands in for the 300 ka start state (no ice law in the render yet); the README says so.

File (little-endian): b"GLTR", u16 version 2, u16 rows, u16 cols, i16 lat0 x 2, i16 lon0 x 2 (south-west corner),
then per cell, row by row from the south, west to east: i16 mean height (m), u8 kind (0 sea, 1 land, 2 lake),
u8 land share x 255, u8 red, u8 green, u8 blue.

Run: python dataprep/build_render_terrain.py   (needs h5py, numpy, scipy, Pillow)
"""
import hashlib
import os
import struct
import sys

import h5py
import numpy as np
from PIL import Image
from scipy import ndimage

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, "..", "..", "sources", "etopo2022", "full60s", "ETOPO_2022_v1_60s_N90W180_surface.nc")
OUT = os.path.join(HERE, "..", "web", "public", "terrain.bin")
COLOUR = os.path.join(HERE, "..", "..", "sources", "bluemarble", "whole_world_land_oceans_12000.jpg")
COLOUR_SHA = "e38957ed3999348670d7855569a1e6775a1b2ca789d74f15b04912889d116219"
SEA = -42.88
LAT0, LAT1 = -46, 82
LON0, LON1 = -28, 158
PTS = 30  # one-minute points per half degree


def main():
    rows = (LAT1 - LAT0) * 2
    cols = (LON1 - LON0) * 2
    f = h5py.File(SRC, "r")
    z = f["z"]
    lat = f["lat"]
    lon = f["lon"]
    # Index of the first point of each band: lat[0] = -89.9917 (the centre of the first minute), so the
    # minute starting at -46.0 has index (90 - 46) * 60.
    i0 = (LAT0 + 90) * 60
    j0 = (LON0 + 180) * 60
    assert abs(lat[i0] - (LAT0 + 1 / 120)) < 1e-6 and abs(lon[j0] - (LON0 + 1 / 120)) < 1e-6, (lat[i0], lon[j0])
    mean = np.zeros((rows, cols), np.float64)
    share = np.zeros((rows, cols), np.float64)
    for r in range(rows):
        band = np.asarray(z[i0 + r * PTS : i0 + (r + 1) * PTS, j0 : j0 + cols * PTS], dtype=np.float64)
        blocks = band.reshape(PTS, cols, PTS)
        mean[r] = blocks.mean(axis=(0, 2))
        share[r] = (blocks > SEA).mean(axis=(0, 2))
    wet = share < 0.5
    labels, n = ndimage.label(wet, structure=np.ones((3, 3), bool))
    edge = set(np.unique(np.concatenate([labels[0], labels[-1], labels[:, 0], labels[:, -1]]))) - {0}
    sea = np.isin(labels, list(edge))
    lake = wet & ~sea & (mean < -100)
    kind = np.where(sea, 0, np.where(lake, 2, 1)).astype(np.uint8)
    heights = np.clip(np.round(mean), -11000, 9000).astype("<i2")
    share8 = np.round(share * 255).astype(np.uint8)
    with open(COLOUR, "rb") as fh:
        assert hashlib.sha256(fh.read()).hexdigest() == COLOUR_SHA, "Blue Marble file is not the pinned one"
    Image.MAX_IMAGE_PIXELS = None
    im = Image.open(COLOUR).convert("RGB")
    ppd = im.size[0] / 360  # pixels per degree (66.67)
    box = ((LON0 + 180) * ppd, (90 - LAT1) * ppd, (LON1 + 180) * ppd, (90 - LAT0) * ppd)
    rgb = np.asarray(im.resize((cols, rows), Image.BOX, box=box), dtype=np.uint8)[::-1]  # rows from the south
    hb = heights.view(np.uint8).reshape(rows, cols, 2)
    body = np.stack([hb[..., 0], hb[..., 1], kind, share8, rgb[..., 0], rgb[..., 1], rgb[..., 2]], axis=-1)
    head = b"GLTR" + struct.pack("<HHHhh", 2, rows, cols, LAT0 * 2, LON0 * 2)
    data = head + body.tobytes()
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "wb") as fh:
        fh.write(data)
    print(f"{OUT}: {len(data)} bytes, sha256 {hashlib.sha256(data).hexdigest()}")
    print(f"cells {rows}x{cols}; sea {int(sea.sum())}, land {int((kind == 1).sum())}, lake {int(lake.sum())}")
    # Checks at named places (cell holding the point): kind and mean height.
    def at(lat_, lon_):
        r, c = int((lat_ - LAT0) * 2), int((lon_ - LON0) * 2)
        return ["sea", "land", "lake"][kind[r, c]], int(heights[r, c]), round(float(share[r, c]), 2), tuple(int(v) for v in rgb[r, c])
    for name, la, lo in [
        ("Olorgesailie, Kenya", -1.58, 36.45),
        ("Qattara Depression", 29.5, 27.0),
        ("Caspian, south basin", 39.0, 51.0),
        ("Dead Sea", 31.5, 35.5),
        ("Mediterranean, Ionian", 36.0, 19.0),
        ("Everest", 27.99, 86.93),
        ("Bab el-Mandeb", 12.6, 43.4),
        ("Persian Gulf (dry at -43 m?)", 27.0, 51.0),
        ("Sahara, Libya", 25.0, 15.0),
        ("Congo basin", 0.0, 22.0),
        ("Siberian taiga", 60.0, 100.0),
    ]:
        print(f"  {name:<30} {at(la, lo)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
