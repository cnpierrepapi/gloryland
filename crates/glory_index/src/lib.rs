//! GLORYLAND index (PLAN section 7a) and the feed record (section 6b).
//!
//! `index = 100 x sqrt(p) x sqrt(sqrt(f x s))`, where p, f and s are headcount, food security and
//! skill score each divided by its base. The engine runs this to drive the clock; the `glory_feed`
//! program runs the same code on the suppliers' raw parts. This crate holds no money and knows
//! nothing about what plugs into the feed.
//!
//! Whole numbers only: each root is the floor square root of a ratio held at 10^24, so the index is
//! exactly 100 at the base. Elsewhere (measured, see the tests): with every part at least 1e-4 of
//! its base it is within 1e-9 of the exact value (worst seen 2.2e-10); with the smallest part down
//! to 1e-6 of its base it is within 2e-8 of the value (worst seen 1.1e-8). The weak spot is the
//! floor root of food x skills when both are tiny; a 256-bit root would fix it (after the hackathon,
//! once its cost in `glory_feed` can be measured).
#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]

pub use glory_math::{MathError, ONE};
use glory_math::{isqrt, mul_div};

/// Version of the index formula. Stored in every feed record.
pub const FORMULA_VERSION: u16 = 1;

/// The clock's cap per update, in basis points (8%).
pub const CAP_BPS: u128 = 800;

/// ONE squared: a ratio held at this scale has a square root at `ONE`.
const ONE_SQ: i128 = ONE * ONE;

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

impl Parts {
    /// The parts as fixed point, in the same order and scale as [`Bases`].
    fn fixed(&self) -> [u128; 3] {
        let one = ONE.unsigned_abs();
        [
            u128::from(self.headcount) * one,
            self.food,
            u128::from(self.skills) * one,
        ]
    }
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
        let [headcount, food, skills] = parts.fixed();
        Bases {
            headcount,
            food,
            skills,
        }
    }

    fn as_array(&self) -> [u128; 3] {
        [self.headcount, self.food, self.skills]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexError {
    ZeroBase,
    Overflow,
}

fn signed(x: u128) -> Result<i128, IndexError> {
    i128::try_from(x).map_err(|_| IndexError::Overflow)
}

fn unsigned(x: i128) -> Result<u128, IndexError> {
    u128::try_from(x).map_err(|_| IndexError::Overflow)
}

/// part / base held at 10^24 (both fixed point).
fn ratio_sq(part: u128, base: u128) -> Result<u128, IndexError> {
    unsigned(mul_div(signed(part)?, ONE_SQ, signed(base)?).map_err(|_| IndexError::Overflow)?)
}

/// The index, fixed point: 100 at the base is `100 * ONE`.
pub fn index(parts: &Parts, bases: &Bases) -> Result<u128, IndexError> {
    let b = bases.as_array();
    if b.contains(&0) {
        return Err(IndexError::ZeroBase);
    }
    let p = parts.fixed();
    if p.contains(&0) {
        return Ok(0);
    }
    let one = ONE.unsigned_abs();
    // sqrt(p) at ONE.
    let people = isqrt(ratio_sq(p[0], b[0])?);
    // sqrt(f x s) at ONE, then its square root at ONE.
    let fs = mul_div(
        signed(ratio_sq(p[1], b[1])?)?,
        signed(ratio_sq(p[2], b[2])?)?,
        ONE_SQ,
    )
    .map_err(|_| IndexError::Overflow)?;
    let fs_root = isqrt(unsigned(fs)?);
    let fs_fourth = isqrt(fs_root.checked_mul(one).ok_or(IndexError::Overflow)?);
    // x100 before the last multiply, so the index keeps every unit of 10^-12 (not steps of 10^-10).
    let people_100 = people.checked_mul(100).ok_or(IndexError::Overflow)?;
    let both =
        mul_div(signed(people_100)?, signed(fs_fourth)?, ONE).map_err(|_| IndexError::Overflow)?;
    unsigned(both)
}

/// New bases for a split or merge, chosen so the event itself leaves the index flat:
/// `index(after, new_bases) == index(before, old_bases)`.
///
/// Each base is scaled by that part's own change (new base = old base x after / before), so every
/// ratio, not just the total, is unchanged by the event. A part that is zero before or after keeps
/// its old base: there is no ratio to carry across, and the index shows the zero honestly.
pub fn rebase(before: &Parts, old_bases: &Bases, after: &Parts) -> Result<Bases, IndexError> {
    let old = old_bases.as_array();
    if old.contains(&0) {
        return Err(IndexError::ZeroBase);
    }
    let (pb, pa) = (before.fixed(), after.fixed());
    let mut new = old;
    for i in 0..3 {
        if pb[i] == 0 || pa[i] == 0 {
            continue;
        }
        let scaled = mul_div(signed(old[i])?, signed(pa[i])?, signed(pb[i])?)
            .map_err(|_| IndexError::Overflow)?;
        new[i] = unsigned(scaled)?.max(1);
    }
    Ok(Bases {
        headcount: new[0],
        food: new[1],
        skills: new[2],
    })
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

impl Status {
    pub fn from_u8(b: u8) -> Option<Status> {
        match b {
            0 => Some(Status::Live),
            1 => Some(Status::Jump),
            2 => Some(Status::Rebased),
            3 => Some(Status::Extinct),
            4 => Some(Status::Held),
            5 => Some(Status::Paused),
            _ => None,
        }
    }
}

/// Status from the previous and new index: `Extinct` at 0, `Jump` for a move of more than
/// `CAP_BPS` either way, otherwise `Live`. A move of exactly 8% is `Live`.
/// (`Rebased`, `Held` and `Paused` come from the event, not the numbers; the caller sets them.)
pub fn status_for(prev_index: u128, new_index: u128) -> Status {
    if new_index == 0 {
        return Status::Extinct;
    }
    let moved = prev_index.abs_diff(new_index).saturating_mul(10_000);
    if moved > prev_index.saturating_mul(CAP_BPS) {
        Status::Jump
    } else {
        Status::Live
    }
}

pub mod feed {
    //! The fixed, versioned on-chain layout of one feed update (PLAN section 6b). Little-endian.
    //! Changing the layout means a new `FEED_RECORD_VERSION`, never an edit to version 1.
    //!
    //! | bytes   | field             |  | bytes   | field                     |
    //! |---------|-------------------|--|---------|---------------------------|
    //! | 0       | version (u8)      |  | 87..95  | skills (u64)              |
    //! | 1..33   | world id          |  | 95..143 | bases (3 x u128)          |
    //! | 33..37  | people id (u32)   |  | 143..159| index (u128)              |
    //! | 37..41  | code version (u32)|  | 159     | status (u8)               |
    //! | 41..43  | formula (u16)     |  | 160..192| state fingerprint         |
    //! | 43..51  | update (u64)      |  | 192..224| log hash                  |
    //! | 51..59  | world year (i64)  |  | 224..232| next commit, unix (i64)   |
    //! | 59..63  | years covered (u32)| |         |                           |
    //! | 63..71  | headcount (u64)   |  |         |                           |
    //! | 71..87  | food (u128)       |  |         |                           |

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

    /// Writes fields one after another into the fixed buffer.
    struct Writer {
        buf: [u8; FEED_RECORD_LEN],
        at: usize,
    }

    impl Writer {
        fn put(&mut self, bytes: &[u8]) {
            self.buf[self.at..self.at + bytes.len()].copy_from_slice(bytes);
            self.at += bytes.len();
        }
    }

    /// Reads fields one after another from a buffer already checked to be `FEED_RECORD_LEN` long.
    struct Reader<'a> {
        buf: &'a [u8],
        at: usize,
    }

    impl Reader<'_> {
        fn take<const N: usize>(&mut self) -> [u8; N] {
            let mut out = [0u8; N];
            out.copy_from_slice(&self.buf[self.at..self.at + N]);
            self.at += N;
            out
        }
    }

    impl FeedRecord {
        pub fn to_bytes(&self) -> [u8; FEED_RECORD_LEN] {
            let mut w = Writer {
                buf: [0; FEED_RECORD_LEN],
                at: 0,
            };
            w.put(&[FEED_RECORD_VERSION]);
            w.put(&self.world_id);
            w.put(&self.people_id.to_le_bytes());
            w.put(&self.code_version.to_le_bytes());
            w.put(&self.formula_version.to_le_bytes());
            w.put(&self.update.to_le_bytes());
            w.put(&self.world_year.to_le_bytes());
            w.put(&self.years_covered.to_le_bytes());
            w.put(&self.parts.headcount.to_le_bytes());
            w.put(&self.parts.food.to_le_bytes());
            w.put(&self.parts.skills.to_le_bytes());
            w.put(&self.bases.headcount.to_le_bytes());
            w.put(&self.bases.food.to_le_bytes());
            w.put(&self.bases.skills.to_le_bytes());
            w.put(&self.index.to_le_bytes());
            w.put(&[self.status as u8]);
            w.put(&self.state_fingerprint);
            w.put(&self.log_hash);
            w.put(&self.next_commit_unix.to_le_bytes());
            debug_assert_eq!(w.at, FEED_RECORD_LEN);
            w.buf
        }

        pub fn from_bytes(bytes: &[u8]) -> Result<FeedRecord, FeedError> {
            if bytes.len() != FEED_RECORD_LEN {
                return Err(FeedError::Length);
            }
            let mut r = Reader { buf: bytes, at: 0 };
            if r.take::<1>()[0] != FEED_RECORD_VERSION {
                return Err(FeedError::Version);
            }
            let world_id = r.take();
            let people_id = u32::from_le_bytes(r.take());
            let code_version = u32::from_le_bytes(r.take());
            let formula_version = u16::from_le_bytes(r.take());
            let update = u64::from_le_bytes(r.take());
            let world_year = i64::from_le_bytes(r.take());
            let years_covered = u32::from_le_bytes(r.take());
            let parts = Parts {
                headcount: u64::from_le_bytes(r.take()),
                food: u128::from_le_bytes(r.take()),
                skills: u64::from_le_bytes(r.take()),
            };
            let bases = Bases {
                headcount: u128::from_le_bytes(r.take()),
                food: u128::from_le_bytes(r.take()),
                skills: u128::from_le_bytes(r.take()),
            };
            let index = u128::from_le_bytes(r.take());
            let status = Status::from_u8(r.take::<1>()[0]).ok_or(FeedError::Status)?;
            Ok(FeedRecord {
                world_id,
                people_id,
                code_version,
                formula_version,
                update,
                world_year,
                years_covered,
                parts,
                bases,
                index,
                status,
                state_fingerprint: r.take(),
                log_hash: r.take(),
                next_commit_unix: i64::from_le_bytes(r.take()),
            })
        }
    }
}
