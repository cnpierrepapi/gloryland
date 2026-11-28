//! Session 5 step 1 study (kept, error log #19): how far each people's index moves per update at
//! different world years per update, and how much the leader's choice matters (EXPAND vs SPLIT vs
//! HOLD from the same state). The years-per-update pick is made from this table.
//!
//! Run: cargo run --release --example slice_years
//!
//! The real path: the 11 start peoples on LandFood (19.83 per 100 km2), 40 updates, each people's
//! choice cycling EXPAND, SPLIT, HOLD by (people + update) so every choice is seen in every state.
//! A SPLIT rebases the keeper's index (flat at the split, PLAN 7). Automatic splits (over 3,000) are
//! counted, not rebased (the study cannot see the parts at the year they happen).
//! Floats here are for printing only; this is not law code.

use glory_engine::food::{LandFood, NEAR_DENSITY, start_headcount};
use glory_engine::map::START_SEA_LEVEL;
use glory_engine::people::{Constants, People};
use glory_engine::sites::{START_SITES, home_cell};
use glory_engine::world::{Choice, Event, FoodLaw, World};
use glory_index::{Bases, Parts, index, rebase};

const FOOD: LandFood = LandFood {
    density: NEAR_DENSITY,
};
const UPDATES: u32 = 40;
const CHOICES: [Choice; 3] = [Choice::Expand, Choice::Split, Choice::Hold];

fn start_world() -> World {
    let c = Constants::main_world();
    let homes: Vec<u32> = START_SITES
        .iter()
        .map(|s| home_cell(s, START_SEA_LEVEL).unwrap())
        .collect();
    let peoples = homes
        .iter()
        .enumerate()
        .map(|(i, &h)| {
            People::stationary(
                u32::try_from(i).unwrap(),
                start_headcount(h, START_SEA_LEVEL, NEAR_DENSITY),
                &c,
            )
        })
        .collect();
    World::new(peoples, &homes, c, START_SEA_LEVEL).unwrap()
}

fn parts(w: &World, i: usize) -> Parts {
    Parts {
        headcount: w.peoples[i].headcount(),
        food: u128::try_from(FOOD.food(w, u32::try_from(i).unwrap(), w.year)).unwrap(),
        skills: 1,
    }
}

fn idx(w: &World, i: usize, b: &Bases) -> u128 {
    if !w.peoples[i].is_alive() {
        return 0;
    }
    index(&parts(w, i), b).unwrap()
}

/// Apply `choice` to people `i` (rebasing on a split), then run `years`. Returns the auto splits seen.
fn step(w: &mut World, bases: &mut Bases, i: usize, choice: Choice, years: u32) -> usize {
    let before = parts(w, i);
    if let Event::Split { .. } = w.choose(u32::try_from(i).unwrap(), choice).unwrap() {
        *bases = rebase(&before, bases, &parts(w, i)).unwrap();
    }
    w.advance_years(years, &FOOD)
        .iter()
        .filter(|e| matches!(e, Event::Split { .. }))
        .count()
}

fn pct(a: u128, b: u128) -> f64 {
    (b as f64 / a as f64 - 1.0) * 100.0
}

fn q(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn main() {
    println!(
        "years | moves |  median |move|  p90 |move|  max |move|  >8%  | median E-vs-H  median S-vs-H  choice flips sign | auto splits"
    );
    for years in [1u32, 2, 5, 10, 25] {
        let mut w = start_world();
        let n = w.peoples.len();
        let mut bases: Vec<Bases> = (0..n).map(|i| Bases::from_parts(&parts(&w, i))).collect();
        let (mut moves, mut e_h, mut s_h) = (Vec::new(), Vec::new(), Vec::new());
        let (mut flips, mut asked, mut autos) = (0usize, 0usize, 0usize);
        for u in 0..UPDATES {
            for i in 0..n {
                if !w.peoples[i].is_alive() {
                    continue;
                }
                let now = idx(&w, i, &bases[i]);
                // What each choice would give from this same state (this people's choice only).
                let mut after = [0u128; 3];
                for (k, &c) in CHOICES.iter().enumerate() {
                    let mut wc = w.clone();
                    let mut bc = bases[i];
                    // Only people i chooses here; everyone else holds.
                    let _ = step(&mut wc, &mut bc, i, c, years);
                    after[k] = idx(&wc, i, &bc);
                }
                e_h.push(pct(after[2], after[0]));
                s_h.push(pct(after[2], after[1]));
                let signs: Vec<bool> = after.iter().map(|&a| a >= now).collect();
                if signs.iter().any(|&s| s) && signs.iter().any(|&s| !s) {
                    flips += 1;
                }
                asked += 1;
            }
            // The real path: every start people chooses, then the years run once.
            let before: Vec<u128> = (0..n).map(|i| idx(&w, i, &bases[i])).collect();
            for i in 0..n {
                if !w.peoples[i].is_alive() {
                    continue;
                }
                let c = CHOICES[(i + u as usize) % 3];
                let p0 = parts(&w, i);
                if let Event::Split { .. } = w.choose(u32::try_from(i).unwrap(), c).unwrap() {
                    bases[i] = rebase(&p0, &bases[i], &parts(&w, i)).unwrap();
                }
            }
            autos += w
                .advance_years(years, &FOOD)
                .iter()
                .filter(|e| matches!(e, Event::Split { .. }))
                .count();
            for i in 0..n {
                if before[i] > 0 {
                    moves.push(pct(before[i], idx(&w, i, &bases[i])));
                }
            }
        }
        let mut abs: Vec<f64> = moves.iter().map(|m| m.abs()).collect();
        let jumps = abs.iter().filter(|&&m| m > 8.0).count();
        println!(
            "{years:>5} | {:>5} | {:>13.2}% {:>10.2}% {:>10.2}% {:>5.1}% | {:>12.2}% {:>13.2}% {:>16.1}% | {autos}",
            abs.len(),
            q(&mut abs.clone(), 0.5),
            q(&mut abs.clone(), 0.9),
            q(&mut abs, 1.0),
            100.0 * jumps as f64 / moves.len() as f64,
            q(&mut e_h, 0.5),
            q(&mut s_h, 0.5),
            100.0 * flips as f64 / asked as f64,
        );
    }
}
