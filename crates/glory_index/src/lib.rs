//! GLORYLAND index (PLAN section 7a) and the feed record (section 6b).
//!
//! `index = 100 x sqrt(p) x sqrt(sqrt(f x s))`, where p, f and s are headcount, food security and
//! skill score each divided by its base. The engine runs this to drive the clock; the `glory_feed`
//! program runs the same code on the suppliers' raw parts. This crate holds no money and knows
//! nothing about what plugs into the feed.
#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]
// STUB (task 1): bodies panic until task 3 writes them. Remove this allow then.
#![allow(unused_variables)]

pub use glory_math::{MathError, ONE};

/// Version of the index formula. Stored in every feed record.
pub const FORMULA_VERSION: u16 = 1;

/// The clock's cap per update, in basis points (8%).
pub const CAP_BPS: u128 = 800;

/// The three raw parts a supplier posts for one people.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    /// Headcount, whole people.
    pub headcount: u64,
    /// Food security, fixed point (1.0 = exactly what the people needs).
    pub food: u128,
    /// Skill score, whole points.
    pub skills: u64,
}

/// The bases each part is divided by, all fixed point so a split or merge can rescale them exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bases {
    pub headcount: u128,
    pub food: u128,
    pub skills: u128,
}

impl Bases {
    /// Bases taken from a people's parts at the start, so the index starts at exactly 100.
    pub fn from_parts(parts: &Parts) -> Bases {
        unimplemented!("task 3")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexError {
    ZeroBase,
    Overflow,
}

/// The index, fixed point: 100 at the base is `100 * ONE`.
pub fn index(parts: &Parts, bases: &Bases) -> Result<u128, IndexError> {
    unimplemented!("task 3")
}

/// New bases for a split or merge, chosen so the event itself leaves the index flat:
/// `index(after, new_bases) == index(before, old_bases)`.
pub fn rebase(before: &Parts, old_bases: &Bases, after: &Parts) -> Result<Bases, IndexError> {
    unimplemented!("task 3")
}

/// Status of one index for one update (PLAN section 3).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Live = 0,
    /// Moved more than the cap even at the 1-year floor. The true value is published.
    Jump = 1,
    /// Bases rescaled for a split or merge.
    Rebased = 2,
    /// The people died out. Index 0, feed ends.
    Extinct = 3,
    /// Suppliers disagreed; nothing accepted for this update.
    Held = 4,
    /// The world stopped, announced ahead.
    Paused = 5,
}

/// Status from the previous and new index: `Extinct` at 0, `Jump` for a move of more than
/// `CAP_BPS` either way, otherwise `Live`. A move of exactly 8% is `Live`.
pub fn status_for(prev_index: u128, new_index: u128) -> Status {
    unimplemented!("task 3")
}

pub mod feed {
    //! The fixed, versioned on-chain layout of one feed update (PLAN section 6b). Little-endian.
    //! Changing the layout means a new `FEED_RECORD_VERSION`, never an edit to version 1.

    use super::{Bases, Parts, Status};

    pub const FEED_RECORD_VERSION: u8 = 1;
    pub const FEED_RECORD_LEN: usize = 232;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct FeedRecord {
        pub world_id: [u8; 32],
        pub people_id: u32,
        pub code_version: u32,
        pub formula_version: u16,
        pub update: u64,
        pub world_year: i64,
        pub years_covered: u32,
        pub parts: Parts,
        pub bases: Bases,
        pub index: u128,
        pub status: Status,
        pub state_fingerprint: [u8; 32],
        pub log_hash: [u8; 32],
        /// Unix time of the next prompt commit, so plug-ins can close their own entries before it.
        pub next_commit_unix: i64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum FeedError {
        Length,
        Version,
        Status,
    }

    impl FeedRecord {
        pub fn to_bytes(&self) -> [u8; FEED_RECORD_LEN] {
            unimplemented!("task 3")
        }
        pub fn from_bytes(bytes: &[u8]) -> Result<FeedRecord, FeedError> {
            unimplemented!("task 3")
        }
    }
}
