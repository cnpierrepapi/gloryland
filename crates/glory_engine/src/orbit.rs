//! The orbit table (PLAN 6a): Earth's orbit from Laskar et al. 2004 and Talento & Ganopolski's summer
//! sunlight forcing f, one row per thousand years from -999 to +1,000 kyr. Built from `sources/` by
//! `dataprep/build_orbit.py` into `data/orbit_v1.bin`, compiled in and checked against its pinned SHA-256
//! before first use. Pure astronomy: no history goes in, so the world may read it at any year.
//!
//! Public rules (PLAN 6a, his yes 28 Nov 2026, session 4):
//! - Calendar: the world's year is Laskar's year (years from J2000; the 50 years between J2000 and the
//!   1950 "before present" zero are below the table's step and ignored). `START_YEAR` (-300,000) is row -300.
//! - Range: -999,000 to +1,000,000. A year outside it is refused, never clamped.
//! - Between two rows every value moves in a straight line per year: a + (b - a) x k / 1,000, rounded
//!   toward zero, where k is the years past the older row.
//! - Krapp's climate inputs use w = Laskar's pibar as given, obliquity in degrees (the convention that
//!   reproduces his own stored inputs from his BL91 table).
//! - f is Talento & Ganopolski's published series, copied, not recomputed (PLAN decision D2).
//!
//! Every value is fixed point at 10^12 (`glory_math::ONE`).

use std::sync::OnceLock;

/// First and last rows, in thousands of years from J2000.
pub const FIRST_KYR: i64 = -999;
pub const LAST_KYR: i64 = 1_000;
pub const ROWS: usize = 2_000;
pub const YEARS_PER_ROW: i64 = 1_000;

/// Columns stored per row (see `OrbitRow`, in that order after `kyr`).
const COLUMNS: u32 = 7;
const MAGIC: &[u8; 8] = b"GLORBT01";

/// SHA-256 of `data/orbit_v1.bin`, built 28 Nov 2026 (session 4) from Laskar La2004 and Talento &
/// Ganopolski's accepted-solutions file (see sources/SOURCES.md). Rebuilding gives the same bytes.
pub const ORBIT_FILE_SHA256: &str =
    "c8494162d43bc481ddd3dbacbb48a7e54974415c0157657d9f1e9912228ff314";

static ORBIT_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/orbit_v1.bin"
));
static ORBIT: OnceLock<Orbit> = OnceLock::new();

/// One row of the table, exactly as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrbitRow {
    pub kyr: i64,
    /// Laskar's columns, exact to the 12th decimal.
    pub eccentricity: i128,
    pub obliquity_rad: i128,
    pub pibar_rad: i128,
    /// Krapp's climate inputs.
    pub obliquity_deg: i128,
    pub e_sin_w: i128,
    pub e_cos_w: i128,
    /// Talento & Ganopolski's f (W/m2).
    pub forcing: i128,
}

/// The values at any year. The angles in radians are left out: pibar wraps at a full turn, so a straight
/// line between two rows means nothing for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrbitAt {
    pub eccentricity: i128,
    pub obliquity_deg: i128,
    pub e_sin_w: i128,
    pub e_cos_w: i128,
    pub forcing: i128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrbitError {
    /// The bytes are not the pinned file.
    WrongFile,
    /// The bytes do not have the table's layout.
    BadLayout,
    /// The year or row is outside -999..+1,000 kyr.
    OutOfRange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Orbit {
    rows: Vec<OrbitRow>,
}

/// The raw table file, exactly as compiled in.
pub fn orbit_bytes() -> &'static [u8] {
    ORBIT_BYTES
}

/// The table, parsed once. Panics if the file is not the pinned one: no world may run on another orbit.
pub fn orbit() -> &'static Orbit {
    ORBIT.get_or_init(|| {
        pinned(ORBIT_BYTES).expect("data/orbit_v1.bin is the pinned orbit table and parses")
    })
}

/// Checks the SHA-256 against the pinned one, then the layout.
pub fn pinned(bytes: &[u8]) -> Result<Orbit, OrbitError> {
    let got: String = glory_math::sha256(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got != ORBIT_FILE_SHA256 {
        return Err(OrbitError::WrongFile);
    }
    Orbit::parse(bytes)
}

fn i64_at(b: &[u8], at: usize) -> Result<i64, OrbitError> {
    let s = b.get(at..at + 8).ok_or(OrbitError::BadLayout)?;
    Ok(i64::from_le_bytes(
        s.try_into().map_err(|_| OrbitError::BadLayout)?,
    ))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, OrbitError> {
    let s = b.get(at..at + 4).ok_or(OrbitError::BadLayout)?;
    Ok(u32::from_le_bytes(
        s.try_into().map_err(|_| OrbitError::BadLayout)?,
    ))
}

/// Header: magic (8), first kyr (8), rows (4), columns (4).
const HEADER: usize = 24;
const ROW_BYTES: usize = 7 * 8;

impl Orbit {
    /// Reads the layout written by `dataprep/build_orbit.py` (no SHA check); refuses anything else.
    pub fn parse(b: &[u8]) -> Result<Orbit, OrbitError> {
        if b.len() != HEADER + ROWS * ROW_BYTES || b.get(..8) != Some(MAGIC.as_slice()) {
            return Err(OrbitError::BadLayout);
        }
        if i64_at(b, 8)? != FIRST_KYR
            || usize::try_from(u32_at(b, 16)?) != Ok(ROWS)
            || u32_at(b, 20)? != COLUMNS
        {
            return Err(OrbitError::BadLayout);
        }
        let mut rows = Vec::with_capacity(ROWS);
        for (i, kyr) in (FIRST_KYR..=LAST_KYR).enumerate() {
            let at = HEADER + i * ROW_BYTES;
            let c =
                |j: usize| -> Result<i128, OrbitError> { Ok(i128::from(i64_at(b, at + 8 * j)?)) };
            rows.push(OrbitRow {
                kyr,
                eccentricity: c(0)?,
                obliquity_rad: c(1)?,
                pibar_rad: c(2)?,
                obliquity_deg: c(3)?,
                e_sin_w: c(4)?,
                e_cos_w: c(5)?,
                forcing: c(6)?,
            });
        }
        Ok(Orbit { rows })
    }

    pub fn rows(&self) -> &[OrbitRow] {
        &self.rows
    }

    pub fn row(&self, kyr: i64) -> Result<OrbitRow, OrbitError> {
        if !(FIRST_KYR..=LAST_KYR).contains(&kyr) {
            return Err(OrbitError::OutOfRange);
        }
        let i = usize::try_from(kyr - FIRST_KYR).map_err(|_| OrbitError::OutOfRange)?;
        self.rows.get(i).copied().ok_or(OrbitError::OutOfRange)
    }

    /// The values at a year on the world's calendar.
    pub fn at(&self, year: i64) -> Result<OrbitAt, OrbitError> {
        if !(FIRST_KYR * YEARS_PER_ROW..=LAST_KYR * YEARS_PER_ROW).contains(&year) {
            return Err(OrbitError::OutOfRange);
        }
        let lo = self.row(year.div_euclid(YEARS_PER_ROW))?;
        let k = i128::from(year.rem_euclid(YEARS_PER_ROW));
        if k == 0 {
            return Ok(OrbitAt {
                eccentricity: lo.eccentricity,
                obliquity_deg: lo.obliquity_deg,
                e_sin_w: lo.e_sin_w,
                e_cos_w: lo.e_cos_w,
                forcing: lo.forcing,
            });
        }
        let hi = self.row(lo.kyr + 1)?;
        // Stored values fit in an i64, so (b - a) x k never comes near the i128 limit.
        let line = |a: i128, b: i128| {
            a + glory_math::mul_div(b - a, k, i128::from(YEARS_PER_ROW))
                .expect("two i64 values and k < 1,000 cannot overflow")
        };
        Ok(OrbitAt {
            eccentricity: line(lo.eccentricity, hi.eccentricity),
            obliquity_deg: line(lo.obliquity_deg, hi.obliquity_deg),
            e_sin_w: line(lo.e_sin_w, hi.e_sin_w),
            e_cos_w: line(lo.e_cos_w, hi.e_cos_w),
            forcing: line(lo.forcing, hi.forcing),
        })
    }

    /// Mean of f over all 2,000 rows (sum / 2,000, toward zero): Talento & Ganopolski's f-bar, used by 6b.
    pub fn forcing_mean(&self) -> i128 {
        let sum: i128 = self.rows.iter().map(|r| r.forcing).sum();
        sum / i128::from(u16::try_from(ROWS).expect("2,000 fits"))
    }
}
