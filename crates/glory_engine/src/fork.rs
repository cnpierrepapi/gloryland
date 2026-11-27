//! Forks (PLAN sections 6 and 6a). A fork is "same as the parent up to input N, then one change".
//! Changes come from a fixed catalogue with limits; no free text ever reaches a law or a prompt.

use crate::world::{FoodLaw, World};
use glory_math::ONE;

/// Catalogue entries this session can run. More arrive with the laws they touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Scale one people's food security by `factor` (fixed point), from the fork year on.
    FoodScale { people: u32, factor: i128 },
}

pub const FOOD_SCALE_MIN: i128 = ONE / 2;
pub const FOOD_SCALE_MAX: i128 = 2 * ONE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForkError {
    OutOfLimits,
    UnknownPeople,
    /// The fork would compute a year past its parent's present, or past any listed ancestor's.
    PastAncestorPresent { limit: i64 },
}

/// Check a change against the catalogue limits and the world it applies to.
pub fn validate(change: &Change, world: &World) -> Result<(), ForkError> {
    unimplemented!("task 2")
}

/// The parent's food law with the fork's change applied from `from_year` on.
pub struct ForkFood<'a> {
    pub inner: &'a dyn FoodLaw,
    pub change: Change,
    pub from_year: i64,
}

impl FoodLaw for ForkFood<'_> {
    fn food(&self, world: &World, people: u32, year: i64) -> i128 {
        unimplemented!("task 2")
    }
}

/// A fork may only compute up to `target_year` if no ancestor in `ancestor_presents` (its parent and
/// every listed world above it) is behind that year. Otherwise it waits.
pub fn check_present(target_year: i64, ancestor_presents: &[i64]) -> Result<(), ForkError> {
    unimplemented!("task 2")
}
