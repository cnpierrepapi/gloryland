//! Tests for the fixed-point maths. Test code may use floats: they are the reference the whole-number
//! code is checked against. The library itself is built with float maths denied.

use glory_math::*;

const ONE_F: f64 = 1e12;

fn fx(x: f64) -> i128 {
    (x * ONE_F).round() as i128
}
fn fl(x: i128) -> f64 {
    x as f64 / ONE_F
}

#[test]
fn isqrt_is_the_exact_floor_for_small_numbers() {
    for n in 0u128..=10_000 {
        let r = isqrt(n);
        assert!(r * r <= n && (r + 1) * (r + 1) > n, "n={n} r={r}");
    }
}

#[test]
fn isqrt_edges() {
    assert_eq!(isqrt(u128::MAX), u64::MAX as u128);
    for k in [
        1u128,
        2,
        3,
        1_000_000_007,
        u32::MAX as u128,
        (u64::MAX as u128) - 1,
        u64::MAX as u128,
    ] {
        assert_eq!(isqrt(k * k), k, "k={k}");
        if k > 1 {
            assert_eq!(isqrt(k * k - 1), k - 1, "k*k-1, k={k}");
        }
    }
}

#[test]
fn mul_and_div_basics() {
    assert_eq!(mul(3 * ONE, 2 * ONE), Ok(6 * ONE));
    assert_eq!(mul(ONE / 2, ONE / 2), Ok(ONE / 4));
    assert_eq!(mul(-3 * ONE, ONE / 2), Ok(-3 * ONE / 2));
    assert_eq!(div(ONE, 3 * ONE), Ok(333_333_333_333));
    assert_eq!(div(-ONE, 3 * ONE), Ok(-333_333_333_333));
    assert_eq!(div(ONE, 0), Err(MathError::Domain));
    assert_eq!(mul(i128::MAX, 2 * ONE), Err(MathError::Overflow));
    assert_eq!(div(i128::MAX, ONE / 1000), Err(MathError::Overflow));
}

#[test]
fn exp_exact_points() {
    assert_eq!(exp(0), Ok(ONE));
    assert_eq!(exp(41 * ONE), Err(MathError::Overflow));
    assert_eq!(exp(-80 * ONE), Ok(0));
}

#[test]
fn exp_matches_reference() {
    let mut x = -30.0f64;
    while x <= 30.0 {
        let q = fx(x);
        let got = fl(exp(q).unwrap());
        let want = fl(q).exp();
        assert!(
            (got - want).abs() <= want * 1e-9 + 2e-12,
            "x={x} got={got} want={want}"
        );
        x += 0.0137;
    }
}

#[test]
fn ln_exact_points() {
    assert_eq!(ln(ONE), Ok(0));
    assert_eq!(ln(0), Err(MathError::Domain));
    assert_eq!(ln(-ONE), Err(MathError::Domain));
}

#[test]
fn ln_matches_reference() {
    let mut x = 1e-6f64;
    while x <= 1e6 {
        let q = fx(x);
        let got = fl(ln(q).unwrap());
        let want = fl(q).ln();
        assert!((got - want).abs() <= 1e-10, "x={x} got={got} want={want}");
        x *= 1.07;
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn sha256_matches_the_nist_vectors() {
    assert_eq!(
        hex(&sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hex(&sha256(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        )),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(
        hex(&sha256(&vec![b'a'; 1_000_000])),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn sha256_block_edges() {
    // Padding edge cases: 55, 56 and 64 bytes straddle the one-block / two-block boundary.
    for n in [55usize, 56, 63, 64, 65, 119, 120] {
        let a = sha256(&vec![0x61; n]);
        let b = sha256(&vec![0x61; n + 1]);
        assert_ne!(a, b, "n={n}");
    }
    assert_eq!(
        hex(&sha256(&[0x61; 56])),
        "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a"
    );
}

#[test]
fn pow_exact_points() {
    assert_eq!(pow(ONE, 7 * ONE / 10), Ok(ONE));
    assert_eq!(pow(0, ONE / 2), Ok(0));
    assert_eq!(pow(0, 0), Ok(ONE));
    assert_eq!(pow(-ONE, ONE), Err(MathError::Domain));
}

#[test]
fn pow_matches_reference_for_the_people_law_exponents() {
    for e in [0.25f64, 0.5, 0.7, 1.5, 2.0] {
        let mut b = 0.05f64;
        while b <= 3.0 {
            let qb = fx(b);
            let got = fl(pow(qb, fx(e)).unwrap());
            let want = fl(qb).powf(e);
            assert!(
                (got - want).abs() <= want * 1e-9 + 2e-12,
                "b={b} e={e} got={got} want={want}"
            );
            b += 0.0173;
        }
    }
}

#[test]
fn mul_div_keeps_the_full_middle() {
    // i128::MAX * 3 does not fit in an i128; the 256-bit middle must carry it.
    assert_eq!(mul_div(i128::MAX, 3, 3), Ok(i128::MAX));
    assert_eq!(mul_div(i128::MIN, 5, 5), Ok(i128::MIN));
    assert_eq!(
        mul_div(10i128.pow(30), 10i128.pow(30), 10i128.pow(24)),
        Ok(10i128.pow(36))
    );
    assert_eq!(mul_div(-7, 2, 3), Ok(-4), "rounds toward zero");
    assert_eq!(mul_div(7, -2, 3), Ok(-4), "rounds toward zero");
    assert_eq!(mul_div(1, 1, 0), Err(MathError::Domain));
    assert_eq!(mul_div(i128::MAX, 2, 1), Err(MathError::Overflow));
}
