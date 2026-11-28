//! Index and feed record tests (PLAN test 1 and the feed layout).

use glory_index::feed::*;
use glory_index::*;

const ONE_F: f64 = 1e12;

fn fx(x: f64) -> u128 {
    (x * ONE_F).round() as u128
}
fn fl(x: u128) -> f64 {
    x as f64 / ONE_F
}
fn parts(headcount: u64, food: f64, skills: u64) -> Parts {
    Parts {
        headcount,
        food: fx(food),
        skills,
    }
}
fn float_index(p: &Parts, b: &Parts) -> f64 {
    let pr = p.headcount as f64 / b.headcount as f64;
    let fr = fl(p.food) / fl(b.food);
    let sr = p.skills as f64 / b.skills as f64;
    100.0 * pr.sqrt() * (fr * sr).sqrt().sqrt()
}
fn close(got: u128, want: f64) -> bool {
    (fl(got) - want).abs() <= want * 1e-9 + 1e-11
}

#[test]
fn index_is_exactly_100_at_the_base() {
    for p in [
        parts(1, 1.0, 1),
        parts(1500, 1.37, 12),
        parts(25, 0.4, 3),
        parts(9_000_000, 2.9, 480),
    ] {
        assert_eq!(
            index(&p, &Bases::from_parts(&p)),
            Ok(100 * ONE as u128),
            "{p:?}"
        );
    }
}

#[test]
fn ten_percent_fewer_people_moves_it_about_five_percent() {
    let base = parts(1000, 1.0, 10);
    let got = index(&parts(900, 1.0, 10), &Bases::from_parts(&base)).unwrap();
    let want = 100.0 * 0.9f64.sqrt(); // 94.868...
    assert!(close(got, want), "got {} want {want}", fl(got));
}

#[test]
fn matches_the_float_reference_across_the_range() {
    let base = parts(1000, 1.0, 10);
    let b = Bases::from_parts(&base);
    let mut h = 1u64;
    while h <= 1_000_000 {
        let mut f = 0.05;
        while f <= 5.0 {
            for s in [1u64, 3, 10, 47, 500] {
                let p = parts(h, f, s);
                let got = index(&p, &b).unwrap();
                let want = float_index(&p, &base);
                assert!(close(got, want), "{p:?} got {} want {want}", fl(got));
            }
            f *= 1.9;
        }
        h = h * 3 + 1;
    }
}

#[test]
fn any_zero_part_gives_zero() {
    let b = Bases::from_parts(&parts(1000, 1.0, 10));
    assert_eq!(index(&parts(0, 1.0, 10), &b), Ok(0));
    assert_eq!(index(&parts(1000, 0.0, 10), &b), Ok(0));
    assert_eq!(index(&parts(1000, 1.0, 0), &b), Ok(0));
}

#[test]
fn a_zero_base_is_an_error() {
    let b = Bases {
        headcount: 0,
        food: ONE as u128,
        skills: ONE as u128,
    };
    assert_eq!(index(&parts(10, 1.0, 1), &b), Err(IndexError::ZeroBase));
}

#[test]
fn rebase_leaves_the_index_flat() {
    // A people that has drifted from its base splits: the keeper takes 600 of 1000, food per head
    // shifts a little and it keeps its skills.
    let start = parts(800, 1.2, 8);
    let old = Bases::from_parts(&start);
    let before = parts(1000, 1.1, 11);
    let after = parts(600, 1.05, 11);
    let idx_before = index(&before, &old).unwrap();
    let new = rebase(&before, &old, &after).unwrap();
    let idx_after = index(&after, &new).unwrap();
    assert!(
        close(idx_after, fl(idx_before)),
        "before {} after {}",
        fl(idx_before),
        fl(idx_after)
    );
    assert_ne!(
        idx_before,
        100 * ONE as u128,
        "test must start away from 100"
    );
}

#[test]
fn status_rules() {
    let p = 100 * ONE as u128;
    assert_eq!(
        status_for(p, 108 * ONE as u128),
        Status::Live,
        "exactly +8% is live"
    );
    assert_eq!(
        status_for(p, 92 * ONE as u128),
        Status::Live,
        "exactly -8% is live"
    );
    assert_eq!(status_for(p, 108 * ONE as u128 + 1), Status::Jump);
    assert_eq!(status_for(p, 92 * ONE as u128 - 1), Status::Jump);
    assert_eq!(status_for(p, 0), Status::Extinct);
    assert_eq!(status_for(p, p), Status::Live);
}

fn sample() -> FeedRecord {
    FeedRecord {
        world_id: [7; 32],
        people_id: 0x0102_0304,
        code_version: 3,
        formula_version: FORMULA_VERSION,
        update: 42,
        world_year: -299_700,
        years_covered: 300,
        parts: parts(1234, 1.25, 9),
        bases: Bases::from_parts(&parts(1000, 1.0, 8)),
        index: 106 * ONE as u128,
        status: Status::Jump,
        state_fingerprint: [0xAB; 32],
        log_hash: [0xCD; 32],
        next_commit_unix: 1_795_000_000,
    }
}

#[test]
fn record_round_trips_at_a_fixed_size() {
    let r = sample();
    let b = r.to_bytes();
    assert_eq!(FEED_RECORD_LEN, 232);
    assert_eq!(b.len(), FEED_RECORD_LEN);
    assert_eq!(b[0], FEED_RECORD_VERSION);
    assert_eq!(FeedRecord::from_bytes(&b), Ok(r));
}

#[test]
fn record_field_offsets_never_move() {
    let b = sample().to_bytes();
    assert_eq!(&b[1..33], &[7u8; 32]);
    assert_eq!(&b[33..37], &0x0102_0304u32.to_le_bytes());
    assert_eq!(&b[37..41], &3u32.to_le_bytes());
    assert_eq!(&b[41..43], &FORMULA_VERSION.to_le_bytes());
    assert_eq!(&b[43..51], &42u64.to_le_bytes());
    assert_eq!(&b[51..59], &(-299_700i64).to_le_bytes());
    assert_eq!(&b[59..63], &300u32.to_le_bytes());
    assert_eq!(&b[63..71], &1234u64.to_le_bytes());
    assert_eq!(&b[71..87], &fx(1.25).to_le_bytes());
    assert_eq!(&b[87..95], &9u64.to_le_bytes());
    assert_eq!(&b[143..159], &(106 * ONE as u128).to_le_bytes());
    assert_eq!(b[159], Status::Jump as u8);
    assert_eq!(&b[160..192], &[0xAB; 32]);
    assert_eq!(&b[192..224], &[0xCD; 32]);
    assert_eq!(&b[224..232], &1_795_000_000i64.to_le_bytes());
}

#[test]
fn record_rejects_bad_bytes() {
    let b = sample().to_bytes();
    assert_eq!(FeedRecord::from_bytes(&b[..231]), Err(FeedError::Length));
    let mut v = b;
    v[0] = 99;
    assert_eq!(FeedRecord::from_bytes(&v), Err(FeedError::Version));
    let mut s = b;
    s[159] = 9;
    assert_eq!(FeedRecord::from_bytes(&s), Err(FeedError::Status));
}

// ---- Session 2, task 2: merge rebase with zero parts; accuracy after awkward bases ----

fn float_index_b(p: &Parts, b: &Bases) -> f64 {
    let pr = p.headcount as f64 / fl(b.headcount);
    let fr = fl(p.food) / fl(b.food);
    let sr = p.skills as f64 / fl(b.skills);
    100.0 * pr.sqrt() * (fr * sr).sqrt().sqrt()
}

/// Each base moved by exactly its own part's change (after / before).
fn scaled_by_own_change(old: u128, new: u128, before: f64, after: f64) -> bool {
    let want = fl(old) * after / before;
    (fl(new) - want).abs() <= want * 1e-12 + 1e-12
}

#[test]
fn merge_rebase_is_flat_and_zero_parts_keep_their_base() {
    // A keeper that has drifted from its base absorbs a bigger people: headcount 1000 -> 3413,
    // food security falls, skills are pooled.
    let old = Bases::from_parts(&parts(800, 1.2, 8));
    let before = parts(1000, 1.1, 11);
    let after = parts(3413, 0.93, 26);
    let new = rebase(&before, &old, &after).unwrap();
    let (i0, i1) = (index(&before, &old).unwrap(), index(&after, &new).unwrap());
    assert_ne!(i0, 100 * ONE as u128, "test must start away from 100");
    assert!(
        close(i1, fl(i0)),
        "merge: before {} after {}",
        fl(i0),
        fl(i1)
    );
    assert!(scaled_by_own_change(
        old.headcount,
        new.headcount,
        1000.0,
        3413.0
    ));
    assert!(scaled_by_own_change(old.food, new.food, 1.1, 0.93));
    assert!(scaled_by_own_change(old.skills, new.skills, 11.0, 26.0));

    // A part that is zero BEFORE the merge: the index before is 0, that base is kept, the other
    // two are rescaled, and the index after is the honest value on those bases (not an error).
    let before = parts(1000, 1.1, 0);
    let new = rebase(&before, &old, &after).unwrap();
    assert_eq!(index(&before, &old), Ok(0));
    assert_eq!(new.skills, old.skills, "zero before keeps the skills base");
    assert!(scaled_by_own_change(
        old.headcount,
        new.headcount,
        1000.0,
        3413.0
    ));
    assert!(scaled_by_own_change(old.food, new.food, 1.1, 0.93));
    let got = index(&after, &new).unwrap();
    assert!(got > 0);
    assert!(close(got, float_index_b(&after, &new)), "got {}", fl(got));

    // A part that is zero AFTER the merge: that base is kept, the index after is 0, no error.
    let before = parts(1000, 1.1, 11);
    let after_zero = parts(3413, 0.0, 26);
    let new = rebase(&before, &old, &after_zero).unwrap();
    assert_eq!(new.food, old.food, "zero after keeps the food base");
    assert!(scaled_by_own_change(old.skills, new.skills, 11.0, 26.0));
    assert_eq!(index(&after_zero, &new), Ok(0));

    // Zero on both sides: kept, and still no error.
    let new = rebase(&parts(1000, 0.0, 11), &old, &after_zero).unwrap();
    assert_eq!(new.food, old.food);

    // A zero old base is refused, as in `index`.
    let bad = Bases { food: 0, ..old };
    assert_eq!(rebase(&before, &bad, &after), Err(IndexError::ZeroBase));
}

#[test]
fn index_stays_accurate_after_awkward_bases() {
    // 1. Bases left odd by a chain of splits and merges. States alternate: an event (rebase)
    //    from state 2k to 2k+1, then ordinary drift (no rebase) from 2k+1 to 2k+2.
    let states = [
        parts(1500, 1.0, 12),
        parts(1500, 1.0, 12),
        parts(1733, 1.07, 13),
        parts(743, 1.13, 13),
        parts(811, 1.01, 14),
        parts(2911, 0.97, 29),
        parts(2999, 0.989, 29),
        parts(1249, 1.003, 29),
        parts(1301, 0.95, 30),
        parts(7, 0.61, 2),
        parts(9, 0.77, 2),
        parts(5003, 1.29, 31),
        parts(5101, 1.31, 33),
        parts(2, 0.5, 1),
        parts(3, 0.55, 1),
        parts(99_991, 2.71, 487),
        parts(104_729, 2.6, 491),
        parts(31, 0.333, 3),
    ];
    let mut bases = Bases::from_parts(&states[0]);
    let mut k = 0;
    while k + 1 < states.len() {
        let (before, after) = (&states[k], &states[k + 1]);
        let i0 = index(before, &bases).unwrap();
        bases = rebase(before, &bases, after).unwrap();
        let i1 = index(after, &bases).unwrap();
        assert!(
            close(i1, fl(i0)),
            "event {k}: before {} after {}",
            fl(i0),
            fl(i1)
        );
        assert!(
            close(i1, float_index_b(after, &bases)),
            "event {k}: got {} reference {}",
            fl(i1),
            float_index_b(after, &bases)
        );
        k += 2;
    }
    let chained = bases;

    // 2. Hand-set awkward bases: primes, fractions of a person, the smallest food unit, and
    //    Earth-sized bases.
    let o = ONE as u128;
    let awkward = [
        chained,
        Bases {
            headcount: 7_919 * o + 13,
            food: 1_000_000_007,
            skills: 104_729 * o + 1,
        },
        Bases {
            headcount: 370_000_000_001,
            food: 1,
            skills: 3 * o / 7,
        },
        Bases {
            headcount: 8_000_000_000 * o,
            food: 1_000_000 * o,
            skills: 1_000_000_000 * o,
        },
    ];

    // 3. Sweep parts across them, keeping every ratio within 1e-6 .. 1e6 of its base.
    //    Precision (measured 28 Nov, worst cases in PLAN):
    //    - every part at least 1e-4 of its base: within 1e-9 of the value (measured worst 2.2e-10);
    //    - smallest part 1e-6 .. 1e-4 of its base: within 2e-8 of the value (measured worst 1.1e-8).
    //    The error follows the smallest part, not the size of the index, so there is no absolute
    //    escape.
    let heads = [1u64, 3, 17, 1000, 999_983, 50_000_000, 8_000_000_000];
    let foods = [
        1u128,
        7,
        1_000,
        1_000_000,
        o * 3 / 10,
        o,
        o * 29 / 10,
        1_000 * o,
        1_000_000 * o,
    ];
    let skills = [1u64, 7, 500, 100_000, 1_000_000_000];
    let in_range = |r: f64| (1e-6..=1e6).contains(&r);
    let (mut checked, mut strict) = (0, 0);
    for b in &awkward {
        for &h in &heads {
            for &f in &foods {
                for &s in &skills {
                    let p = Parts {
                        headcount: h,
                        food: f,
                        skills: s,
                    };
                    let ratios = [
                        h as f64 / fl(b.headcount),
                        fl(f) / fl(b.food),
                        s as f64 / fl(b.skills),
                    ];
                    if !ratios.iter().all(|&r| in_range(r)) {
                        continue;
                    }
                    let got = index(&p, b).unwrap();
                    let want = float_index_b(&p, b);
                    let err = (fl(got) - want).abs();
                    assert!(
                        err <= want * 2e-8,
                        "{p:?} on {b:?}: got {} want {want}",
                        fl(got)
                    );
                    checked += 1;
                    if ratios.iter().all(|&r| r >= 1e-4) {
                        assert!(
                            err <= want * 1e-9,
                            "strict: {p:?} on {b:?}: got {} want {want}",
                            fl(got)
                        );
                        strict += 1;
                    }
                }
            }
        }
    }
    assert!(checked >= 300, "sweep too thin: {checked} cases");
    assert!(strict >= 200, "strict sweep too thin: {strict} cases");
}

// ---- Session 3: the ok range and the Overflow range, pinned ----
// The compute sweep (reports/GLORYLAND compute sweep 2026-11-28.md) ran these same edges on Solana and
// got the same results there. The feed program needs to know where `Ok` ends and `Overflow` begins.

#[test]
fn every_ratio_from_1e_minus_6_to_1e6_is_ok_and_accurate() {
    let o = ONE as u128;
    let m = 1_000_000u128;
    // Bases chosen so whole-number parts can sit at 1e-6 of them.
    let b = Bases {
        headcount: m * o,
        food: o,
        skills: m * o,
    };
    // (part, ratio) for each of 1e-6, 1, 1e6.
    let counts = [(1u64, 1e-6), (1_000_000, 1.0), (1_000_000_000_000, 1e6)];
    let foods = [(m, 1e-6), (o, 1.0), (m * o, 1e6)];
    let mut n = 0;
    for &(h, rh) in &counts {
        for &(f, rf) in &foods {
            for &(s, rs) in &counts {
                let p = Parts {
                    headcount: h,
                    food: f,
                    skills: s,
                };
                let got = index(&p, &b).unwrap_or_else(|e| panic!("{p:?}: {e:?}"));
                let want = float_index_b(&p, &b);
                // Measured bands (session 2): 1e-9 when every part is >= 1e-4 of its base, 2e-8 below.
                let tol = if [rh, rf, rs].iter().all(|&r| r >= 1e-4) {
                    1e-9
                } else {
                    2e-8
                };
                assert!(
                    (fl(got) - want).abs() <= want * tol,
                    "{p:?}: got {} want {want}",
                    fl(got)
                );
                n += 1;
            }
        }
    }
    assert_eq!(n, 27);
}

#[test]
fn past_the_range_is_overflow_never_a_wrong_value() {
    let o = ONE as u128;
    let unit = Bases {
        headcount: o,
        food: o,
        skills: o,
    };
    let raw_one = Bases {
        headcount: 1,
        food: 1,
        skills: 1,
    };
    let t = 1_000_000_000_000u64;
    let overflow = [
        // Every part at 1e12 of a 1.0 base.
        (
            Parts {
                headcount: t,
                food: t as u128 * o,
                skills: t,
            },
            unit,
        ),
        // Headcount at the u64 limit on a 1.0 base.
        (
            Parts {
                headcount: u64::MAX,
                food: o,
                skills: 1,
            },
            unit,
        ),
        // Food at the u128 limit.
        (
            Parts {
                headcount: 1,
                food: u128::MAX,
                skills: 1,
            },
            unit,
        ),
        // Food at the i128 limit on bases of one raw unit.
        (
            Parts {
                headcount: 1,
                food: i128::MAX as u128,
                skills: 1,
            },
            raw_one,
        ),
    ];
    for (p, b) in &overflow {
        assert_eq!(index(p, b), Err(IndexError::Overflow), "{p:?} on {b:?}");
    }

    // Big but in range: parts exactly at bases at the u64 limit give exactly 100.
    let big = u64::MAX as u128 * o;
    let at_base = Parts {
        headcount: u64::MAX,
        food: big,
        skills: u64::MAX,
    };
    let big_b = Bases {
        headcount: big,
        food: big,
        skills: big,
    };
    assert_eq!(index(&at_base, &big_b), Ok(100 * o));

    // Zero parts give 0; a zero base is its own error.
    let zero = Parts {
        headcount: 0,
        food: 0,
        skills: 0,
    };
    assert_eq!(index(&zero, &unit), Ok(0));
    let one = Parts {
        headcount: 1,
        food: 1,
        skills: 1,
    };
    assert_eq!(
        index(&one, &Bases { food: 0, ..unit }),
        Err(IndexError::ZeroBase)
    );

    // Rebase: growing bases already at the i128 limit is Overflow, not a wrapped or capped base.
    let max_b = Bases {
        headcount: i128::MAX as u128,
        food: i128::MAX as u128,
        skills: i128::MAX as u128,
    };
    let two = Parts {
        headcount: 2,
        food: 2,
        skills: 2,
    };
    assert_eq!(rebase(&one, &max_b, &two), Err(IndexError::Overflow));
}
