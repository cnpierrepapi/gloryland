//! Food stand-in for the dev3pack slice (session 5, his calls 28 Nov): food security depends on land, so
//! the leaders' choices move the index. It is NOT the food law (PLAN 6f, after the submission) and the
//! README says so.
//!
//! Public rule: a people's food security F = (people its land can feed) / headcount, where the people
//! its land can feed = density x the territory's land area. One density for every people: 19.83 people
//! per 100 km2, the NEAR model's mean carrying capacity for H. sapiens bands (Vidal-Cordasco et al.
//! 2025, bioRxiv 10.1101/2025.09.23.678019, Results, "Climate-driven transformations"). The paper gives
//! it as a model output with no source of its own, inside the middle half of living foragers'
//! densities. No species gets its own number (no built-in advantage).

use crate::map::map;
use crate::world::{FoodLaw, World};
use glory_math::ONE;

/// 19.83 people per 100 km2, fixed point.
pub const NEAR_DENSITY: i128 = 19_830_000_000_000;

/// Square metres in 100 km2.
const M2_PER_100_KM2: i128 = 100_000_000;

/// The stand-in: density (people per 100 km2, fixed point) times land area, over headcount.
pub struct LandFood {
    pub density: i128,
}

/// People (fixed point) that `m2` square metres of land feed at `density`.
pub fn feeds(density: i128, m2: i128) -> i128 {
    density * m2 / M2_PER_100_KM2
}

/// Land area of every cell of people `i`'s territory, in whole square metres, at the world's sea level.
pub fn territory_m2(world: &World, i: usize) -> i128 {
    let mp = map();
    world.territories[i]
        .cells
        .iter()
        .map(|&c| mp.land_m2(c, world.sea_level))
        .sum()
}

/// Start size rule: the whole people the home cell feeds (rounded down), so F starts just over 1.
pub fn start_headcount(home: u32, sea_level: i128, density: i128) -> u64 {
    let whole = feeds(density, map().land_m2(home, sea_level)) / ONE;
    u64::try_from(whole).expect("a cell feeds a whole, non-negative number of people")
}

impl FoodLaw for LandFood {
    fn food(&self, world: &World, people: u32, _year: i64) -> i128 {
        let i = usize::try_from(people).expect("small");
        let h = i128::from(world.peoples[i].headcount());
        if h == 0 {
            return 0;
        }
        feeds(self.density, territory_m2(world, i)) / h
    }
}
