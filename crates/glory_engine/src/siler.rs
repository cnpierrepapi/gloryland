//! Siler mortality (PLAN section 5a; Gurven & Kaplan 2007, Table 2).
//! Hazard at age x = a1·e^(-b1·x) + a2 + a3·e^(b3·x). All values fixed point (`glory_math::ONE`).

use glory_math::{ONE, div, exp, mul};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Siler {
    pub a1: i128,
    pub b1: i128,
    pub a2: i128,
    pub a3: i128,
    pub b3: i128,
}

/// Main-world default (his call, 27 Nov): the average hunter-gatherer row.
/// a1 0.422, b1 1.131, a2 0.013, a3 0.000147, b3 0.086.
pub const AVERAGE: Siler = Siler {
    a1: 422_000_000_000,
    b1: 1_131_000_000_000,
    a2: 13_000_000_000,
    a3: 147_000_000,
    b3: 86_000_000_000,
};

/// Check row: !Kung, checked against the PDF 25 Nov.
/// a1 0.340, b1 0.913, a2 0.010, a3 0.000331, b3 0.077.
pub const KUNG: Siler = Siler {
    a1: 340_000_000_000,
    b1: 913_000_000_000,
    a2: 10_000_000_000,
    a3: 331_000_000,
    b3: 77_000_000_000,
};

impl Siler {
    /// Cumulative hazard from birth to `age` (fixed point years):
    /// (a1/b1)(1 - e^(-b1 x)) + a2 x + (a3/b3)(e^(b3 x) - 1).
    pub fn cumulative_hazard(&self, age: i128) -> i128 {
        self.infant_hazard(0, age)
            + mul(self.a2, age).expect("bounded")
            + self.senescent_hazard(0, age)
    }

    /// Share still alive at a whole age, fixed point (l_x).
    pub fn survival(&self, age_years: u32) -> i128 {
        exp(-self.cumulative_hazard(i128::from(age_years) * ONE)).expect("hazard is never negative")
    }

    /// Infant term integrated from `from` to `to`: (a1/b1)(e^(-b1 from) - e^(-b1 to)).
    pub fn infant_hazard(&self, from: i128, to: i128) -> i128 {
        let span = exp(-mul(self.b1, from).expect("bounded")).expect("bounded")
            - exp(-mul(self.b1, to).expect("bounded")).expect("bounded");
        mul(div(self.a1, self.b1).expect("b1 > 0"), span).expect("bounded")
    }

    /// Old-age term integrated from `from` to `to`: (a3/b3)(e^(b3 to) - e^(b3 from)).
    pub fn senescent_hazard(&self, from: i128, to: i128) -> i128 {
        let span = exp(mul(self.b3, to).expect("bounded")).expect("ages stay under 100")
            - exp(mul(self.b3, from).expect("bounded")).expect("ages stay under 100");
        mul(div(self.a3, self.b3).expect("b3 > 0"), span).expect("bounded")
    }
}
