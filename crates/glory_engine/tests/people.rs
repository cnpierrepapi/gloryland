//! PLAN test 5 (people part): the people law against its sources and its calibration targets.

use glory_engine::map::{START_SEA_LEVEL, cell, cell_at, row_col};
use glory_engine::people::{Constants, MAX_AGE, People, merge, split};
use glory_engine::siler::{AVERAGE, KUNG};
use glory_engine::world::{Event, FlatFood, World};
use glory_math::ONE;

/// Inland Kenya, around Olorgesailie (land at any sea level); `dc` cells east.
fn kenya(dc: u32) -> u32 {
    let (r, c) = row_col(cell_at(-1_577_878, 36_446_228));
    cell(r, c + dc)
}

/// A one-people world at a fixed inland cell.
fn alone(p: People, c: Constants) -> World {
    World::new(vec![p], &[kenya(0)], c, START_SEA_LEVEL).unwrap()
}

fn share(x: i128) -> f64 {
    x as f64 / ONE as f64
}

#[test]
fn main_world_uses_the_average_row() {
    assert_eq!(Constants::main_world().siler, AVERAGE);
}

#[test]
fn survival_matches_the_sourced_figures() {
    // Computed 27 Nov from Gurven & Kaplan's rows: average 56.4% reach 15, 35.4% reach 45;
    // !Kung 58.8% and 38.5%.
    let avg15 = share(AVERAGE.survival(15));
    let avg45 = share(AVERAGE.survival(45));
    let kung15 = share(KUNG.survival(15));
    let kung45 = share(KUNG.survival(45));
    assert!((avg15 - 0.564).abs() < 0.003, "average l15 {avg15}");
    assert!((avg45 - 0.354).abs() < 0.003, "average l45 {avg45}");
    assert!((kung15 - 0.588).abs() < 0.003, "!Kung l15 {kung15}");
    assert!((kung45 - 0.385).abs() < 0.003, "!Kung l45 {kung45}");
    assert_eq!(AVERAGE.survival(0), ONE);
}

#[test]
fn stationary_pyramid_has_exactly_the_headcount() {
    let c = Constants::main_world();
    for n in [1u64, 25, 1000, 123_457] {
        let p = People::stationary(0, n, &c);
        let sum: u64 = p.females.iter().chain(p.males.iter()).sum();
        assert_eq!(sum, n);
        assert_eq!(p.headcount(), n);
    }
    let p = People::stationary(0, 10_000, &c);
    assert!(
        p.females[0] > p.females[30] && p.females[30] > p.females[70],
        "older cohorts are smaller"
    );
}

/// Mean yearly growth between year 100 and year 300 (skips the start-up wobble).
fn growth(food: f64) -> f64 {
    growth_with(Constants::main_world(), food)
}

fn growth_with(c: Constants, food: f64) -> f64 {
    let mut w = alone(
        People::stationary(
            0,
            2000,
            &Constants {
                split_at: u64::MAX,
                ..c.clone()
            },
        ),
        Constants {
            split_at: u64::MAX,
            ..c
        },
    );
    let f = FlatFood((food * ONE as f64) as i128);
    w.advance_years(100, &f);
    let n100 = w.headcount() as f64;
    w.advance_years(200, &f);
    let n300 = w.headcount() as f64;
    (n300 / n100).powf(1.0 / 200.0) - 1.0
}

#[test]
fn full_land_is_replacement() {
    let r = growth(1.0);
    assert!(
        r.abs() < 0.002,
        "F=1 should be ~0%/yr, got {:.3}%",
        r * 100.0
    );
}

#[test]
fn plenty_is_kung_like_growth() {
    let r = growth(1.5);
    assert!(
        (0.005..=0.015).contains(&r),
        "F=1.5 should be ~+1%/yr, got {:.3}%",
        r * 100.0
    );
}

#[test]
fn famine_falls_fast() {
    let r = growth(0.5);
    assert!(r < -0.01, "F=0.5 should fall fast, got {:.3}%", r * 100.0);
}

#[test]
fn a_starving_band_dies_out_cleanly() {
    let c = Constants::main_world();
    let mut w = alone(People::stationary(0, 30, &c), c);
    let events = w.advance_years(300, &FlatFood(3 * ONE / 10));
    let extinct: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, Event::Extinct { .. }))
        .collect();
    assert_eq!(extinct.len(), 1, "extinction is reported exactly once");
    assert_eq!(w.headcount(), 0);
    assert!(w.peoples[0].extinct);
    let births = w.peoples[0].births_total;
    let after = w.advance_years(10, &FlatFood(2 * ONE));
    assert!(after.is_empty(), "nothing happens to the dead: {after:?}");
    assert_eq!(
        w.peoples[0].births_total, births,
        "no births after extinction"
    );
}

#[test]
fn split_and_merge_conserve_every_cell() {
    let c = Constants::main_world();
    let p = People::stationary(4, 4321, &c);
    let (keep, new) = split(&p, 9);
    assert_eq!(keep.id, 4);
    assert_eq!(new.id, 9);
    for a in 0..MAX_AGE {
        assert_eq!(keep.females[a] + new.females[a], p.females[a]);
        assert_eq!(keep.males[a] + new.males[a], p.males[a]);
        assert!(
            keep.females[a].abs_diff(new.females[a]) <= 1
                && keep.males[a].abs_diff(new.males[a]) <= 1,
            "each cell is halved, the odd person to one side"
        );
    }
    let back = merge(&keep, &new);
    assert_eq!(back.id, 4);
    assert_eq!(back.females, p.females);
    assert_eq!(back.males, p.males);
}

/// Session 5 (his call 28 Nov): a split is a real half at every size. Until then the keeper took the
/// larger half of every odd age cell, so (measured) a band of 30 sent nobody, 100 sent 2, 612 sent
/// 43.3% and 3,000 sent 48.5%. Now odd cells alternate in a fixed order (women by age, then men by
/// age): the first odd cell's extra person stays, the next one's leaves, and so on.
#[test]
fn a_split_is_a_half_at_every_size() {
    let c = Constants::main_world();
    for n in [2u64, 3, 30, 31, 100, 300, 404, 612, 1_000, 3_000, 3_001] {
        let p = People::stationary(0, n, &c);
        let (keep, new) = split(&p, 1);
        assert_eq!(keep.headcount() + new.headcount(), n);
        assert!(
            keep.headcount() >= new.headcount() && keep.headcount() - new.headcount() <= 1,
            "size {n}: keeper {} leaves {}",
            keep.headcount(),
            new.headcount()
        );
    }
    let (keep, new) = split(&People::stationary(0, 30, &c), 1);
    assert_eq!((keep.headcount(), new.headcount()), (15, 15));
}

#[test]
fn a_people_over_the_threshold_splits_and_nobody_appears_or_vanishes() {
    let c = Constants {
        split_at: 2_500,
        ..Constants::main_world()
    };
    let mut w = alone(People::stationary(0, 2_400, &c), c);
    let before = w.headcount() as i64;
    let events = w.advance_years(120, &FlatFood(3 * ONE / 2));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Split { from: 0, .. })),
        "it should split"
    );
    assert!(w.peoples.len() >= 2);
    let born: i64 = w.peoples.iter().map(|p| p.births_total as i64).sum();
    let died: i64 = w.peoples.iter().map(|p| p.deaths_total as i64).sum();
    assert_eq!(w.headcount() as i64, before + born - died);
}

#[test]
fn fertility_at_full_land_is_calibrated_from_the_row() {
    // PLAN 5a (changed 27 Nov): fertility at F = 1 is whatever makes each woman replace herself under
    // the world's Siler row. Estimated ~4.5-4.6 children for the average row; the sourced 5.4
    // (Marlowe 2005) is reached only with more food than the land needs.
    let avg = share(Constants::main_world().tfr);
    assert!((4.2..=4.9).contains(&avg), "average row TFR at F=1: {avg}");
    let kung = share(Constants::for_row(KUNG).tfr);
    assert!(
        kung < avg,
        "!Kung survive better, so replacement needs fewer births: {kung} vs {avg}"
    );
    assert_eq!(Constants::for_row(AVERAGE), Constants::main_world());
}

#[test]
fn the_kung_row_is_also_replacement_at_full_land() {
    let r = growth_with(Constants::for_row(KUNG), 1.0);
    assert!(
        r.abs() < 0.002,
        "!Kung row at F=1 should be ~0%/yr, got {:.3}%",
        r * 100.0
    );
}

#[test]
fn more_food_than_needed_grows_faster_than_full_land() {
    // The old min(1, F) cap made every F >= 1 the same world. It must not.
    let full = growth(1.0);
    let more = growth(1.2);
    assert!(
        more > full + 0.002,
        "F=1.2 {:.3}% vs F=1 {:.3}%",
        more * 100.0,
        full * 100.0
    );
}

// ---- Session 2 sweep: the girl rounding bug (error log #8) ----

/// Runs one people (no splits) at full land for `years`; returns the girl share of all births and
/// whether it died out.
fn births_by_sex(start: u64, years: u32) -> (f64, bool) {
    let c = Constants::main_world();
    let mut p = People::stationary(0, start, &c);
    let (mut girls, mut boys) = (0u64, 0u64);
    for _ in 0..years {
        let out = p.step_year(ONE, &c);
        girls += p.females[0];
        boys += p.males[0];
        if out.went_extinct {
            return (girls as f64 / (girls + boys).max(1) as f64, true);
        }
    }
    (girls as f64 / (girls + boys).max(1) as f64, false)
}

#[test]
fn girls_are_100_in_205_births_at_every_size() {
    for start in [30u64, 100, 300, 3_000] {
        let (share, _) = births_by_sex(start, 1_000);
        assert!(
            (share - 100.0 / 205.0).abs() < 0.005,
            "start {start}: girl share {share:.4}, want 0.4878"
        );
    }
}

#[test]
fn a_band_of_30_lives_through_1000_years_at_full_land() {
    let (_, died) = births_by_sex(30, 1_000);
    assert!(!died, "a band of 30 at F = 1 must not die out");
}

#[test]
fn the_girl_carry_follows_splits_and_merges_and_is_in_the_fingerprint() {
    let c = Constants::main_world();
    let mut p = People::stationary(0, 4_000, &c);
    p.girl_carry = 150;
    let (keep, new) = split(&p, 1);
    assert_eq!(keep.girl_carry, 150, "the keeper keeps the carry");
    assert_eq!(new.girl_carry, 0);
    let mut other = People::stationary(1, 50, &c);
    other.girl_carry = 120;
    let m = merge(&keep, &other);
    assert_eq!(m.girl_carry, 270, "carries add on a merge");

    // A carry above one girl never makes more girls than births: a year with 1 birth gives at most 1.
    let mut band = People::stationary(0, 30, &c);
    band.girl_carry = 400;
    for _ in 0..50 {
        let before = band.headcount();
        let out = band.step_year(ONE, &c);
        assert!(band.females[0] <= out.births);
        assert_eq!(band.females[0] + band.males[0], out.births);
        assert_eq!(band.headcount(), before + out.births - out.deaths);
    }

    // The carry is part of the state: same world, different carry, different fingerprint; and it
    // survives the snapshot bytes.
    let a = alone(People::stationary(0, 300, &c), c.clone());
    let mut b = a.clone();
    b.peoples[0].girl_carry = 7;
    assert_ne!(a.state_hash(), b.state_hash());
    assert_eq!(World::from_bytes(&b.to_bytes()).unwrap(), b);
}
