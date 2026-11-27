//! People law: births and deaths year by year on an age pyramid (PLAN section 5a), plus splits and
//! merges (law 4). Food security F scales births by min(1, F)^0.7 and infant and adult risk by
//! max(1, 1/F)^1.5, calibrated so F = 1 is replacement.

use crate::siler::{self, Siler};
use glory_math::ONE;

/// Oldest age tracked; nobody lives past `MAX_AGE - 1`.
pub const MAX_AGE: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constants {
    pub siler: Siler,
    /// Total fertility at full food, fixed point (5.4, Marlowe 2005).
    pub tfr: i128,
    /// Births scale by min(1, F)^this (0.7).
    pub birth_food_exp: i128,
    /// Infant and adult risk scale by max(1, 1/F)^this (1.5).
    pub hunger_exp: i128,
    /// A people above this headcount splits (law 4).
    pub split_at: u64,
    pub first_birth_age: u32,
    pub last_birth_age: u32,
}

impl Constants {
    /// The main world's constants (average Siler row, his call 27 Nov).
    pub fn main_world() -> Constants {
        Constants {
            siler: siler::AVERAGE,
            tfr: 5_400_000_000_000,
            birth_food_exp: 7 * ONE / 10,
            hunger_exp: 3 * ONE / 2,
            split_at: 3_000,
            first_birth_age: 15,
            last_birth_age: 45,
        }
    }
}

/// One people: counts per whole age, by sex. Fractions of a person carry over to the next year
/// (no dice: a count lands where the arithmetic puts it, never by a draw).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct People {
    pub id: u32,
    pub females: [u64; MAX_AGE],
    pub males: [u64; MAX_AGE],
    /// Fixed-point fractions of a birth and of deaths carried into next year.
    pub birth_carry: i128,
    pub death_carry: i128,
    pub extinct: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YearOutcome {
    pub births: u64,
    pub deaths: u64,
    pub went_extinct: bool,
}

impl People {
    /// A people of exactly `headcount`, shaped by the survival curve (a stationary pyramid).
    pub fn stationary(id: u32, headcount: u64, c: &Constants) -> People {
        unimplemented!("task 4")
    }

    pub fn headcount(&self) -> u64 {
        unimplemented!("task 4")
    }

    /// One world year at food security `food` (fixed point).
    pub fn step_year(&mut self, food: i128, c: &Constants) -> YearOutcome {
        unimplemented!("task 4")
    }
}

/// Split a people in two. Every age and sex cell is conserved exactly; the first result keeps the
/// people's id (the leader line's side) and gets the larger half of any odd cell.
pub fn split(p: &People, new_id: u32) -> (People, People) {
    unimplemented!("task 4")
}

/// Merge `b` into `a`. Every cell is the exact sum; the result keeps `a`'s id.
pub fn merge(a: &People, b: &People) -> People {
    unimplemented!("task 4")
}
