# Data prep

Scripts that turn the downloaded sources (`GLORYLAND/sources`, listed in `sources/SOURCES.md`) into the
whole-number tables the engine carries. Python 3.12 with numpy, scipy and h5py. Floats live here only;
the engine never sees them. Run each with `python -I` (isolated mode).

| Script | Reads | Writes |
|---|---|---|
| `etopo_profiles.py <ETOPO 60" .nc> <out dir>` | ETOPO 2022 60" surface | per 0.5 deg cell: points above each sea level from -150 m to +20 m in 5 m steps; mean / min / max height |
| `build_map.py <sources dir> <out .bin>` | the table above + the ETOPO 15" strait windows | `engine/data/map_v1.bin` (its SHA-256 is pinned in `src/map.rs`) |
| `cru_climatology.py <CRU .gz> <out dir> <scratch dir>` | one CRU TS 4.04 variable | its 1961-1990 monthly and annual means on the 0.5 deg grid (for step 6) |
| `build_orbit.py checks <sources dir> <out dir>` | Laskar La2004, Talento's accepted-solutions file, Krapp's coefficient files and BL91 orbit table | `engine/data/checks/` (`la2004_window.txt`, `talento_f.txt`, `krapp_orbit.csv`): what the orbit tests compare against |
| `build_orbit.py table <sources dir> <out .bin>` | Laskar La2004, Talento's f | `engine/data/orbit_v1.bin` (its SHA-256 is pinned in `src/orbit.rs`) |
| `build_glacial_checks.py <talento2021 dir> <out dir>` | Talento & Ganopolski's accepted-solutions file and `Paleodata/co2.mat` | `engine/data/checks/talento_params.txt`, `talento_runs.txt`, `talento_paleo.txt`: what the ice / CO2 / temperature tests compare against |
| `check_orbit_forcing.py <sources dir>` | Laskar La2004, Talento's f | prints how far f rebuilt from Laskar sits from their published f, at the table's alignment and shifted one kyr either way (a check; writes nothing) |

Rebuilding `map_v1.bin` from the same sources gives the same bytes; a different file fails the engine's
`the_map_file_is_the_pinned_one` test and the engine refuses to start on it. The same holds for
`orbit_v1.bin` (rebuilt twice on 28 Nov 2026: same bytes) and `the_orbit_file_is_the_pinned_one`.
