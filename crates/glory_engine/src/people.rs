//! People law: births and deaths year by year on an age pyramid (PLAN section 5a), plus splits and
//! merges (law 4). Food security F scales births by min(1, F)^0.7 and infant and adult risk by
//! max(1, 1/F)^1.5, calibrated so F = 1 is replacement.

use crate::siler::{self, Siler};
use glory_math::{ONE, div, exp, mul, pow};

/// Girls per 205 births (sex ratio at birth 1.05 boys per girl).
const GIRLS_PER_205: u64 = 100;

/// Food security below this counts as this, so hunger risk tops out at 100^1.5 = 1000 times.
const FOOD_FLOOR: i128 = ONE / 100;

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
    /// Each age and sex gets its share of l(age) x (100 girls : 105 boys); whole people are handed out
    /// by largest remainder, ties to the younger cell and to women first, so the sum is exact.
    pub fn stationary(id: u32, headcount: u64, c: &Constants) -> People {
        let survival: Vec<i128> = (0u32..)
            .take(MAX_AGE)
            .map(|a| c.siler.survival(a))
            .collect();
        let weights: Vec<i128> = survival
            .iter()
            .map(|l| l * 100)
            .chain(survival.iter().map(|l| l * 105))
            .collect();
        let total: i128 = weights.iter().sum();
        let n = i128::from(headcount);
        let mut counts: Vec<i128> = weights.iter().map(|w| n * w / total).collect();
        let given: i128 = counts.iter().sum();
        let mut order: Vec<usize> = (0..weights.len()).collect();
        order.sort_by_key(|&i| (core::cmp::Reverse(n * weights[i] % total), i));
        for &i in order
            .iter()
            .take(usize::try_from(n - given).expect("fewer than one per cell"))
        {
            counts[i] += 1;
        }
        let mut p = People::empty(id);
        for a in 0..MAX_AGE {
            p.females[a] = to_count(counts[a]);
            p.males[a] = to_count(counts[MAX_AGE + a]);
        }
        p.extinct = headcount == 0;
        p
    }

    fn empty(id: u32) -> People {
        People {
            id,
            females: [0; MAX_AGE],
            males: [0; MAX_AGE],
            birth_carry: 0,
            death_carry: 0,
            extinct: false,
        }
    }

    pub fn headcount(&self) -> u64 {
        self.females.iter().chain(self.males.iter()).sum()
    }

    /// One world year at food security `food` (fixed point).
    ///
    /// Births come from the women alive at the start of the year; then each cell loses the deaths
    /// the Siler hazard over that year of age gives; then everyone ages one year and the newborns
    /// join at age 0. Fractions of a person carry over to the next year in a fixed cell order.
    pub fn step_year(&mut self, food: i128, c: &Constants) -> YearOutcome {
        if self.extinct {
            return YearOutcome {
                births: 0,
                deaths: 0,
                went_extinct: false,
            };
        }
        let f = food.max(FOOD_FLOOR);
        let hunger = pow(div(ONE, f).expect("f > 0").max(ONE), c.hunger_exp)
            .expect("bounded by the food floor");
        let fertility = pow(f.min(ONE), c.birth_food_exp).expect("base in (0, 1]");

        // Births.
        let first = usize::try_from(c.first_birth_age).expect("small");
        let last = usize::try_from(c.last_birth_age)
            .expect("small")
            .min(MAX_AGE - 1);
        let women: i128 = self.females[first..=last]
            .iter()
            .map(|&n| i128::from(n))
            .sum();
        let years = i128::from(c.last_birth_age - c.first_birth_age + 1);
        let rate = mul(c.tfr / years, fertility).expect("bounded");
        let owed = women * rate + self.birth_carry;
        let births = owed / ONE;
        self.birth_carry = owed % ONE;
        let births = to_count(births);

        // Deaths, cell by cell: females by age, then males by age.
        let q = death_shares(&c.siler, hunger);
        let mut deaths: u64 = 0;
        for cells in [&mut self.females, &mut self.males] {
            for (n, q) in cells.iter_mut().zip(q.iter()) {
                let owed = i128::from(*n) * q + self.death_carry;
                let d = to_count(owed / ONE).min(*n);
                self.death_carry = (owed - i128::from(d) * ONE).clamp(0, ONE - 1);
                *n -= d;
                deaths += d;
            }
        }

        // Ageing (nobody is left in the last cell: its death share is 1) and newborns.
        for cells in [&mut self.females, &mut self.males] {
            cells.rotate_right(1);
            cells[0] = 0;
        }
        let girls = births * GIRLS_PER_205 / 205;
        self.females[0] = girls;
        self.males[0] = births - girls;

        let went_extinct = self.headcount() == 0;
        self.extinct = went_extinct;
        YearOutcome {
            births,
            deaths,
            went_extinct,
        }
    }
}

/// Share of each age cell that dies over one year: 1 - e^-(hunger x (infant + adult) + old age).
/// The last age dies out entirely.
fn death_shares(s: &Siler, hunger: i128) -> [i128; MAX_AGE] {
    let mut q = [ONE; MAX_AGE];
    for (a, slot) in (0i128..).zip(q.iter_mut().take(MAX_AGE - 1)) {
        let (from, to) = (a * ONE, (a + 1) * ONE);
        let young_and_adult = s.infant_hazard(from, to) + s.a2;
        let h = mul(hunger, young_and_adult).expect("bounded") + s.senescent_hazard(from, to);
        *slot = ONE - exp(-h).expect("h >= 0");
    }
    q
}

fn to_count(x: i128) -> u64 {
    u64::try_from(x).expect("a count is never negative and fits in u64")
}

/// Split a people in two. Every age and sex cell is conserved exactly; the first result keeps the
/// people's id (the leader line's side) and gets the larger half of any odd cell.
pub fn split(p: &People, new_id: u32) -> (People, People) {
    let mut keep = p.clone();
    let mut new = People::empty(new_id);
    for (k, n) in keep
        .females
        .iter_mut()
        .chain(keep.males.iter_mut())
        .zip(new.females.iter_mut().chain(new.males.iter_mut()))
    {
        *n = *k / 2;
        *k -= *n;
    }
    new.extinct = new.headcount() == 0;
    (keep, new)
}

/// Merge `b` into `a`. Every cell is the exact sum; the result keeps `a`'s id.
pub fn merge(a: &People, b: &People) -> People {
    let mut m = a.clone();
    for (x, y) in m
        .females
        .iter_mut()
        .chain(m.males.iter_mut())
        .zip(b.females.iter().chain(b.males.iter()))
    {
        *x += *y;
    }
    m.birth_carry += b.birth_carry;
    m.death_carry = (m.death_carry + b.death_carry).min(ONE - 1);
    m.extinct = m.headcount() == 0;
    m
}
