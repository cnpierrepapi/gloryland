"""Per-0.5-deg-cell elevation profile from ETOPO 2022 60" surface. Args: <nc file> <out dir>.
Output: counts[r, c, k] = number of the cell's 900 points with z > level_k, level_k = -150 + 5k m (k = 0..34);
mean/min/max elevation per cell (int16 m). Rows south to north, columns from -180 east (the CRU grid order)."""
import sys, os, hashlib
import numpy as np
src, outdir = sys.argv[1:3]
try:
    import h5py
    f = h5py.File(src, "r"); z = f["z"]; lat = f["lat"][:]; lon = f["lon"][:]
except OSError:
    from scipy.io import netcdf_file
    f = netcdf_file(src, "r", mmap=True); z = f.variables["z"]; lat = f.variables["lat"][:]; lon = f.variables["lon"][:]
assert z.shape == (10800, 21600), z.shape
assert abs(lat[0] + 89.99166) < 1e-3 and abs(lon[0] + 179.99166) < 1e-3, (lat[0], lon[0])
levels = np.arange(-150, 21, 5)
counts = np.zeros((360, 720, len(levels)), np.uint16)
zmean = np.zeros((360, 720), np.int16); zmin = np.zeros_like(zmean); zmax = np.zeros_like(zmean)
for r in range(360):
    band = np.asarray(z[30 * r:30 * r + 30, :], dtype=np.float32)          # 30 x 21600
    cells = band.reshape(30, 720, 30).transpose(1, 0, 2).reshape(720, 900)  # 720 cells x 900 points
    assert np.isfinite(cells).all()
    counts[r] = (cells[:, :, None] > levels[None, None, :]).sum(axis=1)
    zmean[r] = np.round(cells.mean(axis=1)); zmin[r] = np.floor(cells.min(axis=1)); zmax[r] = np.ceil(cells.max(axis=1))
os.makedirs(outdir, exist_ok=True)
np.save(os.path.join(outdir, "cell_counts_above_m150_to_p20_step5.npy"), counts)
np.save(os.path.join(outdir, "cell_mean_min_max_m.npy"), np.stack([zmean, zmin, zmax]))
w = np.cos(np.radians(np.arange(-89.75, 90, 0.5)))[:, None]
for lv in (0, -45, -40, -130):
    k = int((lv + 150) // 5); share = counts[:, :, k] / 900.0
    print(f"sea level {lv:+5d} m: land share of Earth {float((share * w).sum() / (w.sum() * 720)):.4f}, cells with any land {int((counts[:, :, k] > 0).sum())}")
for name in ("cell_counts_above_m150_to_p20_step5.npy", "cell_mean_min_max_m.npy"):
    p = os.path.join(outdir, name); print(name, os.path.getsize(p), hashlib.sha256(open(p, "rb").read()).hexdigest()[:16])
