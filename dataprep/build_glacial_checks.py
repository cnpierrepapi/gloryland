"""Check files for the ice / CO2 / temperature law (PLAN 6b): Talento & Ganopolski 2021, OSF KB76G.

  python -I build_glacial_checks.py <talento2021 dir> <out dir>

Reads Model/Solutions_Accepted/low_sols1_final_final_info.mat and Paleodata/co2.mat. Writes to <out dir>:
  talento_params.txt  the parameter sets of accepted solutions 10 (Table 2's Best Solution), 21 and 27 (0-based
                      indices into x_low): b1..b6, c1..c4, d1, as fixed point at 1e12 (half to even of the
                      exact stored double) and, for people, the double as printed by Python
  talento_runs.txt    their stored natural runs (E = 0: vv4_low_0, co24_low_0, dt4_low_0) for those three, one
                      row per kyr from -999 to +1,000
  talento_paleo.txt   the ice volume record (vv, Spratt & Lisiecki 2016 normalised so 1 = -130 m) and CO2 record
                      (Luthi et al. 2008) their calibration used, paired as their code pairs them: row j with the
                      run's kyr -800 + j (MATLAB vv4(200:999))
"""
import sys
from decimal import ROUND_HALF_EVEN, Decimal
from pathlib import Path

import numpy as np
import scipy.io as sio

INDICES = (10, 21, 27)
NAMES = ("b1", "b2", "b3", "b4", "b5", "b6", "c1", "c2", "c3", "c4", "d1")


def fixed(x: float) -> int:
    return int((Decimal(x) * Decimal(10) ** 12).to_integral_value(rounding=ROUND_HALF_EVEN))


def main(src: Path, out: Path):
    out.mkdir(parents=True, exist_ok=True)
    m = sio.loadmat(src / "Model/Solutions_Accepted/low_sols1_final_final_info.mat")
    x = np.asarray(m["x_low"], dtype=np.float64)
    assert x.shape == (29, 11) and np.array_equal(x, np.asarray(m["x"], dtype=np.float64))
    head = ("# Talento & Ganopolski 2021 (ESD 12, 1275-1293), OSF KB76G, Model/Solutions_Accepted/\n"
            "# low_sols1_final_final_info.mat. Indices are 0-based rows of x_low (index 10 = MATLAB row 11 = Table 2's\n"
            "# Best Solution, the highest ice correlation of the 29 accepted sets).\n")
    with open(out / "talento_params.txt", "w", newline="\n") as fh:
        fh.write(head)
        fh.write("# Columns: index, name, fixed point at 1e12 (half to even of the exact double), the double.\n")
        for i in INDICES:
            for name, val in zip(NAMES, x[i]):
                fh.write(f"{i} {name} {fixed(float(val))} {float(val)!r}\n")
    runs = {k: np.asarray(m[k], dtype=np.float64) for k in ("vv4_low_0", "co24_low_0", "dt4_low_0")}
    assert all(a.shape == (29, 2000) for a in runs.values())
    with open(out / "talento_runs.txt", "w", newline="\n") as fh:
        fh.write(head)
        fh.write("# Their natural runs (E = 0): vv4_low_0, co24_low_0, dt4_low_0, Python repr of the stored doubles.\n")
        fh.write("# Columns: kyr, then v co2 T for index " + ", then ".join(str(i) for i in INDICES) + ".\n")
        for j in range(2000):
            cells = [str(j - 999)]
            for i in INDICES:
                cells += [repr(float(runs[k][i, j])) for k in ("vv4_low_0", "co24_low_0", "dt4_low_0")]
            fh.write(" ".join(cells) + "\n")
    vv = np.asarray(m["vv"], dtype=np.float64).ravel()
    co2 = np.asarray(sio.loadmat(src / "Paleodata/co2.mat")["co2"], dtype=np.float64).ravel()
    assert vv.shape == (800,) and co2.shape == (800,)
    with open(out / "talento_paleo.txt", "w", newline="\n") as fh:
        fh.write("# Talento & Ganopolski 2021 calibration records: vv (accepted-solutions file; Spratt & Lisiecki 2016\n")
        fh.write("# sea level normalised, 1 = -130 m) and co2 (Paleodata/co2.mat; Luthi et al. 2008), as their\n")
        fh.write("# corr_model4.m pairs them with the run: row j <-> run kyr -800 + j. Columns: run kyr, vv, co2.\n")
        for j in range(800):
            fh.write(f"{j - 800} {float(vv[j])!r} {float(co2[j])!r}\n")
    print("checks written:", sorted(p.name for p in out.iterdir() if p.name.startswith("talento_")))


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
