//! 6a tests (PLAN, session 4, his yes 28 Nov 2026): the orbit table.
//! The table is built by `dataprep/build_orbit.py` from `sources/`; the check files in `data/checks/` were
//! written by the same script's `checks` mode straight from the sources, and these tests read them with
//! their own parsers (whole-number for Laskar's text; floats only here, as a reference).

use glory_engine::START_YEAR;
use glory_engine::orbit::{
    FIRST_KYR, LAST_KYR, ORBIT_FILE_SHA256, Orbit, OrbitError, ROWS, orbit, orbit_bytes, pinned,
};
use std::fs;
use std::path::PathBuf;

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

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Decimal text ("0.1670236225492288D-01", "473.82535363891606", "-1.5e-3") to fixed point at 10^12,
/// rounded half to even, with whole numbers only.
fn fixed_from_text(s: &str) -> i128 {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let (mant, exp) = match s.find(['D', 'E', 'e']) {
        Some(i) => (&s[..i], s[i + 1..].parse::<i32>().unwrap()),
        None => (s, 0),
    };
    let (int_part, frac_part) = mant.split_once('.').unwrap_or((mant, ""));
    let digits = format!("{int_part}{frac_part}");
    let m: i128 = digits.parse().unwrap();
    let p = exp - i32::try_from(frac_part.len()).unwrap() + 12;
    let v = if p >= 0 {
        m * 10i128.pow(p.unsigned_abs())
    } else {
        let d = 10i128.pow(p.unsigned_abs());
        let (q, r) = (m / d, m % d);
        if 2 * r > d || (2 * r == d && q % 2 == 1) {
            q + 1
        } else {
            q
        }
    };
    if neg { -v } else { v }
}

fn float_from_text(s: &str) -> f64 {
    s.trim().replace('D', "E").parse().unwrap()
}

fn as_float(x: i128) -> f64 {
    // Test-only reference conversion.
    x as f64 / 1e12
}

/// Laskar's window file: (kyr, [e, obliquity, pibar] as text).
fn laskar_rows() -> Vec<(i64, [String; 3])> {
    let text = checks("la2004_window.txt");
    data_lines(&text)
        .iter()
        .map(|l| {
            let p: Vec<&str> = l.split_whitespace().collect();
            assert_eq!(p.len(), 4, "{l}");
            let (whole, frac) = p[0].split_once('.').unwrap();
            assert!(frac.chars().all(|c| c == '0'), "{l}");
            (
                whole.parse().unwrap(),
                [p[1].to_string(), p[2].to_string(), p[3].to_string()],
            )
        })
        .collect()
}

// ---- Test 1: the file is the pinned one ----

#[test]
fn the_orbit_file_is_the_pinned_one() {
    let bytes = orbit_bytes();
    assert_eq!(hex(&glory_math::sha256(bytes)), ORBIT_FILE_SHA256);
    assert!(pinned(bytes).is_ok());
    let mut changed = bytes.to_vec();
    let mid = changed.len() / 2;
    changed[mid] ^= 1;
    assert_eq!(pinned(&changed), Err(OrbitError::WrongFile));
    assert_eq!(
        Orbit::parse(&bytes[..bytes.len() - 1]),
        Err(OrbitError::BadLayout)
    );
    let rows = orbit().rows();
    assert_eq!(rows.len(), ROWS);
    assert_eq!(rows[0].kyr, FIRST_KYR);
    assert_eq!(rows[ROWS - 1].kyr, LAST_KYR);
    for w in rows.windows(2) {
        assert_eq!(w[1].kyr, w[0].kyr + 1);
    }
}

// ---- Test 2: Laskar's columns, exact ----

#[test]
fn raw_columns_equal_laskar_text_exactly() {
    let text_rows = laskar_rows();
    assert_eq!(text_rows.len(), ROWS);
    let o = orbit();
    for (kyr, [e, obl, pib]) in &text_rows {
        let r = o.row(*kyr).unwrap();
        assert_eq!(r.eccentricity, fixed_from_text(e), "e at {kyr}");
        assert_eq!(r.obliquity_rad, fixed_from_text(obl), "obliquity at {kyr}");
        assert_eq!(r.pibar_rad, fixed_from_text(pib), "pibar at {kyr}");
    }
}

#[test]
fn the_text_parser_rounds_half_to_even() {
    // Guards the reference itself.
    assert_eq!(fixed_from_text("0.0000000000005"), 0);
    assert_eq!(fixed_from_text("0.0000000000015"), 2);
    assert_eq!(fixed_from_text("0.00000000000150001"), 2);
    assert_eq!(fixed_from_text("-0.0000000000025"), -2);
    assert_eq!(fixed_from_text("0.1670236225492288D-01"), 16_702_362_255);
    assert_eq!(fixed_from_text("473.82535363891606"), 473_825_353_638_916);
    assert_eq!(fixed_from_text("1.5e-3"), 1_500_000_000);
}

// ---- Test 3: the derived columns ----

#[test]
fn derived_columns_match_a_float_reference() {
    let o = orbit();
    let mut worst = 0i128;
    for (kyr, [e, obl, pib]) in laskar_rows() {
        let (e, obl, pib) = (
            float_from_text(&e),
            float_from_text(&obl),
            float_from_text(&pib),
        );
        let r = o.row(kyr).unwrap();
        for (got, want) in [
            (r.obliquity_deg, obl.to_degrees()),
            (r.e_sin_w, e * pib.sin()),
            (r.e_cos_w, e * pib.cos()),
        ] {
            let want = (want * 1e12).round() as i128;
            worst = worst.max((got - want).abs());
        }
    }
    println!("derived columns: worst gap {worst} units of 1e-12");
    assert!(worst <= 1, "worst gap {worst} units");
}

// ---- Test 4: the convention, proven on Krapp's own orbit table (needs no engine code) ----

struct Krapp {
    /// (mean, std) for obl, esinpre, ecospre.
    norm: [(f64, f64); 3],
    kyr: Vec<i64>,
    /// [e, w deg, obliquity deg] at the time and one kyr older.
    bl91: Vec<[f64; 3]>,
    older: Vec<[f64; 3]>,
    stored: Vec<[f64; 3]>,
}

fn krapp() -> Krapp {
    let text = checks("krapp_orbit.csv");
    let mut norm = [(0.0, 0.0); 3];
    for l in text.lines().filter_map(|l| l.strip_prefix("# norm,")) {
        let p: Vec<&str> = l.split(',').collect();
        let i = match p[0] {
            "obl" => 0,
            "esinpre" => 1,
            "ecospre" => 2,
            other => panic!("unknown input {other}"),
        };
        norm[i] = (p[1].parse().unwrap(), p[2].parse().unwrap());
    }
    assert!(norm.iter().all(|(_, s)| *s > 0.0));
    let mut k = Krapp {
        norm,
        kyr: vec![],
        bl91: vec![],
        older: vec![],
        stored: vec![],
    };
    for l in data_lines(&text).iter().skip(1) {
        let p: Vec<&str> = l.split(',').collect();
        assert_eq!(p.len(), 10, "{l}");
        let f = |i: usize| -> f64 { p[i].parse().unwrap() };
        k.kyr.push(p[0].parse().unwrap());
        k.bl91.push([f(1), f(2), f(3)]);
        k.older.push([f(4), f(5), f(6)]);
        k.stored.push([f(7), f(8), f(9)]);
    }
    assert_eq!(k.kyr.len(), 72);
    k
}

/// Krapp's inputs from (e, w in degrees, obliquity in degrees): [obliquity, e sin w, e cos w].
fn krapp_inputs(e: f64, w_deg: f64, obl_deg: f64) -> [f64; 3] {
    let w = w_deg.to_radians();
    [obl_deg, e * w.sin(), e * w.cos()]
}

/// Largest gap per input after Krapp's normalisation (training mean/std) and centring (72-mean).
fn worst_gap(k: &Krapp, xs: &[[f64; 3]]) -> [f64; 3] {
    let mut out = [0.0; 3];
    for j in 0..3 {
        let (mean, std) = k.norm[j];
        let z: Vec<f64> = xs.iter().map(|x| (x[j] - mean) / std).collect();
        let zbar = z.iter().sum::<f64>() / z.len() as f64;
        out[j] = z
            .iter()
            .zip(&k.stored)
            .map(|(zi, s)| (zi - zbar - s[j]).abs())
            .fold(0.0, f64::max);
    }
    out
}

#[test]
fn krapp_convention_reproduces_his_stored_inputs() {
    let k = krapp();
    let given: Vec<[f64; 3]> = k
        .bl91
        .iter()
        .map(|r| krapp_inputs(r[0], r[1], r[2]))
        .collect();
    let plus_180: Vec<[f64; 3]> = k
        .bl91
        .iter()
        .map(|r| krapp_inputs(r[0], r[1] + 180.0, r[2]))
        .collect();
    let older: Vec<[f64; 3]> = k
        .older
        .iter()
        .map(|r| krapp_inputs(r[0], r[1], r[2]))
        .collect();
    let (g, p, o) = (
        worst_gap(&k, &given),
        worst_gap(&k, &plus_180),
        worst_gap(&k, &older),
    );
    println!("w as given {g:?}; w + 180 {p:?}; one kyr older {o:?}");
    assert!(g.iter().all(|x| *x <= 2e-7), "w as given: {g:?}");
    assert!(
        p[1] >= 0.5 && p[2] >= 0.5,
        "w + 180 should be far off: {p:?}"
    );
    assert!(
        o.iter().all(|x| *x >= 0.1),
        "one kyr older should be off: {o:?}"
    );
}

// ---- Test 5: the gap between Laskar and BL91 (decision D1), pinned ----

#[test]
fn laskar_table_stays_within_the_measured_d1_gap() {
    let k = krapp();
    let o = orbit();
    let ours: Vec<[f64; 3]> = k
        .kyr
        .iter()
        .map(|kyr| {
            let r = o.row(*kyr).unwrap();
            [
                as_float(r.obliquity_deg),
                as_float(r.e_sin_w),
                as_float(r.e_cos_w),
            ]
        })
        .collect();
    let g = worst_gap(&k, &ours);
    println!("Laskar vs Krapp's stored inputs (normalised units): {g:?}");
    // Measured 28 Nov 2026 (session 4) in float64: 0.0680, 0.0366, 0.0370.
    assert!(g.iter().all(|x| *x <= 0.07), "{g:?}");
}

// ---- Test 6: f is Talento & Ganopolski's published series ----

#[test]
fn forcing_is_talentos_published_f() {
    let text = checks("talento_f.txt");
    let lines = data_lines(&text);
    assert_eq!(lines.len(), ROWS);
    let o = orbit();
    for l in lines {
        let (kyr, v) = l.split_once(' ').unwrap();
        let kyr: i64 = kyr.parse().unwrap();
        let got = o.row(kyr).unwrap().forcing;
        assert!(
            (got - fixed_from_text(v)).abs() <= 1,
            "f at {kyr}: {got} vs {v}"
        );
    }
    // Hand-checked (builder rounding, exact binary value): f at -300 kyr and the mean over all rows.
    assert_eq!(o.row(-300).unwrap().forcing, 473_825_353_638_916);
    let sum: i128 = o.rows().iter().map(|r| r.forcing).sum();
    assert_eq!(o.forcing_mean(), sum / 2_000);
    assert_eq!(o.forcing_mean(), 494_270_560_684_204);
}

// ---- Test 7: a straight line between rows ----

#[test]
fn whole_kyr_years_return_their_row() {
    let o = orbit();
    for r in o.rows() {
        let a = o.at(r.kyr * 1_000).unwrap();
        assert_eq!(
            (
                a.eccentricity,
                a.obliquity_deg,
                a.e_sin_w,
                a.e_cos_w,
                a.forcing
            ),
            (
                r.eccentricity,
                r.obliquity_deg,
                r.e_sin_w,
                r.e_cos_w,
                r.forcing
            ),
            "kyr {}",
            r.kyr
        );
    }
}

#[test]
fn the_start_year_is_row_minus_300() {
    let o = orbit();
    let r = o.row(-300).unwrap();
    assert_eq!(r.eccentricity, 35_193_407_421);
    assert_eq!(o.at(START_YEAR).unwrap().eccentricity, r.eccentricity);
    assert_eq!(o.at(START_YEAR).unwrap().forcing, r.forcing);
}

#[test]
fn between_rows_is_a_straight_line_rounded_toward_zero() {
    let o = orbit();
    // Hand-worked: e at -300 kyr 35,193,407,421; at -299 kyr 34,891,184,635; 333 years on:
    // 35,193,407,421 + (-302,222,786 x 333 / 1,000) = 35,092,767,234 toward zero (floor gives ...233).
    assert_eq!(o.at(-299_667).unwrap().eccentricity, 35_092_767_234);
    for start in [-999_000i64, -300_000, -1_000, 0, 999_000] {
        for y in (start..start + 1_000).step_by(37) {
            let lo = o.row(y.div_euclid(1_000)).unwrap();
            let hi = o.row(y.div_euclid(1_000) + 1).unwrap();
            let k = i128::from(y.rem_euclid(1_000));
            let a = o.at(y).unwrap();
            for (got, x, z) in [
                (a.eccentricity, lo.eccentricity, hi.eccentricity),
                (a.obliquity_deg, lo.obliquity_deg, hi.obliquity_deg),
                (a.e_sin_w, lo.e_sin_w, hi.e_sin_w),
                (a.e_cos_w, lo.e_cos_w, hi.e_cos_w),
                (a.forcing, lo.forcing, hi.forcing),
            ] {
                assert_eq!(got, x + (z - x) * k / 1_000, "year {y}");
                assert!(got >= x.min(z) && got <= x.max(z), "year {y}");
            }
        }
    }
}

#[test]
fn years_outside_the_table_are_refused() {
    let o = orbit();
    assert_eq!(o.at(-999_001), Err(OrbitError::OutOfRange));
    assert_eq!(o.at(1_000_001), Err(OrbitError::OutOfRange));
    assert_eq!(o.at(i64::MIN), Err(OrbitError::OutOfRange));
    assert_eq!(o.at(i64::MAX), Err(OrbitError::OutOfRange));
    assert!(o.at(-999_000).is_ok());
    assert!(o.at(1_000_000).is_ok());
    assert_eq!(o.row(-1_000), Err(OrbitError::OutOfRange));
    assert_eq!(o.row(1_001), Err(OrbitError::OutOfRange));
}

#[test]
fn same_values_whichever_way_the_years_are_walked() {
    let o = orbit();
    let forward: Vec<_> = (-301_500..-298_500).map(|y| o.at(y).unwrap()).collect();
    let mut backward: Vec<_> = (-301_500..-298_500)
        .rev()
        .map(|y| o.at(y).unwrap())
        .collect();
    backward.reverse();
    assert_eq!(forward, backward);
}
