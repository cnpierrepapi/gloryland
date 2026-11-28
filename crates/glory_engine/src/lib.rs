//! GLORYLAND world engine.
//!
//! No dice (PLAN section 2a): every law is a pure function of public state and logged inputs, so the
//! same start and the same log give the same world, byte for byte, however the years are cut.
//! Whole-number maths only (via `glory_math`); unordered maps are banned because their order varies.
#![forbid(unsafe_code)]
#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]

pub mod food;
pub mod fork;
pub mod glacial;
pub mod log;
pub mod map;
pub mod orbit;
pub mod people;
pub mod siler;
pub mod sites;
pub mod world;

/// World year of the start: exactly 300,000 years before present (PLAN section 4).
pub const START_YEAR: i64 = -300_000;
