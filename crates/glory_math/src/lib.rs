//! GLORYLAND fixed-point maths.
//!
//! Every real number is an `i128` holding the value times [`ONE`] (10^12). The same code runs in the
//! engine, the `glory_feed` Solana program, the `verify` command and the browser, so it never uses
//! the processor's decimal maths and never reads anything outside its arguments.
//!
//! `exp`, `ln` and `pow` work internally at 10^18 so their answers are good to about 1e-12 before
//! they are cut back to 10^12. Every cut rounds toward zero, the same way on every machine.
#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]
// `as_chunks` is newer than the Rust that ships with Solana's program toolchain, which must build
// this crate too; `chunks_exact` works on both.
#![allow(clippy::chunks_exact_to_as_chunks)]

/// 1.0 in fixed point.
pub const ONE: i128 = 1_000_000_000_000;

/// 1.0 at the internal precision used by `exp`, `ln` and `pow` (10^18).
const S: i128 = 1_000_000_000_000_000_000;
/// S / ONE.
const UP: i128 = 1_000_000;
/// ln 2 at 10^18 (0.693147180559945309417...).
const LN2_S: i128 = 693_147_180_559_945_309;
/// sqrt 2 and 1/sqrt 2 at 10^18: the window `ln` brings its input into.
const SQRT2_S: u128 = 1_414_213_562_373_095_049;
const SQRT_HALF_S: u128 = 707_106_781_186_547_524;
/// Above this e^x does not fit the promise in `exp`'s doc.
const EXP_MAX: i128 = 40;
/// Below this e^x is under 10^-12 (e^-27.63 = 10^-12), so the answer is 0.
const EXP_MIN: i128 = -28;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathError {
    /// The result does not fit.
    Overflow,
    /// The input is outside the function's domain (division by zero, log of a non-positive number).
    Domain,
}

/// Full 256-bit product of two u128s, as (high, low).
fn mul_wide(a: u128, b: u128) -> (u128, u128) {
    const M: u128 = u64::MAX as u128;
    let (a1, a0) = (a >> 64, a & M);
    let (b1, b0) = (b >> 64, b & M);
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let mid = (p00 >> 64) + (p01 & M) + (p10 & M);
    let lo = (p00 & M) | (mid << 64);
    let hi = p11 + (p01 >> 64) + (p10 >> 64) + (mid >> 64);
    (hi, lo)
}

/// (hi, lo) / d, floor. `None` if the quotient does not fit in a u128.
fn div_wide(hi: u128, lo: u128, d: u128) -> Option<u128> {
    if hi == 0 {
        return Some(lo / d);
    }
    if hi >= d {
        return None;
    }
    // Schoolbook long division, one bit at a time. The remainder stays below d throughout.
    let mut r = hi;
    let mut q = 0u128;
    for i in (0..128).rev() {
        let carry = r >> 127;
        r = (r << 1) | ((lo >> i) & 1);
        q <<= 1;
        if carry == 1 || r >= d {
            r = r.wrapping_sub(d);
            q |= 1;
        }
    }
    Some(q)
}

/// a * b / c with a 256-bit middle, rounded toward zero. Any scale: the result has the scale of
/// a * b / c. `Domain` if c is 0, `Overflow` if the result does not fit in an i128.
pub fn mul_div(a: i128, b: i128, c: i128) -> Result<i128, MathError> {
    if c == 0 {
        return Err(MathError::Domain);
    }
    let negative = (a < 0) ^ (b < 0) ^ (c < 0);
    let (hi, lo) = mul_wide(a.unsigned_abs(), b.unsigned_abs());
    let q = div_wide(hi, lo, c.unsigned_abs()).ok_or(MathError::Overflow)?;
    if negative {
        if q == i128::MIN.unsigned_abs() {
            Ok(i128::MIN)
        } else {
            i128::try_from(q)
                .map(|v| -v)
                .map_err(|_| MathError::Overflow)
        }
    } else {
        i128::try_from(q).map_err(|_| MathError::Overflow)
    }
}

/// `a * b`, both fixed point. Rounds toward zero.
pub fn mul(a: i128, b: i128) -> Result<i128, MathError> {
    mul_div(a, b, ONE)
}

/// `a / b`, both fixed point. Rounds toward zero.
pub fn div(a: i128, b: i128) -> Result<i128, MathError> {
    mul_div(a, ONE, b)
}

/// Floor of the square root of a whole number.
pub fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    // Newton's method from a starting point at or above the root; it falls monotonically to the floor.
    let bits = 128 - n.leading_zeros();
    let mut x: u128 = 1u128 << bits.div_ceil(2);
    loop {
        let y = (x + n / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// e^y for y at 10^18, answer at 10^12.
fn exp_s(y: i128) -> Result<i128, MathError> {
    if y > EXP_MAX * S {
        return Err(MathError::Overflow);
    }
    if y < EXP_MIN * S {
        return Ok(0);
    }
    // y = k ln2 + r with |r| <= ln2 / 2, so e^y = 2^k e^r.
    let half = if y >= 0 { LN2_S / 2 } else { -LN2_S / 2 };
    let k = (y + half) / LN2_S;
    let r = y - k * LN2_S;
    // Taylor series for e^r at 10^18: |r| < 0.35, so about 20 terms reach zero.
    let mut sum = S;
    let mut term = S;
    let mut n: i128 = 1;
    loop {
        term = term * r / S / n;
        if term == 0 {
            break;
        }
        sum += term;
        n += 1;
    }
    // sum is in (0.7, 1.42) x 10^18 and k is in [-41, 58], so neither step below can overflow.
    let shift = u32::try_from(k.unsigned_abs()).map_err(|_| MathError::Overflow)?;
    if k >= 0 {
        Ok((sum << shift) / UP)
    } else {
        Ok(sum / (UP << shift))
    }
}

/// e^x. Returns 0 when the true value is below 10^-12; `Overflow` above x = 40.
pub fn exp(x: i128) -> Result<i128, MathError> {
    if x > EXP_MAX * ONE {
        return Err(MathError::Overflow);
    }
    if x < EXP_MIN * ONE {
        return Ok(0);
    }
    exp_s(x * UP)
}

/// ln x for x > 0 at 10^12, answer at 10^18.
fn ln_s(x: i128) -> Result<i128, MathError> {
    if x <= 0 {
        return Err(MathError::Domain);
    }
    // x = m 2^k with m in [1/sqrt2, sqrt2), so ln x = k ln2 + ln m.
    let mut m = x.unsigned_abs();
    let mut k: i128 = 0;
    const ROOM: u128 = u128::MAX / 1_000_000;
    while m > ROOM {
        m >>= 1;
        k += 1;
    }
    let mut m = m * 1_000_000;
    while m >= SQRT2_S {
        m >>= 1;
        k += 1;
    }
    while m < SQRT_HALF_S {
        m <<= 1;
        k -= 1;
    }
    let m = i128::try_from(m).map_err(|_| MathError::Overflow)?;
    // ln m = 2 atanh(z), z = (m - 1)/(m + 1), |z| < 0.172: 2(z + z^3/3 + z^5/5 + ...).
    let z = (m - S) * S / (m + S);
    let z2 = z * z / S;
    let mut term = z;
    let mut sum: i128 = 0;
    let mut n: i128 = 1;
    while term != 0 {
        sum += term / n;
        term = term * z2 / S;
        n += 2;
    }
    Ok(k * LN2_S + 2 * sum)
}

/// Natural log of x, for x > 0.
pub fn ln(x: i128) -> Result<i128, MathError> {
    Ok(ln_s(x)? / UP)
}

/// base^e for base >= 0. 0^e = 0 for e > 0, and 0^0 = 1.
pub fn pow(base: i128, e: i128) -> Result<i128, MathError> {
    if base < 0 {
        return Err(MathError::Domain);
    }
    if base == 0 {
        return match e {
            0 => Ok(ONE),
            e if e > 0 => Ok(0),
            _ => Err(MathError::Domain),
        };
    }
    if e == 0 {
        return Ok(ONE);
    }
    exp_s(mul_div(ln_s(base)?, e, ONE)?)
}

/// SHA-256 round constants (FIPS 180-4 section 4.2.2).
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 initial hash value (FIPS 180-4 section 5.3.3).
const H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

fn compress(h: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for (i, word) in block.chunks_exact(4).enumerate() {
        w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = hh
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        hh = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
        *slot = slot.wrapping_add(v);
    }
}

/// SHA-256 (FIPS 180-4) of `data`: the state fingerprint. Written here so the core has no outside
/// dependencies; checked against the NIST test vectors.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = H0;
    let mut blocks = data.chunks_exact(64);
    for block in &mut blocks {
        compress(&mut h, block);
    }
    // Padding: 0x80, zeros, then the length in bits as a big-endian u64; one or two final blocks.
    let rest = blocks.remainder();
    let mut tail = [0u8; 128];
    tail[..rest.len()].copy_from_slice(rest);
    tail[rest.len()] = 0x80;
    let end = if rest.len() < 56 { 64 } else { 128 };
    let bits = (data.len() as u64).wrapping_mul(8);
    tail[end - 8..end].copy_from_slice(&bits.to_be_bytes());
    for block in tail[..end].chunks_exact(64) {
        compress(&mut h, block);
    }
    let mut out = [0u8; 32];
    for (chunk, word) in out.chunks_exact_mut(4).zip(h) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    out
}
