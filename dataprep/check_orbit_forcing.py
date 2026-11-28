"""Second proof of the orbit table's time alignment (PLAN 6a): rebuild Talento & Ganopolski's forcing f from
Laskar La2004 and compare it with their published f at the alignment the table uses (entry i = Laskar year
i - 999 kyr) and shifted one kyr either way. Floats: a check only; the engine uses their published f (D2).

  python -I check_orbit_forcing.py <sources dir>

Method reverse-engineered in session 3 (research_notes/session3_foundation/03_Talento2021.md; their own script
is not published):
  smx_o = max over the year of daily-mean insolation at 65 N with e = 0, S0 = 1361.974 W/m2
  smx_p = the same with Laskar's e and perihelion (w = pibar + 180 deg), obliquity fixed at 23.1926 deg,
          S0 = 1370.053 W/m2
  f = smx_p + 1.04 (smx_o - mean(smx_o))
"""
import sys

import numpy as np
import scipy.io as sio

src = sys.argv[1]


def load(p):
    return np.array([ln.replace("D", "E").split() for ln in open(p) if ln.strip()], dtype=float)


past = load(f"{src}/laskar2004/INSOLN.LA2004.BTL.ASC")
fut = load(f"{src}/laskar2004/INSOLP.LA2004.BTL.ASC")
L = {int(round(r[0])): r[1:] for r in np.vstack([past, fut[1:]])}
theirs = np.asarray(
    sio.loadmat(f"{src}/talento2021/Model/Solutions_Accepted/low_sols1_final_final_info.mat")["f"], dtype=float
).ravel()
assert theirs.shape == (2000,)

phi = np.radians(65.0)
lam = np.radians(np.linspace(0, 360, 36001))


def qmax(e, eps, w, s0):
    d = np.arcsin(np.sin(eps) * np.sin(lam))
    rho = (1 + e * np.cos(lam - w)) / (1 - e * e)
    h0 = np.arccos(np.clip(-np.tan(phi) * np.tan(d), -1, 1))
    return (s0 / np.pi * rho**2 * (h0 * np.sin(phi) * np.sin(d) + np.cos(phi) * np.cos(d) * np.sin(h0))).max()


# The one-kyr shifts read -1,000 and +1,001 kyr too. The mean of smx_o is taken over the same 2,000 years as
# theirs (-999..+1,000) in every case, so only the alignment changes.
# Measured 28 Nov 2026 (session 4): table alignment max 0.1248, median 0.0351; one kyr older max 17.64, median
# 4.25; one kyr younger max 17.72, median 4.22 (W/m2).
years = np.arange(-999, 1001)
o_mean = np.array([qmax(0.0, L[y][1], 0.0, 1361.974) for y in years]).mean()


def rebuild_at(offset):
    ys = years + offset
    o = np.array([qmax(0.0, L[y][1], 0.0, 1361.974) for y in ys])
    p = np.array([qmax(L[y][0], np.radians(23.1926), L[y][2] + np.pi, 1370.053) for y in ys])
    return p + 1.04 * (o - o_mean)


for offset, label in ((0, "table alignment (i -> i - 999 kyr)"), (-1, "one kyr older"), (+1, "one kyr younger")):
    gap = np.abs(rebuild_at(offset) - theirs)
    print(f"{label:36s} max {gap.max():8.4f}  median {np.median(gap):8.4f} W/m2")
