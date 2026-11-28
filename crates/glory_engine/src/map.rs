//! The map (PLAN step 4): the 0.5 degree grid every nature dataset uses, each cell's land share at any
//! sea level, and the straits. Built from `sources/` by `dataprep/build_map.py` into `data/map_v1.bin`,
//! which is compiled in and checked against its pinned SHA-256 before first use.
//!
//! Public rules (PLAN step 4):
//! - A cell is walkable when at least half of its 900 one-minute points are above the sea.
//! - A strait's crossing is dry when the sea is below its sill. While dry, its bridge cells are walkable
//!   whatever their share; while wet, the steps the data marks as crossing the water are closed.
//! - A step between two neighbouring cells is passable when both are walkable and no wet strait cuts it.

use glory_math::ONE;
use std::sync::OnceLock;

pub const ROWS: u32 = 360;
pub const COLS: u32 = 720;
pub const CELLS: u32 = ROWS * COLS;
/// One-minute ETOPO points per cell (30 x 30).
pub const POINTS: i128 = 900;
/// The table's sea levels: -150 m to +20 m in 5 m steps.
const LEVEL0_M: i128 = -150;
const STEP_M: i128 = 5;
const LEVELS: usize = 35;

/// Start sea level: the Spratt & Lisiecki 2016 short stack at 300 ka, -42.88 m (sources/START_STATE.md).
/// Step 6's ice law takes over from the start; this is the value the start state is checked against.
pub const START_SEA_LEVEL: i128 = -42_880_000_000_000;

/// SHA-256 of `data/map_v1.bin`, built 28 Nov 2026 (session 3) from ETOPO 2022 (see sources/SOURCES.md).
pub const MAP_FILE_SHA256: &str =
    "3cbe6b1c18ff18714c9f6bc3d3d9c0888b1db46d33bb3154453404b591882209";

static MAP_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/map_v1.bin"
));
static MAP: OnceLock<Map> = OnceLock::new();

/// The raw map file, exactly as compiled in.
pub fn map_bytes() -> &'static [u8] {
    MAP_BYTES
}

/// The map, parsed once. Panics if the file is not the pinned one: no world may run on another map.
pub fn map() -> &'static Map {
    MAP.get_or_init(|| {
        let got: String = glory_math::sha256(MAP_BYTES)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            got, MAP_FILE_SHA256,
            "data/map_v1.bin is not the pinned map"
        );
        Map::parse(MAP_BYTES).expect("the pinned map parses")
    })
}

pub fn cell(row: u32, col: u32) -> u32 {
    assert!(
        row < ROWS && col < COLS,
        "cell ({row}, {col}) is off the grid"
    );
    row * COLS + col
}

pub fn row_col(c: u32) -> (u32, u32) {
    assert!(c < CELLS, "cell {c} is off the grid");
    (c / COLS, c % COLS)
}

/// The cell holding a point given in millionths of a degree (north and east positive). Latitude is
/// clamped to the grid; longitude wraps, so +180 and -180 are the same meridian.
pub fn cell_at(lat_micro: i64, lon_micro: i64) -> u32 {
    const HALF_DEGREE: i64 = 500_000;
    let row = (lat_micro + 90_000_000)
        .div_euclid(HALF_DEGREE)
        .clamp(0, i64::from(ROWS) - 1);
    let col = (lon_micro + 180_000_000)
        .div_euclid(HALF_DEGREE)
        .rem_euclid(i64::from(COLS));
    cell(
        u32::try_from(row).expect("clamped"),
        u32::try_from(col).expect("wrapped"),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strait {
    pub name: String,
    /// Sea level (fixed-point metres) below which the crossing is dry.
    pub sill: i128,
    /// The cells of the land bridge, in order from one side to the other (each a neighbour of the last).
    pub bridge: Vec<u32>,
    /// Steps between neighbouring cells that the water closes while the crossing is wet, (low, high) ids.
    pub cuts: Vec<(u32, u32)>,
}

impl Strait {
    pub fn dry(&self, sea_level: i128) -> bool {
        sea_level < self.sill
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    north_south_m: u32,
    east_west_m: Vec<u32>,
    diagonal_m: Vec<u32>,
    class: Vec<u8>,
    /// Index into `mixed` for each cell of class 2, `u32::MAX` otherwise.
    mixed_index: Vec<u32>,
    /// 35 counts per mixed cell: points above each table level.
    mixed: Vec<u16>,
    straits: Vec<Strait>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadMap;

struct Bytes<'a> {
    b: &'a [u8],
    at: usize,
}

impl Bytes<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], BadMap> {
        let end = self.at.checked_add(n).ok_or(BadMap)?;
        let s = self.b.get(self.at..end).ok_or(BadMap)?;
        self.at = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, BadMap> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, BadMap> {
        Ok(u16::from_le_bytes(
            self.take(2)?.try_into().map_err(|_| BadMap)?,
        ))
    }
    fn i16(&mut self) -> Result<i16, BadMap> {
        Ok(i16::from_le_bytes(
            self.take(2)?.try_into().map_err(|_| BadMap)?,
        ))
    }
    fn u32(&mut self) -> Result<u32, BadMap> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| BadMap)?,
        ))
    }
    fn i32(&mut self) -> Result<i32, BadMap> {
        Ok(i32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| BadMap)?,
        ))
    }
}

fn to_usize(n: u32) -> Result<usize, BadMap> {
    usize::try_from(n).map_err(|_| BadMap)
}

impl Map {
    /// Reads the layout written by `dataprep/build_map.py`; refuses anything else.
    pub fn parse(b: &[u8]) -> Result<Map, BadMap> {
        let mut r = Bytes { b, at: 0 };
        if r.take(4)? != b"GLMP" || r.u16()? != 1 {
            return Err(BadMap);
        }
        let header = (r.u16()?, r.u16()?, r.i16()?, r.u16()?, r.u16()?, r.u16()?);
        if header != (360, 720, -150, 5, 35, 900) {
            return Err(BadMap);
        }
        let north_south_m = r.u32()?;
        let mut east_west_m = Vec::with_capacity(360);
        for _ in 0..ROWS {
            east_west_m.push(r.u32()?);
        }
        let mut diagonal_m = Vec::with_capacity(359);
        for _ in 0..ROWS - 1 {
            diagonal_m.push(r.u32()?);
        }
        let cells = to_usize(CELLS)?;
        let class = r.take(cells)?.to_vec();
        let n_mixed = r.u32()?;
        let mut mixed_index = vec![u32::MAX; cells];
        let mut next = 0u32;
        for (slot, &k) in mixed_index.iter_mut().zip(&class) {
            match k {
                0 | 1 => {}
                2 => {
                    *slot = next;
                    next += 1;
                }
                _ => return Err(BadMap),
            }
        }
        if next != n_mixed {
            return Err(BadMap);
        }
        let total = to_usize(n_mixed)?.checked_mul(LEVELS).ok_or(BadMap)?;
        let mut mixed = Vec::with_capacity(total);
        for _ in 0..total {
            mixed.push(r.u16()?);
        }
        let mut straits = Vec::new();
        for _ in 0..r.u16()? {
            let len = usize::from(r.u8()?);
            let name = String::from_utf8(r.take(len)?.to_vec()).map_err(|_| BadMap)?;
            let sill = i128::from(r.i32()?) * ONE / 100;
            let mut bridge = Vec::new();
            for _ in 0..r.u16()? {
                bridge.push(r.u32()?);
            }
            let mut cuts = Vec::new();
            for _ in 0..r.u32()? {
                cuts.push((r.u32()?, r.u32()?));
            }
            if !cuts.windows(2).all(|w| w[0] < w[1]) || bridge.iter().any(|&c| c >= CELLS) {
                return Err(BadMap);
            }
            straits.push(Strait {
                name,
                sill,
                bridge,
                cuts,
            });
        }
        if r.at != b.len() {
            return Err(BadMap);
        }
        Ok(Map {
            north_south_m,
            east_west_m,
            diagonal_m,
            class,
            mixed_index,
            mixed,
            straits,
        })
    }

    /// Width of one cell east to west on `row`, in metres (shrinks towards the poles).
    pub fn east_west_metres(&self, row: u32) -> u32 {
        self.east_west_m[usize::try_from(row).expect("small")]
    }

    /// Height of every cell north to south, in metres.
    pub fn north_south_metres(&self) -> u32 {
        self.north_south_m
    }

    /// The cell's land area in whole square metres at `sea_level`: its width x height x the share of its
    /// 900 points above the sea (rounded down).
    pub fn land_m2(&self, c: u32, sea_level: i128) -> i128 {
        let (row, _) = row_col(c);
        let full = i128::from(self.east_west_metres(row)) * i128::from(self.north_south_m);
        full * self.land_points(c, sea_level) / (POINTS * ONE)
    }

    /// The cell's neighbours with the distance to each centre in whole metres, in (distance, id) order.
    /// Eight away from the poles, five on the first and last rows; columns wrap round the world.
    pub fn neighbours(&self, c: u32) -> Vec<(u32, u32)> {
        let (r, col) = row_col(c);
        let mut out = Vec::with_capacity(8);
        for dr in [-1i64, 0, 1] {
            let nr = i64::from(r) + dr;
            if !(0..i64::from(ROWS)).contains(&nr) {
                continue;
            }
            let nr = u32::try_from(nr).expect("on the grid");
            for dc in [-1i64, 0, 1] {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let ncol = u32::try_from((i64::from(col) + dc).rem_euclid(i64::from(COLS)))
                    .expect("wrapped");
                let d = match (dr, dc) {
                    (0, _) => self.east_west_m[usize::try_from(r).expect("small")],
                    (_, 0) => self.north_south_m,
                    _ => self.diagonal_m[usize::try_from(r.min(nr)).expect("small")],
                };
                out.push((cell(nr, ncol), d));
            }
        }
        out.sort_unstable_by_key(|&(n, d)| (d, n));
        out
    }

    /// How many of the cell's 900 points are above `sea_level` (fixed-point metres), as fixed point,
    /// straight-line between the table's 5 m levels and held flat outside -150..+20 m.
    pub fn land_points(&self, c: u32, sea_level: i128) -> i128 {
        let i = usize::try_from(c).expect("small");
        match self.class[i] {
            0 => 0,
            1 => POINTS * ONE,
            _ => {
                let base = usize::try_from(self.mixed_index[i]).expect("small") * LEVELS;
                let row = &self.mixed[base..base + LEVELS];
                let at = |k: usize| i128::from(row[k]);
                let off = sea_level - LEVEL0_M * ONE;
                if off <= 0 {
                    return at(0) * ONE;
                }
                let step = STEP_M * ONE;
                let k = usize::try_from(off / step).unwrap_or(usize::MAX);
                if k >= LEVELS - 1 {
                    return at(LEVELS - 1) * ONE;
                }
                let rem = off % step;
                at(k) * ONE - (at(k) - at(k + 1)) * rem / STEP_M
            }
        }
    }

    /// Land at least half the cell, or a bridge cell of a strait whose crossing is dry.
    pub fn walkable(&self, c: u32, sea_level: i128) -> bool {
        2 * self.land_points(c, sea_level) >= POINTS * ONE
            || self
                .straits
                .iter()
                .any(|s| s.dry(sea_level) && s.bridge.contains(&c))
    }

    /// A step from `a` to its neighbour `b`: both walkable and not cut by a wet strait.
    pub fn passable(&self, a: u32, b: u32, sea_level: i128) -> bool {
        let key = (a.min(b), a.max(b));
        self.walkable(a, sea_level)
            && self.walkable(b, sea_level)
            && !self
                .straits
                .iter()
                .any(|s| !s.dry(sea_level) && s.cuts.binary_search(&key).is_ok())
    }

    pub fn straits(&self) -> &[Strait] {
        &self.straits
    }

    pub fn strait(&self, name: &str) -> Option<&Strait> {
        self.straits.iter().find(|s| s.name == name)
    }

    /// Can a walker get from `a` to `b` over land at this sea level? (Breadth-first, fixed order.)
    pub fn connected(&self, a: u32, b: u32, sea_level: i128) -> bool {
        if !self.walkable(a, sea_level) || !self.walkable(b, sea_level) {
            return false;
        }
        let mut seen = vec![false; usize::try_from(CELLS).expect("small")];
        let mut queue = std::collections::VecDeque::from([a]);
        seen[usize::try_from(a).expect("small")] = true;
        while let Some(c) = queue.pop_front() {
            if c == b {
                return true;
            }
            for (n, _) in self.neighbours(c) {
                let ni = usize::try_from(n).expect("small");
                if !seen[ni] && self.passable(c, n, sea_level) {
                    seen[ni] = true;
                    queue.push_back(n);
                }
            }
        }
        false
    }
}
