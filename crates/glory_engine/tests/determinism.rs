//! PLAN test 3: same start + same log = same world, byte for byte; snapshots rebuild exactly;
//! cutting the same years differently gives the same world.

use glory_engine::log::{Input, replay, replay_from_snapshot};
use glory_engine::people::{Constants, People};
use glory_engine::world::{FlatFood, World};
use glory_math::ONE;

fn start() -> World {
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

fn log() -> Vec<Input> {
    vec![
        Input::Advance { years: 37 },
        Input::Advance { years: 300 },
        Input::Merge { into: 1, from: 2 },
        Input::Advance { years: 120 },
    ]
}

const FOOD: FlatFood = FlatFood(11 * ONE / 10);

#[test]
fn same_log_twice_gives_identical_bytes() {
    let (a, ea) = replay(&start(), &log(), &FOOD).unwrap();
    let (b, eb) = replay(&start(), &log(), &FOOD).unwrap();
    assert_eq!(a.to_bytes(), b.to_bytes());
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(ea, eb);
}

#[test]
fn the_fingerprint_sees_every_change() {
    let w0 = start();
    let (w1, _) = replay(&w0, &[Input::Advance { years: 1 }], &FOOD).unwrap();
    assert_ne!(w0.state_hash(), w1.state_hash());
    let mut w2 = w1.clone();
    w2.peoples[0].birth_carry += 1;
    assert_ne!(
        w1.state_hash(),
        w2.state_hash(),
        "a carried fraction is state too"
    );
}

#[test]
fn bytes_round_trip() {
    let (w, _) = replay(&start(), &log(), &FOOD).unwrap();
    assert_eq!(World::from_bytes(&w.to_bytes()), Ok(w));
}

#[test]
fn corrupt_snapshot_is_refused() {
    let bytes = start().to_bytes();
    assert!(World::from_bytes(&bytes[..bytes.len() - 1]).is_err());
    assert!(World::from_bytes(&[]).is_err());
}

#[test]
fn snapshot_then_the_rest_equals_the_full_replay() {
    let full = replay(&start(), &log(), &FOOD).unwrap();
    let (mid, first_events) = replay(&start(), &log()[..2], &FOOD).unwrap();
    let (end, rest_events) = replay_from_snapshot(&mid.to_bytes(), &log()[2..], &FOOD).unwrap();
    assert_eq!(end.to_bytes(), full.0.to_bytes());
    let mut all = first_events;
    all.extend(rest_events);
    assert_eq!(all, full.1);
}

#[test]
fn cutting_the_same_years_differently_gives_the_same_world() {
    let once = replay(&start(), &[Input::Advance { years: 300 }], &FOOD).unwrap();
    let ones: Vec<Input> = (0..300).map(|_| Input::Advance { years: 1 }).collect();
    let by_one = replay(&start(), &ones, &FOOD).unwrap();
    let mixed = replay(
        &start(),
        &[
            Input::Advance { years: 100 },
            Input::Advance { years: 1 },
            Input::Advance { years: 199 },
        ],
        &FOOD,
    )
    .unwrap();
    assert_eq!(once.0.state_hash(), by_one.0.state_hash());
    assert_eq!(once.0.state_hash(), mixed.0.state_hash());
    assert_eq!(once.1, by_one.1);
    assert_eq!(once.0.year, glory_engine::START_YEAR + 300);
}

#[test]
fn merging_an_unknown_or_dead_people_is_refused() {
    let w = start();
    assert!(replay(&w, &[Input::Merge { into: 0, from: 9 }], &FOOD).is_err());
    assert!(
        replay(&w, &[Input::Merge { into: 0, from: 0 }], &FOOD).is_err(),
        "self-merge"
    );
}
