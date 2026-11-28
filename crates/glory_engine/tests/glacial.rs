//! 6b tests (PLAN, session 4, his yes 28 Nov 2026): ice volume, CO2 and temperature (Talento & Ganopolski 2021).
//! Check files in `data/checks/` were written by `dataprep/build_glacial_checks.py` straight from their OSF files.
//! Floats appear here only as the reference their runs are stored in.

use glory_engine::glacial::{
    FIRST_KYR, GlacialError, GlacialParams, GlacialState, GlacialStep, LAST_KYR, LAW_FROM_KYR,
    MBT_KYR, at, best, run, start_state,
};
use glory_engine::orbit::orbit;
use glory_math::ONE;
use std::fs;
use std::path::PathBuf;

/// Bounds for our run against theirs (MATLAB float64). Proposed from a whole-number emulation of the law
/// (session 4: worst of indices 10, 21, 27 was |v| 4.5e-10, |CO2| 6.6e-8 ppm, |T| 2.9e-9 C); the Rust run is
/// measured in step B before these are kept.
const BOUND_V: f64 = 1e-9;
const BOUND_CO2: f64 = 1e-6;
const BOUND_T: f64 = 1e-8;

fn checks(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/checks")
        .join(name);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn data_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .collect()
}

fn as_float(x: i128) -> f64 {
    x as f64 / 1e12
}

/// One accepted parameter set, from the fixed-point column of `talento_params.txt`.
fn params(index: u32) -> GlacialParams {
    let text = checks("talento_params.txt");
    let mut got = std::collections::BTreeMap::new();
    for l in data_lines(&text) {
        let p: Vec<&str> = l.split_whitespace().collect();
        assert_eq!(p.len(), 4, "{l}");
        if p[0].parse::<u32>().unwrap() == index {
            got.insert(p[1].to_string(), p[2].parse::<i128>().unwrap());
        }
    }
    assert_eq!(got.len(), 11, "index {index}");
    let g = |k: &str| got[k];
    GlacialParams {
        b: [g("b1"), g("b2"), g("b3"), g("b4"), g("b5"), g("b6")],
        c: [g("c1"), g("c2"), g("c3"), g("c4")],
        d1: g("d1"),
    }
}

/// Their stored run for one of the three indices in the file: (v, co2, T) per kyr -999..+1,000.
fn their_run(index: u32) -> Vec<[f64; 3]> {
    let col = match index {
        10 => 1,
        21 => 4,
        27 => 7,
        other => panic!("index {other} is not in talento_runs.txt"),
    };
    let text = checks("talento_runs.txt");
    let rows: Vec<[f64; 3]> = data_lines(&text)
        .iter()
        .enumerate()
        .map(|(j, l)| {
            let p: Vec<&str> = l.split_whitespace().collect();
            assert_eq!(p.len(), 10, "{l}");
            assert_eq!(p[0].parse::<i64>().unwrap(), j as i64 - 999);
            let f = |i: usize| -> f64 { p[i].parse().unwrap() };
            [f(col), f(col + 1), f(col + 2)]
        })
        .collect();
    assert_eq!(rows.len(), 2_000);
    rows
}

fn full_run(p: &GlacialParams) -> Vec<GlacialStep> {
    let steps = run(p, orbit(), LAST_KYR).unwrap();
    assert_eq!(steps.len(), 2_000);
    for (j, s) in steps.iter().enumerate() {
        assert_eq!(s.kyr, FIRST_KYR + j as i64);
    }
    steps
}

/// Our run against theirs: gaps within the bounds, the sign of dv the same at every step, every floor hit at
/// the same steps. Returns the worst gaps.
fn check_against_theirs(index: u32, p: &GlacialParams) -> [f64; 3] {
    let ours = full_run(p);
    let theirs = their_run(index);
    let mut worst = [0.0f64; 3];
    for (s, t) in ours.iter().zip(&theirs) {
        for (k, (a, b)) in [(s.v, t[0]), (s.co2, t[1]), (s.t, t[2])].iter().enumerate() {
            worst[k] = worst[k].max((as_float(*a) - b).abs());
        }
        if t[0] == 0.0 {
            assert_eq!(s.v, 0, "index {index}: their v is 0 at {} kyr", s.kyr);
        }
        if t[0] == 0.05 {
            assert_eq!(
                s.v, 50_000_000_000,
                "index {index}: their v is 0.05 at {} kyr",
                s.kyr
            );
        }
        if t[1] == 150.0 {
            assert_eq!(
                s.co2,
                150 * ONE,
                "index {index}: their CO2 is 150 at {} kyr",
                s.kyr
            );
        }
    }
    for j in 1..2_000 {
        let ours_sign = (ours[j].v - ours[j - 1].v).signum();
        let theirs_d = theirs[j][0] - theirs[j - 1][0];
        let theirs_sign = if theirs_d > 0.0 {
            1
        } else if theirs_d < 0.0 {
            -1
        } else {
            0
        };
        assert_eq!(
            ours_sign as i32, theirs_sign,
            "index {index}: dv sign differs at {} kyr",
            ours[j].kyr
        );
    }
    println!(
        "index {index}: worst |v| {:.3e} |CO2| {:.3e} |T| {:.3e}",
        worst[0], worst[1], worst[2]
    );
    assert!(worst[0] <= BOUND_V, "index {index}: v {:e}", worst[0]);
    assert!(worst[1] <= BOUND_CO2, "index {index}: CO2 {:e}", worst[1]);
    assert!(worst[2] <= BOUND_T, "index {index}: T {:e}", worst[2]);
    worst
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        sab += (x - ma) * (y - mb);
        saa += (x - ma) * (x - ma);
        sbb += (y - mb) * (y - mb);
    }
    sab / (saa * sbb).sqrt()
}

// ---- Test 1: the parameters ----

#[test]
fn the_parameters_are_their_best_solution() {
    let p = best();
    assert_eq!(p, params(10), "best() must equal index 10 of their file");
    // Table 2, Best Solution, at the precision the table prints (the code stores b2..b5 with their minus signs).
    let table: [(i128, f64, f64); 12] = [
        (p.b[0], 0.22, 0.005),
        (-p.b[1], 0.29, 0.005),
        (-p.b[2], 8e-4, 5e-5),
        (-p.b[3], 0.095, 0.0005),
        (-p.b[4], 0.18, 0.005),
        (p.b[5], 0.53, 0.005),
        (p.c[0], 17.28, 0.005),
        (p.c[1], -31.95, 0.005),
        (p.c[2], -120.0, 0.05),
        (p.c[3], 278.0, 0.0),
        (p.d1, -3.0, 0.0),
        (p.d2(), 5.56, 0.005),
    ];
    for (got, want, half) in table {
        assert!(
            (as_float(got) - want).abs() <= half,
            "{got} vs Table 2 {want}"
        );
    }
    assert_eq!(p.d2(), 5_555_555_555_555);
}

// ---- Tests 2 and 3: their runs, reproduced ----

#[test]
fn reproduces_their_best_run() {
    check_against_theirs(10, &best());
}

#[test]
fn reproduces_two_more_accepted_sets() {
    check_against_theirs(21, &params(21));
    check_against_theirs(27, &params(27));
}

#[test]
fn the_spin_up_is_theirs() {
    let steps = full_run(&best());
    for s in &steps[..30] {
        assert!(s.kyr < LAW_FROM_KYR);
        assert_eq!(
            (s.v, s.co2, s.t),
            (50_000_000_000, 300 * ONE, 0),
            "{} kyr",
            s.kyr
        );
    }
    assert_eq!(steps[30].kyr, LAW_FROM_KYR);
    assert_ne!((steps[30].co2, steps[30].t), (300 * ONE, 0));
    let init = GlacialState::initial().now();
    assert_eq!(
        (init.kyr, init.v, init.co2, init.t),
        (-970, 50_000_000_000, 300 * ONE, 0)
    );
}

// ---- Test 4: the start state ----

#[test]
fn the_start_state_is_the_run_at_minus_300() {
    let o = orbit();
    let steps = run(&best(), o, -300).unwrap();
    let s = start_state();
    assert_eq!(s.now(), *steps.last().unwrap());
    assert_eq!(s.now().kyr, -300);
    // Stepping one kyr at a time from the spin-up gives the same state, memory included.
    let mut walked = GlacialState::initial();
    while walked.now().kyr < -300 {
        walked.step(&best(), o).unwrap();
    }
    assert_eq!(walked, s);
    let t = their_run(10)[699];
    let now = s.now();
    assert!((as_float(now.v) - t[0]).abs() <= BOUND_V);
    assert!((as_float(now.co2) - t[1]).abs() <= BOUND_CO2);
    assert!((as_float(now.t) - t[2]).abs() <= BOUND_T);
    println!("start state: v {} CO2 {} T {}", now.v, now.co2, now.t);
    // Pinned from the Rust run, 28 Nov 2026 (session 4): v 0.283198961374, CO2 248.866127164248 ppm,
    // T -1.234481673703 C (their run: 0.2831989612, 248.8661272, -1.2344816727).
    assert_eq!(
        (now.v, now.co2, now.t),
        (283_198_961_374, 248_866_127_164_248, -1_234_481_673_703)
    );
}

// ---- Test 5: their check figures ----

#[test]
fn their_check_figures_hold() {
    let steps = full_run(&best());
    let text = checks("talento_paleo.txt");
    let rows: Vec<(i64, f64, f64)> = data_lines(&text)
        .iter()
        .map(|l| {
            let p: Vec<&str> = l.split_whitespace().collect();
            (
                p[0].parse().unwrap(),
                p[1].parse().unwrap(),
                p[2].parse().unwrap(),
            )
        })
        .collect();
    assert_eq!(rows.len(), 800);
    let v: Vec<f64> = rows
        .iter()
        .map(|r| as_float(steps[(r.0 + 999) as usize].v))
        .collect();
    let c: Vec<f64> = rows
        .iter()
        .map(|r| as_float(steps[(r.0 + 999) as usize].co2))
        .collect();
    let ice = pearson(&rows.iter().map(|r| r.1).collect::<Vec<_>>(), &v);
    let co2 = pearson(&rows.iter().map(|r| r.2).collect::<Vec<_>>(), &c);
    println!("ice correlation {ice:.10}, CO2 correlation {co2:.10}");
    // Their stored run gives 0.8619550725 and 0.6194368259 (the paper: 0.86 and 0.62).
    assert!((ice - 0.861_955_072_5).abs() <= 1e-6, "{ice}");
    assert!((co2 - 0.619_436_825_9).abs() <= 1e-6, "{co2}");
    // The paper's future (s.4.2): the last ice-free step before the next full glacial is +49 kyr, and v first
    // reaches 0.5 at +94 kyr (paper: about 50 and 90).
    let at_kyr = |k: i64| steps[(k + 999) as usize];
    let full = (1..=LAST_KYR).find(|k| at_kyr(*k).v >= ONE / 2).unwrap();
    assert_eq!(full, 94);
    let last_free = (1..full).rev().find(|k| at_kyr(*k).v == 0).unwrap();
    assert_eq!(last_free, 49);
    // Eq. 15 as their constraint code checks it: sum of v over 0..+20 kyr below 0.025 x 21.
    let sum: i128 = (0..=20).map(|k| at_kyr(k).v).sum();
    assert!(sum < 25_000_000_000 * 21, "{sum}");
}

// ---- Test 6: the limits ----

#[test]
fn the_limits_are_never_broken() {
    for p in [best(), params(21), params(27)] {
        for s in full_run(&p) {
            assert!(s.v >= 0, "{} kyr", s.kyr);
            if s.kyr < MBT_KYR {
                assert!(s.v >= 50_000_000_000, "{} kyr", s.kyr);
            }
            assert!(s.co2 >= 150 * ONE, "{} kyr", s.kyr);
        }
    }
}

// ---- Test 7: a straight line per year, and the range ----

#[test]
fn whole_kyr_years_return_their_step() {
    let steps = full_run(&best());
    for s in &steps {
        let a = at(&steps, s.kyr * 1_000).unwrap();
        assert_eq!((a.v, a.co2, a.t), (s.v, s.co2, s.t), "{} kyr", s.kyr);
    }
}

#[test]
fn between_steps_is_a_straight_line_rounded_toward_zero() {
    let steps = full_run(&best());
    // Hand-worked, 333 years after -300 kyr (steps -300 and -299 pinned from the Rust run):
    // v   283,198,961,374 + 35,778,695,349 x 333 / 1,000 = 295,113,266,925
    // CO2 248,866,127,164,248 - 5,227,686,706,321 x 333 / 1,000 = 247,125,307,491,044 (floor: ...043)
    // T   -1,234,481,673,703 - 230,148,564,407 x 333 / 1,000 = -1,311,121,145,650 (floor: ...651)
    let (lo, hi) = (steps[699], steps[700]);
    assert_eq!(
        (lo.kyr, lo.v, lo.co2, lo.t),
        (
            -300,
            283_198_961_374,
            248_866_127_164_248,
            -1_234_481_673_703
        )
    );
    assert_eq!(
        (hi.kyr, hi.v, hi.co2, hi.t),
        (
            -299,
            318_977_656_723,
            243_638_440_457_927,
            -1_464_630_238_110
        )
    );
    let a = at(&steps, -299_667).unwrap();
    assert_eq!(
        (a.v, a.co2, a.t),
        (295_113_266_925, 247_125_307_491_044, -1_311_121_145_650)
    );
    for start in [-999_000i64, -410_000, -300_000, -1_000, 0, 94_000, 999_000] {
        for y in (start..start + 1_000).step_by(37) {
            let lo = steps[(y.div_euclid(1_000) + 999) as usize];
            let hi = steps[(y.div_euclid(1_000) + 1_000) as usize];
            let k = i128::from(y.rem_euclid(1_000));
            let a = at(&steps, y).unwrap();
            for (got, x, z) in [
                (a.v, lo.v, hi.v),
                (a.co2, lo.co2, hi.co2),
                (a.t, lo.t, hi.t),
            ] {
                assert_eq!(got, x + (z - x) * k / 1_000, "year {y}");
                assert!(got >= x.min(z) && got <= x.max(z), "year {y}");
            }
        }
    }
}

#[test]
fn same_values_whichever_way_the_years_are_walked() {
    let steps = full_run(&best());
    let forward: Vec<_> = (-301_500..-298_500)
        .map(|y| at(&steps, y).unwrap())
        .collect();
    let mut backward: Vec<_> = (-301_500..-298_500)
        .rev()
        .map(|y| at(&steps, y).unwrap())
        .collect();
    backward.reverse();
    assert_eq!(forward, backward);
}

#[test]
fn outside_the_range_is_refused() {
    let o = orbit();
    let steps = full_run(&best());
    assert_eq!(at(&steps, -999_001), Err(GlacialError::OutOfRange));
    assert_eq!(at(&steps, 1_000_001), Err(GlacialError::OutOfRange));
    assert_eq!(at(&steps, i64::MIN), Err(GlacialError::OutOfRange));
    assert!(at(&steps, 1_000_000).is_ok());
    // A list that stops early, or does not start at -999, can't answer.
    let short = run(&best(), o, -300).unwrap();
    assert!(at(&short, -300_000).is_ok());
    assert_eq!(at(&short, -299_999), Err(GlacialError::OutOfRange));
    assert_eq!(at(&steps[1..], -300_000), Err(GlacialError::OutOfRange));
    assert_eq!(run(&best(), o, LAST_KYR + 1), Err(GlacialError::OutOfRange));
    assert_eq!(
        run(&best(), o, FIRST_KYR - 1),
        Err(GlacialError::OutOfRange)
    );
    let mut end = start_state();
    while end.now().kyr < LAST_KYR {
        end.step(&best(), o).unwrap();
    }
    assert_eq!(end.step(&best(), o), Err(GlacialError::OutOfRange));
}
