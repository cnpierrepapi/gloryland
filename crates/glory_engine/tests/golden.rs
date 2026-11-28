//! Golden fingerprint: a fixed reference world must hash to the same value on every machine and
//! every build (engine, `verify`, browser, Solana). If a change to the laws moves it on purpose, the
//! new value is pinned in the same commit and the change is listed in the build notes; if it moves
//! without a law change, something stopped being deterministic.

use glory_engine::fork::{Change, ForkFood};
use glory_engine::log::{Input, replay};
use glory_engine::map::{START_SEA_LEVEL, cell, cell_at, row_col};
use glory_engine::people::{Constants, People};
use glory_engine::world::{FlatFood, World};
use glory_math::ONE;

/// Inland Kenya, around Olorgesailie (land at any sea level); `dc` cells east.
fn kenya(dc: u32) -> u32 {
    let (r, c) = row_col(cell_at(-1_577_878, 36_446_228));
    cell(r, c + dc)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn reference_world() -> World {
    let c = Constants::main_world();
    World::new(
        vec![
            People::stationary(0, 1500, &c),
            People::stationary(1, 800, &c),
            People::stationary(2, 300, &c),
        ],
        &[kenya(0), kenya(1), kenya(2)],
        c,
        START_SEA_LEVEL,
    )
    .unwrap()
}

fn reference_log() -> Vec<Input> {
    vec![
        Input::Advance { years: 37 },
        Input::Advance { years: 300 },
        Input::Merge { into: 1, from: 2 },
        Input::Advance { years: 120 },
    ]
}

/// Pinned 27 Nov 2026 (task 4: people law calibrated to replacement); re-pinned 28 Nov 2026: girls
/// now carry their fraction year to year instead of rounding each year (error log #8), and the
/// snapshot is v2 with the girl carry in it. Was 990e2291...df3c2 (main) and 9ad29149...91baf (fork).
/// Re-pinned 28 Nov 2026 (session 3, step 5): peoples live on the map (homes in inland Kenya, splits take
/// the nearest free land), and the snapshot is v3 (map fingerprint, sea level, territories, merged flag,
/// birth and death totals, split-blocked flag). The people law is unchanged. Same in debug and release.
/// Was d19b88da...54ed2f (main) and d48233e5...d6b1cb (fork).
/// Re-pinned 28 Nov 2026 (session 5, step 1, his call): a split is now a real half (odd age cells
/// alternate sides instead of all staying with the keeper). Checked: with the old split and every other
/// session 5 change in place (LandFood, choices), both values were unchanged; only the split moves them.
/// Was 1e30425d...daa6025 (main) and cf92d244...c703f81f (fork).
const MAIN: &str = "29844a43d6d0869d82f441bcbf49462659fd55ef41b5ce263f13f429a418ea00";
/// Same world, forked after the first two inputs with people 0's food at 0.8.
const FORK: &str = "a5002e2d9d295658b2d9bb39b83d6bb3729788a3f91e21b6f79cafd22c5619f9";

#[test]
fn the_reference_world_hashes_to_the_pinned_value() {
    let (w, _) = replay(
        &reference_world(),
        &reference_log(),
        &FlatFood(11 * ONE / 10),
    )
    .unwrap();
    assert_eq!(hex(&w.state_hash()), MAIN);
}

#[test]
fn the_reference_fork_hashes_to_the_pinned_value() {
    let food = FlatFood(11 * ONE / 10);
    let (at, _) = replay(&reference_world(), &reference_log()[..2], &food).unwrap();
    let fork_food = ForkFood {
        inner: &food,
        change: Change::FoodScale {
            people: 0,
            factor: 8 * ONE / 10,
        },
        from_year: at.year,
    };
    let (w, _) = replay(&at, &reference_log()[2..], &fork_food).unwrap();
    assert_eq!(hex(&w.state_hash()), FORK);
}
