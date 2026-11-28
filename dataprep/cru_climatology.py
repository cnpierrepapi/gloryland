"""1961-1990 monthly + annual means of one CRU TS 4.04 variable, as Krapp's prepare_cru.sh does
(cdo ymonmean / timmean over selyear 1961/1990). Args: <gz file> <out dir> <scratch dir>."""
import gzip, os, shutil, sys, hashlib
import numpy as np
from scipy.io import netcdf_file
gz, outdir, scratch = sys.argv[1:4]
var = os.path.basename(gz).split(".")[4]
raw = os.path.join(scratch, f"cru_{var}.nc")
with gzip.open(gz, "rb") as src, open(raw, "wb") as dst:
    shutil.copyfileobj(src, dst, 1 << 24)
f = netcdf_file(raw, "r", mmap=True)
t = f.variables["time"][:].copy(); units = f.variables["time"].units.decode()
lat = f.variables["lat"][:].copy(); lon = f.variables["lon"][:].copy()
v = f.variables[var]; miss = float(getattr(v, "missing_value", getattr(v, "_FillValue", 9.96921e36)))
# time is "days since 1900-1-1"; months run Jan 1901 .. Dec 2019, one per step
assert units.startswith("days since 1900-1-1"), units
assert len(t) == 119 * 12, len(t)
i0 = (1961 - 1901) * 12; i1 = (1991 - 1901) * 12
block = np.array(v[i0:i1], dtype=np.float64)
del v
import gc; gc.collect()
f.close()
import warnings; warnings.filterwarnings('ignore', 'Mean of empty slice')
block[block >= miss * 0.9] = np.nan
monthly = np.stack([np.nanmean(block[m::12], axis=0) for m in range(12)])  # Jan..Dec
annual = np.nanmean(block, axis=0)
out = np.concatenate([annual[None], monthly]).astype(np.float32)  # index 0 = annual, 1..12 = Jan..Dec
os.makedirs(outdir, exist_ok=True)
p = os.path.join(outdir, f"cru_ts404_{var}_1961-1990_ann_jan-dec.npy")
np.save(p, out)
np.save(os.path.join(outdir, "cru_lat.npy"), lat); np.save(os.path.join(outdir, "cru_lon.npy"), lon)
os.remove(raw)
land = np.isfinite(out[0])
print(f"{var}: grid {out.shape}, lat {lat[0]}..{lat[-1]}, lon {lon[0]}..{lon[-1]}, land cells {int(land.sum())}, "
      f"annual {np.nanmin(out[0]):.2f}..{np.nanmax(out[0]):.2f}, global land mean {np.nanmean(out[0]):.3f}, "
      f"sha256 {hashlib.sha256(open(p, 'rb').read()).hexdigest()[:16]}")
