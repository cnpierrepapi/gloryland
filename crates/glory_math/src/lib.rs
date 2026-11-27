//! GLORYLAND fixed-point maths.
//!
//! Every real number is an `i128` holding the value times [`ONE`] (10^12). The same code runs in the
//! engine, the `glory_feed` Solana program, the `verify` command and the browser, so it never uses
//! the processor's decimal maths and never reads anything outside its arguments.
#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]
// STUB (task 1): every body below panics until task 2 writes it. Remove this allow then.
#![allow(unused_variables)]

/// 1.0 in fixed point.
pub const ONE: i128 = 1_000_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathError {
    /// The result does not fit.
    Overflow,
    /// The input is outside the function's domain (division by zero, log of a non-positive number).
    Domain,
}

/// `a * b`, both fixed point. Rounds toward zero.
pub fn mul(a: i128, b: i128) -> Result<i128, MathError> {
    unimplemented!("task 2")
}

/// `a / b`, both fixed point. Rounds toward zero.
pub fn div(a: i128, b: i128) -> Result<i128, MathError> {
    unimplemented!("task 2")
}

/// Floor of the square root of a whole number.
pub fn isqrt(n: u128) -> u128 {
    unimplemented!("task 2")
}

/// e^x. Returns 0 when the true value is below 10^-12; `Overflow` above x = 40.
pub fn exp(x: i128) -> Result<i128, MathError> {
    unimplemented!("task 2")
}

/// Natural log of x, for x > 0.
pub fn ln(x: i128) -> Result<i128, MathError> {
    unimplemented!("task 2")
}

/// base^e for base >= 0. 0^e = 0 for e > 0, and 0^0 = 1.
pub fn pow(base: i128, e: i128) -> Result<i128, MathError> {
    unimplemented!("task 2")
}

/// SHA-256 (FIPS 180-4) of `data`: the state fingerprint. Written here so the core has no outside
/// dependencies; checked against the NIST test vectors.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    unimplemented!("task 2")
}
