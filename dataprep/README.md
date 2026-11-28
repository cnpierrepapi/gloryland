# Data prep

Scripts that turn the downloaded sources (`GLORYLAND/sources`, listed in `sources/SOURCES.md`) into the
whole-number tables the engine carries. Python 3.12 with numpy, scipy and h5py. Floats live here only;
the engine never sees them. Run each with `python -I` (isolated mode).

| Script | Reads | Writes |
|---|---|---|
| `etopo_profiles.py <ETOPO 60" .nc> <out dir>` | ETOPO 2022 60" surface | per 0.5 deg cell: points above each sea level from -150 m to +20 m in 5 m steps; mean / min / max height |
| `build_map.py <sources dir> <out .bin>` | the table above + the ETOPO 15" strait windows | `engine/data/map_v1.bin` (its SHA-256 is pinned in `src/map.rs`) |
| `cru_climatology.py <CRU .gz> <out dir> <scratch dir>` | one CRU TS 4.04 variable | its 1961-1990 monthly and annual means on the 0.5 deg grid (for step 6) |

Rebuilding `map_v1.bin` from the same sources gives the same bytes; a different file fails the engine's
`the_map_file_is_the_pinned_one` test and the engine refuses to start on it.
