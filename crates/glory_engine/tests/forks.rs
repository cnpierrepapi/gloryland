//! PLAN tests 4 and 13: a fork matches its parent exactly up to the fork point, then differs only
//! through its change; a fork never computes past its parent's present or any listed ancestor's.

use glory_engine::fork::{Change, ForkError, ForkFood, check_present, validate};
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

fn start() -> World {
    let c = Constants::main_world();
    World::new(
        vec![
            People::stationary(0, 1200, &c),
            People::stationary(1, 900, &c),
        ],
        &[kenya(0), kenya(1)],
        c,
        START_SEA_LEVEL,
    )
    .unwrap()
}

fn log() -> Vec<Input> {
    (0..4).map(|_| Input::Advance { years: 50 }).collect()
}

const FOOD: FlatFood = FlatFood(ONE);
const FORK_AT: usize = 2;

fn run_fork(factor: i128) -> World {
    let (at_fork, _) = replay(&start(), &log()[..FORK_AT], &FOOD).unwrap();
    let change = Change::FoodScale { people: 0, factor };
    validate(&change, &at_fork).unwrap();
    let food = ForkFood {
        inner: &FOOD,
        change,
        from_year: at_fork.year,
    };
    replay(&at_fork, &log()[FORK_AT..], &food).unwrap().0
}

#[test]
fn fork_matches_parent_byte_for_byte_up_to_the_fork_point() {
    let (parent_at, _) = replay(&start(), &log()[..FORK_AT], &FOOD).unwrap();
    let (fork_at, _) = replay(&start(), &log()[..FORK_AT], &FOOD).unwrap();
    assert_eq!(parent_at.state_hash(), fork_at.state_hash());
}

#[test]
fn a_no_op_change_gives_the_parent_exactly() {
    let (parent_end, _) = replay(&start(), &log(), &FOOD).unwrap();
    assert_eq!(run_fork(ONE).state_hash(), parent_end.state_hash());
}

#[test]
fn a_real_change_differs_only_where_it_acts() {
    let (parent_end, _) = replay(&start(), &log(), &FOOD).unwrap();
    let fork_end = run_fork(8 * ONE / 10);
    assert_ne!(
        fork_end.peoples[0], parent_end.peoples[0],
        "the changed people must differ"
    );
    assert_eq!(
        fork_end.peoples[1], parent_end.peoples[1],
        "an untouched people must not"
    );
}

#[test]
fn catalogue_limits_are_enforced() {
    let w = start();
    assert_eq!(
        validate(
            &Change::FoodScale {
                people: 0,
                factor: ONE / 2 - 1
            },
            &w
        ),
        Err(ForkError::OutOfLimits)
    );
    assert_eq!(
        validate(
            &Change::FoodScale {
                people: 0,
                factor: 2 * ONE + 1
            },
            &w
        ),
        Err(ForkError::OutOfLimits)
    );
    assert_eq!(
        validate(
            &Change::FoodScale {
                people: 7,
                factor: ONE
            },
            &w
        ),
        Err(ForkError::UnknownPeople)
    );
    assert_eq!(
        validate(
            &Change::FoodScale {
                people: 1,
                factor: 2 * ONE
            },
            &w
        ),
        Ok(())
    );
}

#[test]
fn a_fork_never_runs_past_its_parent() {
    assert_eq!(check_present(-299_500, &[-299_500]), Ok(()));
    assert_eq!(
        check_present(-299_499, &[-299_500]),
        Err(ForkError::PastAncestorPresent { limit: -299_500 })
    );
}

#[test]
fn a_fork_of_a_fork_waits_for_the_slowest_listed_ancestor() {
    // Parent fork is at -299_000, but the main world above it is only at -299_400.
    let ancestors = [-299_000, -299_400];
    assert_eq!(check_present(-299_400, &ancestors), Ok(()));
    assert_eq!(
        check_present(-299_399, &ancestors),
        Err(ForkError::PastAncestorPresent { limit: -299_400 })
    );
}
