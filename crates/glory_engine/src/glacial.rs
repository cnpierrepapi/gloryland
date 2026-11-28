//! Ice volume, CO2 and global temperature (PLAN 6b): Talento & Ganopolski 2021 (ESD 12, 1275-1293), the Best
//! Solution of their 29 accepted parameter sets (index 10, 0-based, of `x_low` in their accepted-solutions file;
//! Table 2). Their model as their code `ts_model4.m` runs it, which reproduces all 29 of their stored runs; where
//! the paper's text differs (the memory integral, the mid-Brunhes date) the code is followed.
//!
//! Public rules (PLAN 6b, his yes 28 Nov 2026, session 4). One step per thousand years; at step K, in this order:
//! 1. T(K) = d1 v(K-1) + d2 ln(CO2(K-1) / 278), with d2 = (-5 - d1) / (-0.36).
//! 2. CO2(K) = max(c1 T(K) + c2 v(K-1) + c3 min(v(K-1) - v(K-2), 0) + c4, 150 ppm).
//! 3. M = the trapezoid sum over the 30 values v(K-30)..v(K-1), divided by 30.
//!    delta = 1 if v(K-1) < v(K-2), else 0.
//!    v(K) = max((b1 v + b2 v^1.5 + b3 (f(K-1) - mean f) + b4 ln CO2(K-1)) / (1 + b5 delta M) + b6 + v, floor)
//!    with v = v(K-1), f from the orbit table (its mean over all 2,000 rows), floor 0.05 for K < -410 kyr (their
//!    code; the paper says -400) and 0 from -410 on.
//! - Spin-up as theirs: v 0.05, CO2 300 ppm, T 0 for -999..-970 kyr; the law runs from -969 kyr. The world's start
//!   state at -300 kyr is what this run gives there.
//! - Whole numbers at 10^12: v^1.5 = v x floor sqrt(v); ln from `glory_math`; products and quotients toward zero.
//! - Between two steps every value moves in a straight line per year, toward zero (the orbit table's rule).
//! - Range -999..+1,000 kyr (the orbit table's). No fossil-fuel CO2 term: that belongs to a later era.
//! - Wired into `World` in the step 5 rebuild (his call, 28 Nov 2026), not before.

use crate::orbit::{Orbit, orbit};
use glory_math::{MathError, ONE, div, isqrt, ln, mul, mul_div};

pub const FIRST_KYR: i64 = -999;
pub const LAST_KYR: i64 = 1_000;
/// The first step the law computes; -999..-970 hold the spin-up's constant start.
pub const LAW_FROM_KYR: i64 = -969;
/// Before this step v never drops below 0.05 (mid-Brunhes rule, as their code dates it).
pub const MBT_KYR: i64 = -410;
pub const MEMORY_POINTS: usize = 30;

const YEARS_PER_STEP: i64 = 1_000;
/// 0.05: the spin-up's ice volume and the pre-mid-Brunhes floor.
const V_START: i128 = 50_000_000_000;
const CO2_START: i128 = 300 * ONE;
const CO2_FLOOR: i128 = 150 * ONE;
/// Their present-day CO2 (c4 and the temperature law's reference).
const CO2_REFERENCE: i128 = 278 * ONE;
/// ln(CO2 at the Last Glacial Maximum / present) as their code fixes it: -0.36.
const K_LGM_PRESENT: i128 = -360_000_000_000;
/// Their LGM cooling (Eq. 10): -5 C.
const T_LGM: i128 = -5 * ONE;
/// The spin-up's last constant step.
const INITIAL_KYR: i64 = LAW_FROM_KYR - 1;

/// b1..b6, c1..c4, d1, fixed point at 10^12.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlacialParams {
    pub b: [i128; 6],
    pub c: [i128; 4],
    pub d1: i128,
}

impl GlacialParams {
    /// d2 = (-5 - d1) / (-0.36), toward zero (their LGM and present-day constraints, Eqs. 10 and 14).
    pub fn d2(&self) -> i128 {
        mul_div(T_LGM - self.d1, ONE, K_LGM_PRESENT)
            .expect("-0.36 is not zero and any i64-sized d1 is far inside the limit")
    }
}

/// Table 2's Best Solution, as stored in their file (each double rounded half to even at 10^12;
/// `data/checks/talento_params.txt` holds the doubles).
pub fn best() -> GlacialParams {
    GlacialParams {
        b: [
            219_588_755_902,
            -287_389_606_211,
            -800_000_000,
            -95_250_532_006,
            -184_140_950_166,
            526_036_351_612,
        ],
        c: [
            17_282_415_791_638,
            -31_953_545_105_348,
            -119_999_767_034_297,
            278_000_000_000_000,
        ],
        d1: -3_000_000_000_000,
    }
}

/// One step: ice volume v (1 = Last Glacial Maximum, 0 = today), CO2 (ppm), global temperature anomaly T (C).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlacialStep {
    pub kyr: i64,
    pub v: i128,
    pub co2: i128,
    pub t: i128,
}

/// The values at any year (between two steps).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlacialAt {
    pub v: i128,
    pub co2: i128,
    pub t: i128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlacialError {
    /// A step or year outside -999..+1,000 kyr, or a list of steps that does not start at -999.
    OutOfRange,
    /// The maths went out of range (never expected inside the accepted parameter sets).
    Math,
}

impl From<MathError> for GlacialError {
    fn from(_: MathError) -> Self {
        GlacialError::Math
    }
}

impl From<crate::orbit::OrbitError> for GlacialError {
    fn from(_: crate::orbit::OrbitError) -> Self {
        GlacialError::OutOfRange
    }
}

/// Everything the next step needs: the last 30 values of v, and the newest CO2 and T.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlacialState {
    kyr: i64,
    /// v at kyr - 29 ..= kyr, oldest first.
    v: [i128; MEMORY_POINTS],
    co2: i128,
    t: i128,
}

/// v^1.5 as v x floor sqrt(v), for v >= 0.
fn v_three_halves(v: i128) -> Result<i128, GlacialError> {
    let wide = u128::try_from(v).map_err(|_| GlacialError::Math)?;
    let root = isqrt(
        wide.checked_mul(ONE.unsigned_abs())
            .ok_or(GlacialError::Math)?,
    );
    let root = i128::try_from(root).map_err(|_| GlacialError::Math)?;
    Ok(mul(v, root)?)
}

impl GlacialState {
    /// The spin-up's constant start, at -970 kyr (the last of the constant steps).
    pub fn initial() -> GlacialState {
        GlacialState {
            kyr: INITIAL_KYR,
            v: [V_START; MEMORY_POINTS],
            co2: CO2_START,
            t: 0,
        }
    }

    /// The newest step.
    pub fn now(&self) -> GlacialStep {
        GlacialStep {
            kyr: self.kyr,
            v: self.v[MEMORY_POINTS - 1],
            co2: self.co2,
            t: self.t,
        }
    }

    /// Computes the next step (one thousand years on).
    pub fn step(&mut self, p: &GlacialParams, orbit: &Orbit) -> Result<(), GlacialError> {
        if self.kyr >= LAST_KYR {
            return Err(GlacialError::OutOfRange);
        }
        let next = self.kyr + 1;
        let v1 = self.v[MEMORY_POINTS - 1];
        let v2 = self.v[MEMORY_POINTS - 2];
        let dv = v1 - v2;
        let ln_co2 = ln(self.co2)?;

        // 1. Temperature from the last ice volume and CO2.
        let t = mul(p.d1, v1)? + mul(p.d2(), ln(div(self.co2, CO2_REFERENCE)?)?)?;

        // 2. CO2 from that temperature, the last ice volume and how fast the ice was going.
        let co2 =
            (mul(p.c[0], t)? + mul(p.c[1], v1)? + mul(p.c[2], dv.min(0))? + p.c[3]).max(CO2_FLOOR);

        // 3. Ice volume. Memory: trapezoid over the 30 values held, divided by 30.
        let sum: i128 = self.v.iter().sum();
        let memory = (2 * sum - self.v[0] - v1) / 60;
        let falling = dv < 0;
        let orbit_row = orbit.row(self.kyr)?;
        let forcing = orbit_row.forcing - orbit.forcing_mean();
        let top = mul(p.b[0], v1)?
            + mul(p.b[1], v_three_halves(v1)?)?
            + mul(p.b[2], forcing)?
            + mul(p.b[3], ln_co2)?;
        let bottom = ONE + if falling { mul(p.b[4], memory)? } else { 0 };
        let floor = if next < MBT_KYR { V_START } else { 0 };
        let v = (div(top, bottom)? + p.b[5] + v1).max(floor);

        self.v.rotate_left(1);
        self.v[MEMORY_POINTS - 1] = v;
        self.kyr = next;
        self.co2 = co2;
        self.t = t;
        Ok(())
    }
}

/// Every step from -999 kyr to `to_kyr`, laid out as their 2,000-step arrays (index = kyr + 999).
pub fn run(
    p: &GlacialParams,
    orbit: &Orbit,
    to_kyr: i64,
) -> Result<Vec<GlacialStep>, GlacialError> {
    if !(FIRST_KYR..=LAST_KYR).contains(&to_kyr) {
        return Err(GlacialError::OutOfRange);
    }
    let mut state = GlacialState::initial();
    let start = state.now();
    let mut steps: Vec<GlacialStep> = (FIRST_KYR..=to_kyr.min(INITIAL_KYR))
        .map(|kyr| GlacialStep { kyr, ..start })
        .collect();
    while state.kyr < to_kyr {
        state.step(p, orbit)?;
        steps.push(state.now());
    }
    Ok(steps)
}

/// The Best Solution's state at the world's start (-300 kyr).
pub fn start_state() -> GlacialState {
    let start_kyr = crate::START_YEAR / YEARS_PER_STEP;
    let mut state = GlacialState::initial();
    while state.kyr < start_kyr {
        state
            .step(&best(), orbit())
            .expect("the Best Solution runs from the spin-up to the start");
    }
    state
}

/// The values at a year, from a list of steps that starts at -999 kyr.
pub fn at(steps: &[GlacialStep], year: i64) -> Result<GlacialAt, GlacialError> {
    if steps.first().map(|s| s.kyr) != Some(FIRST_KYR)
        || !(FIRST_KYR * YEARS_PER_STEP..=LAST_KYR * YEARS_PER_STEP).contains(&year)
    {
        return Err(GlacialError::OutOfRange);
    }
    let kyr = year.div_euclid(YEARS_PER_STEP);
    let k = i128::from(year.rem_euclid(YEARS_PER_STEP));
    let i = usize::try_from(kyr - FIRST_KYR).map_err(|_| GlacialError::OutOfRange)?;
    let lo = *steps.get(i).ok_or(GlacialError::OutOfRange)?;
    if lo.kyr != kyr {
        return Err(GlacialError::OutOfRange);
    }
    if k == 0 {
        return Ok(GlacialAt {
            v: lo.v,
            co2: lo.co2,
            t: lo.t,
        });
    }
    let hi = *steps.get(i + 1).ok_or(GlacialError::OutOfRange)?;
    if hi.kyr != kyr + 1 {
        return Err(GlacialError::OutOfRange);
    }
    let line = |a: i128, b: i128| -> Result<i128, GlacialError> {
        Ok(a + mul_div(b - a, k, i128::from(YEARS_PER_STEP))?)
    };
    Ok(GlacialAt {
        v: line(lo.v, hi.v)?,
        co2: line(lo.co2, hi.co2)?,
        t: line(lo.t, hi.t)?,
    })
}
