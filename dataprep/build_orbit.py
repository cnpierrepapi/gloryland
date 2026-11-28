"""Orbit table (PLAN 6a): Laskar La2004 + Talento & Ganopolski's published forcing f, -999..+1,000 kyr.

Two modes, both reading only `sources/` (listed in sources/SOURCES.md):

  python -I build_orbit.py checks <sources dir> <out dir>
      Writes the three check files the engine's tests read (data/checks/):
      - la2004_window.txt   the 2,000 Laskar rows, verbatim, t = -999..+1,000 kyr (INSOLN for t <= 0,
                            INSOLP for t > 0; row 0 is the same in both files and that is asserted)
      - talento_f.txt       Talento's published 2,000-step f (accepted-solutions file), one row per kyr
      - krapp_orbit.csv     Krapp's 72 snapshot times: his BL91 orbit rows (that time and one kyr older)
                            and the orbit inputs stored in his coefficient files (training-normalised and
                            centred), plus his training mean and std per input

  python -I build_orbit.py table <sources dir> <out .bin>
      Writes data/orbit_v1.bin (its SHA-256 is pinned in src/orbit.rs).

Fixed point at 10^12, rounded half to even. Laskar's columns are converted from their decimal text exactly
(Decimal, no float). The derived columns (obliquity in degrees, e sin w, e cos w with w = Laskar's pibar,
Krapp's convention) are computed in float64 here; the engine never does trig. Talento's f is converted from
the exact binary value MATLAB stored.

File layout (little endian): b"GLORBT01", i64 first kyr (-999), u32 rows (2000), u32 columns (7), then per
row 7 x i64: eccentricity, obliquity (rad), pibar (rad), obliquity (deg), e sin w, e cos w, f (W/m2).
"""
import io
import math
import struct
import sys
import tarfile
from decimal import ROUND_HALF_EVEN, Decimal
from pathlib import Path

ONE = Decimal(10) ** 12
FIRST_KYR, LAST_KYR = -999, 1000
ROWS = LAST_KYR - FIRST_KYR + 1


def fixed(d: Decimal) -> int:
    return int((d * ONE).to_integral_value(rounding=ROUND_HALF_EVEN))


def laskar_lines(src: Path) -> dict:
    """kyr -> the verbatim line, for -999..+1,000."""
    out = {}
    for name, keep in (("INSOLN.LA2004.BTL.ASC", lambda k: FIRST_KYR <= k <= 0),
                       ("INSOLP.LA2004.BTL.ASC", lambda k: 0 <= k <= LAST_KYR)):
        for line in (src / "laskar2004" / name).read_text().splitlines():
            parts = line.split()
            if len(parts) != 4:
                continue
            whole, frac = parts[0].split(".")
            assert set(frac) == {"0"}, line
            k = int(whole)
            if keep(k):
                if k in out:
                    assert out[k].split()[1:] == parts[1:], f"row {k} differs between the two files"
                    continue
                out[k] = line.rstrip()
    assert sorted(out) == list(range(FIRST_KYR, LAST_KYR + 1)), "Laskar window incomplete"
    return out


def talento_f(src: Path):
    import numpy as np
    import scipy.io as sio
    m = sio.loadmat(src / "talento2021/Model/Solutions_Accepted/low_sols1_final_final_info.mat")
    f = np.asarray(m["f"], dtype=np.float64).ravel()
    assert f.shape == (ROWS,), f.shape
    return [float(x) for x in f]


def krapp(src: Path):
    import glob
    import h5py
    import numpy as np
    import scipy.io as sio
    keys = ("obl", "esinpre", "ecospre")
    files = sorted(glob.glob(str(src / "krapp2021/data/coeffs/*.nc")))
    assert len(files) == 41, len(files)
    first = None
    for fn in files:
        with h5py.File(fn, "r") as h:
            got = {"time": h["time"][:].astype(np.float64)}
            for k in keys:
                got[k] = h[k][:].astype(np.float64)
                got[k + "_mean"] = float(h[k].attrs["mean"][0])
                got[k + "_std"] = float(h[k].attrs["std"][0])
        if first is None:
            first = got
        else:
            for k, v in got.items():
                assert np.array_equal(np.asarray(v), np.asarray(first[k])), f"{fn}: {k} differs between coeff files"
    with tarfile.open(src / "krapp2021/code/inputs.tar.gz", "r:gz") as tar:
        member = next(m for m in tar.getmembers() if m.name.endswith("data/external/orbital_parameter_data.mat"))
        bl = np.asarray(sio.loadmat(io.BytesIO(tar.extractfile(member).read()))["m"], dtype=np.float64)
    assert bl.shape == (5001, 4)
    by_kyr = {int(round(r[0])): r for r in bl}  # time in kyr, 0 and negative
    return first, by_kyr


def write_checks(src: Path, out: Path):
    out.mkdir(parents=True, exist_ok=True)
    lines = laskar_lines(src)
    with open(out / "la2004_window.txt", "w", newline="\n") as fh:
        fh.write("# Laskar et al. 2004 (A&A 428, 261-285), La2004 solution, files INSOLN.LA2004.BTL.ASC (t <= 0)\n")
        fh.write("# and INSOLP.LA2004.BTL.ASC (t > 0) from https://ssp.imcce.fr/insola/earth/online/earth/La2004/\n")
        fh.write("# Rows copied verbatim. Columns: t (kyr from J2000), eccentricity, obliquity (rad), longitude of\n")
        fh.write("# perihelion from the moving equinox (rad).\n")
        for k in range(FIRST_KYR, LAST_KYR + 1):
            fh.write(lines[k] + "\n")
    f = talento_f(src)
    with open(out / "talento_f.txt", "w", newline="\n") as fh:
        fh.write("# Talento & Ganopolski 2021 (ESD 12, 1275-1293), OSF KB76G, Model/Solutions_Accepted/\n")
        fh.write("# low_sols1_final_final_info.mat, variable f: max summer insolation at 65 N (W/m2) built from\n")
        fh.write("# Laskar 2004. Entry i sits on Laskar year i - 999 kyr. Values printed as Python repr of the\n")
        fh.write("# stored float64 (shortest text that reads back to the same number). Columns: kyr, f.\n")
        for i, v in enumerate(f):
            fh.write(f"{FIRST_KYR + i} {v!r}\n")
    k, bl = krapp(src)
    with open(out / "krapp_orbit.csv", "w", newline="\n") as fh:
        fh.write("# Krapp et al. 2021 (Sci Data 8, 228), OSF 8N43X. stored_*: the orbit inputs held in his 41\n")
        fh.write("# coefficient files (all 41 identical, asserted): normalised with his training mean/std, then\n")
        fh.write("# centred on their 72-snapshot mean. bl91_*: his orbit table (code/inputs.tar.gz,\n")
        fh.write("# data/external/orbital_parameter_data.mat, Berger & Loutre 1991 via Huybers): e, w (deg),\n")
        fh.write("# obliquity (deg) at that time and one kyr older.\n")
        for key in ("obl", "esinpre", "ecospre"):
            fh.write(f"# norm,{key},{k[key + '_mean']!r},{k[key + '_std']!r}\n")
        fh.write("time_kyr,bl91_e,bl91_w_deg,bl91_obl_deg,older_e,older_w_deg,older_obl_deg,"
                 "stored_obl,stored_esinpre,stored_ecospre\n")
        for i, t in enumerate(k["time"]):
            assert t % 1000 == 0
            kyr = int(t // 1000)
            a, b = bl[kyr], bl[kyr - 1]
            row = [kyr, a[1], a[2], a[3], b[1], b[2], b[3], k["obl"][i], k["esinpre"][i], k["ecospre"][i]]
            fh.write(",".join(repr(float(x)) if j else str(x) for j, x in enumerate(row)) + "\n")
    print("checks written:", sorted(p.name for p in out.iterdir()))


def write_table(src: Path, out: Path):
    lines = laskar_lines(src)
    f = talento_f(src)
    body = bytearray()
    for i, k in enumerate(range(FIRST_KYR, LAST_KYR + 1)):
        _, e_s, obl_s, pib_s = lines[k].split()
        e, obl, pib = (Decimal(s.replace("D", "E")) for s in (e_s, obl_s, pib_s))
        ef, oblf, pibf = float(e), float(obl), float(pib)
        cols = [
            fixed(e), fixed(obl), fixed(pib),
            fixed(Decimal(math.degrees(oblf))),
            fixed(Decimal(ef * math.sin(pibf))),
            fixed(Decimal(ef * math.cos(pibf))),
            fixed(Decimal(f[i])),
        ]
        body += struct.pack("<7q", *cols)
    data = b"GLORBT01" + struct.pack("<qII", FIRST_KYR, ROWS, 7) + bytes(body)
    out.write_bytes(data)
    import hashlib
    print(out, len(data), "bytes, sha256", hashlib.sha256(data).hexdigest())


if __name__ == "__main__":
    mode, src, out = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
    {"checks": write_checks, "table": write_table}[mode](src, out)
