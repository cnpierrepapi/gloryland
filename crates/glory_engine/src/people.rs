//! People law: births and deaths year by year on an age pyramid (PLAN section 5a), plus splits and
//! merges (law 4). Food security F scales births by F^0.7 (no cap) and infant and adult risk by
//! max(1, 1/F)^1.5. Fertility at F = 1 is worked out from the world's Siler row so that each woman
//! exactly replaces herself (PLAN 5a, changed 27 Nov).

use crate::siler::{self, Siler};
use glory_math::{ONE, div, exp, mul, pow};

/// Girls per 205 births (sex ratio at birth 1.05 boys per girl).
const GIRLS_PER_205: u64 = 100;

/// Food security below this counts as this, so hunger risk tops out at 100^1.5 = 1000 times.
const FOOD_FLOOR: i128 = ONE / 100;

/// Food security above this counts as this. Not a design cap (real values sit near 1): it only
/// keeps a broken food input from overflowing the maths.
const FOOD_CEILING: i128 = 100 * ONE;

/// Oldest age tracked; nobody lives past `MAX_AGE - 1`.
pub const MAX_AGE: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constants {
    pub siler: Siler,
    /// Total fertility at F = 1, fixed point: calibrated to replacement for `siler` by
    /// [`Constants::for_row`] (about 4.5 for the average row). The sourced forager mean, 5.4
    /// (Marlowe 2005), is what this gives with more food than the land needs.
    pub tfr: i128,
    /// Births scale by F^this (0.7).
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
        Constants::for_row(siler::AVERAGE)
    }

    /// The main world's constants on another Siler row, with fertility at F = 1 recalibrated to
    /// replacement for that row.
    pub fn for_row(siler: Siler) -> Constants {
        let mut c = Constants {
            siler,
            tfr: 0,
            birth_food_exp: 7 * ONE / 10,
            hunger_exp: 3 * ONE / 2,
            split_at: 3_000,
            first_birth_age: 15,
            last_birth_age: 45,
        };
        c.tfr = replacement_tfr(&c);
        c
    }
}

/// Total fertility at which, with F = 1, each newborn girl has on average exactly one daughter.
///
/// Uses the same yearly death shares as `step_year`, so it is exact for this engine rather than for
/// the continuous curve: a girl born this year is in cell `a` at the start of year `a` with share
/// L(a) = (1 - q0)(1 - q1)...(1 - q(a-1)); each woman in a birth-age cell has tfr/years births a year,
/// 100 in 205 of them girls. Replacement: (100/205) x (tfr/years) x sum of L over the birth ages = 1.
fn replacement_tfr(c: &Constants) -> i128 {
    let q = death_shares(&c.siler, ONE);
    let mut alive = ONE;
    let mut sum: i128 = 0;
    for (age, q) in (0u32..).zip(q.iter()) {
        if (c.first_birth_age..=c.last_birth_age).contains(&age) {
            sum += alive;
        }
        alive = mul(alive, ONE - q).expect("bounded");
    }
    let years = i128::from(c.last_birth_age - c.first_birth_age + 1);
    let girls = i128::from(GIRLS_PER_205);
    glory_math::mul_div(205 * years * ONE, ONE, girls * sum).expect("sum > 0")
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
    /// Girls owed but not yet born, in 205ths of a girl (each birth owes 100/205 of a girl).
    pub girl_carry: u64,
    /// Died out: nobody left. Never set by a merge.
    pub extinct: bool,
    /// Joined another people (its id). Separate from `extinct` (step 5, 28 Nov).
    pub merged_into: Option<u32>,
    /// Every birth and death since the start. These replace the per-year event (step 5): per-year
    /// numbers come from replaying the log.
    pub births_total: u64,
    pub deaths_total: u64,
    /// Over the split size with no free land next to it. Logged once when it starts.
    pub split_blocked: bool,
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
            girl_carry: 0,
            extinct: false,
            merged_into: None,
            births_total: 0,
            deaths_total: 0,
            split_blocked: false,
        }
    }

    /// Neither died out nor merged away.
    pub fn is_alive(&self) -> bool {
        !self.extinct && self.merged_into.is_none()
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
        if !self.is_alive() {
            return YearOutcome {
                births: 0,
                deaths: 0,
                went_extinct: false,
            };
        }
        let f = food.max(FOOD_FLOOR);
        let hunger = pow(div(ONE, f).expect("f > 0").max(ONE), c.hunger_exp)
            .expect("bounded by the food floor");
        let fertility = pow(f.min(FOOD_CEILING), c.birth_food_exp).expect("base in [0.01, 100]");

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
        // Each birth owes 100/205 of a girl; whole girls are born as the owed amount passes each whole
        // one and the rest carries to next year, so over the years exactly 100 in 205 births are girls
        // at every size. (Until 28 Nov this rounded each year to the nearest girl, which made every
        // 1-birth year a boy and killed small bands: error log #8.) Never more girls than births.
        let owed_girls = births * GIRLS_PER_205 + self.girl_carry;
        let girls = (owed_girls / 205).min(births);
        self.girl_carry = owed_girls - girls * 205;
        self.females[0] = girls;
        self.males[0] = births - girls;

        self.births_total += births;
        self.deaths_total += deaths;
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
/// people's id (the leader line's side). Each cell is halved; the odd person of odd cells goes to each
/// side in turn, in a fixed order (women by age, then men by age; the first stays), so the two sides
/// differ by at most one person at every size. (Until 28 Nov session 5 the keeper took every odd
/// person: a band of 30 then sent nobody and 612 sent 43%.)
pub fn split(p: &People, new_id: u32) -> (People, People) {
    let mut keep = p.clone();
    let mut new = People::empty(new_id);
    let mut odd_leaves = false;
    for (k, n) in keep
        .females
        .iter_mut()
        .chain(keep.males.iter_mut())
        .zip(new.females.iter_mut().chain(new.males.iter_mut()))
    {
        *n = *k / 2;
        if *k % 2 == 1 {
            if odd_leaves {
                *n += 1;
            }
            odd_leaves = !odd_leaves;
        }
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
    m.girl_carry += b.girl_carry;
    m.extinct = m.headcount() == 0;
    m
}
