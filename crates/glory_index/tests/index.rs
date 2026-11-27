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
