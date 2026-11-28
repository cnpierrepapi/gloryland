//! Golden fingerprint: a fixed reference world must hash to the same value on every machine and
//! every build (engine, `verify`, browser, Solana). If a change to the laws moves it on purpose, the
//! new value is pinned in the same commit and the change is listed in the build notes; if it moves
//! without a law change, something stopped being deterministic.

use glory_engine::fork::{Change, ForkFood};
use glory_engine::log::{Input, replay};
use glory_engine::people::{Constants, People};
use glory_engine::world::{FlatFood, World};
use glory_math::ONE;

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
        c,
    )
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
const MAIN: &str = "d19b88da8dbfc8db21be8b3e478487c05a5ff07730f932e025171f9dfe54ed2f";
/// Same world, forked after the first two inputs with people 0's food at 0.8.
const FORK: &str = "d48233e58d23ee2cc09f3bf2b78caa62770e9f81362aeac039abbae9f8d6b1cb";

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
