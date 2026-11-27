//! Siler mortality (PLAN section 5a; Gurven & Kaplan 2007, Table 2).
//! Hazard at age x = a1·e^(-b1·x) + a2 + a3·e^(b3·x). All values fixed point (`glory_math::ONE`).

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
    /// Cumulative hazard from birth to `age` (fixed point years).
    pub fn cumulative_hazard(&self, age: i128) -> i128 {
        unimplemented!("task 4")
    }

    /// Share still alive at a whole age, fixed point (l_x).
    pub fn survival(&self, age_years: u32) -> i128 {
        unimplemented!("task 4")
    }
}
