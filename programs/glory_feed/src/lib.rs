//! `glory_feed`: each people's GLORYLAND index on Solana (PLAN section 8, session 5 slice).
//!
//! The feed holds no SOL and moves none: the runner creates and pays for every account itself, and this
//! program only checks that an account is its own, the right size and empty, then writes data into it.
//! The index is never handed in ready-made: `update` takes each people's three raw parts and computes
//! the index here, with the same `glory_index` code the engine runs.
//!
//! Order of an update, enforced here:
//! 1. `commit_prompts` for the update (names round first if there is one, then the choices round),
//!    not before the published commit time;
//! 2. `commit_replies` for that round, only after its prompts;
//! 3. `update` (one or more batches of feeds), only after the choices round's replies.
//!
//! Old or out-of-order updates are refused; a feed whose people died out takes no more updates.
//!
//! Accounts (fixed layouts, little-endian; offsets in `config` and `feed` below):
//!   Config: authority, the supplier key, the world id, the last update posted, the next commit time,
//!           the state fingerprint of the last update, and the commits of the update being made.
//!   Feed:   one per people: world, people id, bases, the latest update, and a ring of the last 16
//!           feed records (232 bytes each, `glory_index::feed`), so a plug-in can read update N.

use glory_index::feed::{FEED_RECORD_LEN, FeedRecord};
use glory_index::{Bases, FORMULA_VERSION, Parts, Status, index, rebase, status_for};
use solana_account_info::AccountInfo;
use solana_program_error::{ProgramError, ProgramResult};
use solana_pubkey::Pubkey;

#[cfg(not(feature = "no-entrypoint"))]
solana_program_entrypoint::entrypoint!(process_instruction);

/// Version of this program's code, stored in every record.
pub const CODE_VERSION: u32 = 1;
/// Records kept per feed.
pub const RING: usize = 16;

/// Config account layout.
pub mod config {
    pub const MAGIC: &[u8; 4] = b"GLCF";
    pub const VERSION: usize = 4;
    pub const AUTHORITY: usize = 5;
    pub const SUPPLIER: usize = 37;
    pub const WORLD: usize = 69;
    /// Last update posted (0 = none yet).
    pub const UPDATE: usize = 101;
    /// Unix time before which no prompts may be committed for the next update.
    pub const NEXT_COMMIT: usize = 109;
    /// State fingerprint of the last update posted.
    pub const STATE: usize = 117;
    /// The update whose commits are below.
    pub const COMMIT_UPDATE: usize = 149;
    /// Bits: 1 names prompts, 2 names replies, 4 choices prompts, 8 choices replies.
    pub const FLAGS: usize = 157;
    pub const NAMES_PROMPTS: usize = 158;
    pub const NAMES_REPLIES: usize = 190;
    pub const CHOICES_PROMPTS: usize = 222;
    pub const CHOICES_REPLIES: usize = 254;
    pub const NAMES_IDS: usize = 286;
    pub const CHOICES_IDS: usize = 318;
    /// Four u32 call counts: names prompts, names replies, choices prompts, choices replies.
    pub const CALLS: usize = 350;
    pub const LEN: usize = 384;
}

/// Feed account layout.
pub mod feed {
    pub const MAGIC: &[u8; 4] = b"GLFD";
    pub const VERSION: usize = 4;
    pub const WORLD: usize = 5;
    pub const PEOPLE: usize = 37;
    /// Three u128 bases: headcount, food, skills.
    pub const BASES: usize = 41;
    pub const LATEST: usize = 89;
    pub const RING_LEN: usize = 97;
    pub const RING_HEAD: usize = 98;
    pub const RING: usize = 104;
    pub const LEN: usize = RING + super::RING * super::FEED_RECORD_LEN;
}

const NAMES_P: u8 = 1;
const NAMES_R: u8 = 2;
const CHOICES_P: u8 = 4;
const CHOICES_R: u8 = 8;

/// Why an instruction was refused (`ProgramError::Custom`).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedError {
    BadInstruction = 1,
    NotSigner = 2,
    WrongSupplier = 3,
    WrongOwner = 4,
    BadAccount = 5,
    AlreadySetUp = 6,
    WrongWorld = 7,
    WrongUpdate = 8,
    TooEarly = 9,
    PromptsMissing = 10,
    RepliesMissing = 11,
    AlreadyCommitted = 12,
    OldUpdate = 13,
    IndexError = 14,
    BatchMismatch = 15,
    BadClock = 16,
    FeedEnded = 17,
}

impl From<FeedError> for ProgramError {
    fn from(e: FeedError) -> Self {
        ProgramError::Custom(e as u32)
    }
}

/// Instruction tags (first byte of the data).
pub mod ix {
    pub const INIT_CONFIG: u8 = 0;
    pub const CREATE_FEED: u8 = 1;
    pub const COMMIT_PROMPTS: u8 = 2;
    pub const COMMIT_REPLIES: u8 = 3;
    pub const UPDATE: u8 = 4;
    /// Rounds for the commits.
    pub const NAMES: u8 = 0;
    pub const CHOICES: u8 = 1;
    /// Entry kinds in `update`.
    pub const PLAIN: u8 = 0;
    pub const SPLIT: u8 = 1;
}

/// Reads fixed pieces off the instruction data; running short is `BadInstruction`.
struct Data<'a> {
    d: &'a [u8],
    at: usize,
}

impl Data<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], ProgramError> {
        let end = self.at.checked_add(N).ok_or(FeedError::BadInstruction)?;
        let s = self.d.get(self.at..end).ok_or(FeedError::BadInstruction)?;
        self.at = end;
        s.try_into().map_err(|_| FeedError::BadInstruction.into())
    }
    fn u8(&mut self) -> Result<u8, ProgramError> {
        Ok(self.take::<1>()?[0])
    }
    fn u32(&mut self) -> Result<u32, ProgramError> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn u64(&mut self) -> Result<u64, ProgramError> {
        Ok(u64::from_le_bytes(self.take()?))
    }
    fn i64(&mut self) -> Result<i64, ProgramError> {
        Ok(i64::from_le_bytes(self.take()?))
    }
    fn parts(&mut self) -> Result<Parts, ProgramError> {
        Ok(Parts {
            headcount: self.u64()?,
            food: u128::from_le_bytes(self.take()?),
            skills: self.u64()?,
        })
    }
    fn done(&self) -> ProgramResult {
        if self.at == self.d.len() {
            Ok(())
        } else {
            Err(FeedError::BadInstruction.into())
        }
    }
}

fn get<const N: usize>(d: &[u8], at: usize) -> [u8; N] {
    let mut out = [0u8; N];
    out.copy_from_slice(&d[at..at + N]);
    out
}
fn get_u64(d: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(get(d, at))
}
fn get_i64(d: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(get(d, at))
}
fn get_u128(d: &[u8], at: usize) -> u128 {
    u128::from_le_bytes(get(d, at))
}
fn put(d: &mut [u8], at: usize, v: &[u8]) {
    d[at..at + v.len()].copy_from_slice(v);
}

fn account<'a, 'b>(
    accounts: &'a [AccountInfo<'b>],
    i: usize,
) -> Result<&'a AccountInfo<'b>, ProgramError> {
    accounts.get(i).ok_or(ProgramError::NotEnoughAccountKeys)
}

/// An account this program owns, of exactly `len` bytes.
fn owned(a: &AccountInfo, program_id: &Pubkey, len: usize) -> ProgramResult {
    if a.owner.as_ref() != program_id.as_ref() {
        return Err(FeedError::WrongOwner.into());
    }
    if a.data_len() != len || !a.is_writable {
        return Err(FeedError::BadAccount.into());
    }
    Ok(())
}

/// The supplier named in the config, signing.
fn supplier(a: &AccountInfo, cfg: &[u8]) -> ProgramResult {
    if !a.is_signer {
        return Err(FeedError::NotSigner.into());
    }
    if a.key.as_ref() != &cfg[config::SUPPLIER..config::SUPPLIER + 32] {
        return Err(FeedError::WrongSupplier.into());
    }
    Ok(())
}

fn set_up_config(a: &AccountInfo, program_id: &Pubkey) -> ProgramResult {
    owned(a, program_id, config::LEN)?;
    let d = a.try_borrow_data()?;
    if &d[..4] != config::MAGIC || d[config::VERSION] != 1 {
        return Err(FeedError::BadAccount.into());
    }
    Ok(())
}

pub fn process_instruction(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let mut d = Data { d: data, at: 0 };
    match d.u8()? {
        ix::INIT_CONFIG => init_config(program_id, accounts, d),
        ix::CREATE_FEED => create_feed(program_id, accounts, d),
        ix::COMMIT_PROMPTS => commit_prompts(program_id, accounts, d),
        ix::COMMIT_REPLIES => commit_replies(program_id, accounts, d),
        ix::UPDATE => update(program_id, accounts, d),
        _ => Err(FeedError::BadInstruction.into()),
    }
}

/// Accounts: config (writable, empty), authority (signer). Data: supplier (32), world id (32).
fn init_config(program_id: &Pubkey, accounts: &[AccountInfo], mut d: Data) -> ProgramResult {
    let cfg = account(accounts, 0)?;
    let auth = account(accounts, 1)?;
    let supplier_key: [u8; 32] = d.take()?;
    let world: [u8; 32] = d.take()?;
    d.done()?;
    if !auth.is_signer {
        return Err(FeedError::NotSigner.into());
    }
    owned(cfg, program_id, config::LEN)?;
    let mut c = cfg.try_borrow_mut_data()?;
    if c.iter().any(|&b| b != 0) {
        return Err(FeedError::AlreadySetUp.into());
    }
    put(&mut c, 0, config::MAGIC);
    c[config::VERSION] = 1;
    put(&mut c, config::AUTHORITY, auth.key.as_ref());
    put(&mut c, config::SUPPLIER, &supplier_key);
    put(&mut c, config::WORLD, &world);
    Ok(())
}

fn record_at(f: &[u8], slot: usize) -> &[u8] {
    let at = feed::RING + slot * FEED_RECORD_LEN;
    &f[at..at + FEED_RECORD_LEN]
}

fn latest_record(f: &[u8]) -> Result<FeedRecord, ProgramError> {
    let head = usize::from(f[feed::RING_HEAD]);
    FeedRecord::from_bytes(record_at(f, (head + RING - 1) % RING))
        .map_err(|_| FeedError::BadAccount.into())
}

fn push_record(f: &mut [u8], r: &FeedRecord) {
    let head = usize::from(f[feed::RING_HEAD]);
    let at = feed::RING + head * FEED_RECORD_LEN;
    put(f, at, &r.to_bytes());
    f[feed::RING_HEAD] = u8::try_from((head + 1) % RING).expect("small");
    f[feed::RING_LEN] = f[feed::RING_LEN]
        .saturating_add(1)
        .min(u8::try_from(RING).expect("small"));
    put(f, feed::LATEST, &r.update.to_le_bytes());
    put(f, feed::BASES, &r.bases.headcount.to_le_bytes());
    put(f, feed::BASES + 16, &r.bases.food.to_le_bytes());
    put(f, feed::BASES + 32, &r.bases.skills.to_le_bytes());
}

/// Accounts: config, feed (writable, empty), supplier (signer).
/// Data: people id (u32), parts (32), world year (i64).
/// The bases are the parts themselves, so the first record's index is exactly 100. The record sits at
/// the last update posted (a new people from a split is created before the update that names it).
fn create_feed(program_id: &Pubkey, accounts: &[AccountInfo], mut d: Data) -> ProgramResult {
    let cfg_a = account(accounts, 0)?;
    let feed_a = account(accounts, 1)?;
    let sup = account(accounts, 2)?;
    let people = d.u32()?;
    let parts = d.parts()?;
    let world_year = d.i64()?;
    d.done()?;
    if cfg_a.owner.as_ref() != program_id.as_ref() || cfg_a.data_len() != config::LEN {
        return Err(FeedError::WrongOwner.into());
    }
    let cfg = cfg_a.try_borrow_data()?;
    if &cfg[..4] != config::MAGIC {
        return Err(FeedError::BadAccount.into());
    }
    supplier(sup, &cfg)?;
    owned(feed_a, program_id, feed::LEN)?;
    if parts.headcount == 0 || parts.food == 0 || parts.skills == 0 {
        return Err(FeedError::BadInstruction.into());
    }
    let mut f = feed_a.try_borrow_mut_data()?;
    if f.iter().any(|&b| b != 0) {
        return Err(FeedError::AlreadySetUp.into());
    }
    let bases = Bases::from_parts(&parts);
    let idx = index(&parts, &bases).map_err(|_| FeedError::IndexError)?;
    let world: [u8; 32] = get(&cfg, config::WORLD);
    let rec = FeedRecord {
        world_id: world,
        people_id: people,
        code_version: CODE_VERSION,
        formula_version: FORMULA_VERSION,
        update: get_u64(&cfg, config::UPDATE),
        world_year,
        years_covered: 0,
        parts,
        bases,
        index: idx,
        status: Status::Live,
        state_fingerprint: get(&cfg, config::STATE),
        log_hash: [0; 32],
        next_commit_unix: get_i64(&cfg, config::NEXT_COMMIT),
    };
    put(&mut f, 0, feed::MAGIC);
    f[feed::VERSION] = 1;
    put(&mut f, feed::WORLD, &world);
    put(&mut f, feed::PEOPLE, &people.to_le_bytes());
    push_record(&mut f, &rec);
    Ok(())
}

/// Unix time from the Clock sysvar account (its fifth 8-byte field).
fn clock_unix(a: &AccountInfo) -> Result<i64, ProgramError> {
    if a.key.as_ref() != solana_sdk_ids::sysvar::clock::ID.as_ref() {
        return Err(FeedError::BadClock.into());
    }
    let d = a.try_borrow_data()?;
    if d.len() < 40 {
        return Err(FeedError::BadClock.into());
    }
    Ok(get_i64(&d, 32))
}

/// Record a hash for a round, once: the same hash again is a no-op (a rerun), another hash is refused.
fn commit_once(
    c: &mut [u8],
    flag: u8,
    at: usize,
    hash: &[u8; 32],
    calls_at: usize,
    calls: u32,
) -> ProgramResult {
    if c[config::FLAGS] & flag != 0 {
        return if &c[at..at + 32] == hash {
            Ok(())
        } else {
            Err(FeedError::AlreadyCommitted.into())
        };
    }
    put(c, at, hash);
    put(c, calls_at, &calls.to_le_bytes());
    c[config::FLAGS] |= flag;
    Ok(())
}

/// Accounts: config (writable), supplier (signer), Clock sysvar.
/// Data: update (u64), round (u8), prompts fingerprint (32), calls (u32).
fn commit_prompts(program_id: &Pubkey, accounts: &[AccountInfo], mut d: Data) -> ProgramResult {
    let cfg_a = account(accounts, 0)?;
    let sup = account(accounts, 1)?;
    let now = clock_unix(account(accounts, 2)?)?;
    let update = d.u64()?;
    let round = d.u8()?;
    let hash: [u8; 32] = d.take()?;
    let calls = d.u32()?;
    d.done()?;
    set_up_config(cfg_a, program_id)?;
    let mut c = cfg_a.try_borrow_mut_data()?;
    supplier(sup, &c)?;
    if Some(update) != get_u64(&c, config::UPDATE).checked_add(1) {
        return Err(FeedError::WrongUpdate.into());
    }
    if now < get_i64(&c, config::NEXT_COMMIT) {
        return Err(FeedError::TooEarly.into());
    }
    if get_u64(&c, config::COMMIT_UPDATE) != update {
        put(&mut c, config::COMMIT_UPDATE, &update.to_le_bytes());
        c[config::FLAGS] = 0;
        c[config::NAMES_PROMPTS..config::LEN].fill(0);
    }
    let flags = c[config::FLAGS];
    match round {
        ix::NAMES => {
            if flags & CHOICES_P != 0 {
                return Err(FeedError::WrongUpdate.into());
            }
            commit_once(
                &mut c,
                NAMES_P,
                config::NAMES_PROMPTS,
                &hash,
                config::CALLS,
                calls,
            )
        }
        ix::CHOICES => {
            if flags & NAMES_P != 0 && flags & NAMES_R == 0 {
                return Err(FeedError::PromptsMissing.into());
            }
            commit_once(
                &mut c,
                CHOICES_P,
                config::CHOICES_PROMPTS,
                &hash,
                config::CALLS + 8,
                calls,
            )
        }
        _ => Err(FeedError::BadInstruction.into()),
    }
}

/// Accounts: config (writable), supplier (signer).
/// Data: update (u64), round (u8), replies fingerprint (32), request-IDs fingerprint (32), calls (u32).
fn commit_replies(program_id: &Pubkey, accounts: &[AccountInfo], mut d: Data) -> ProgramResult {
    let cfg_a = account(accounts, 0)?;
    let sup = account(accounts, 1)?;
    let update = d.u64()?;
    let round = d.u8()?;
    let hash: [u8; 32] = d.take()?;
    let ids: [u8; 32] = d.take()?;
    let calls = d.u32()?;
    d.done()?;
    set_up_config(cfg_a, program_id)?;
    let mut c = cfg_a.try_borrow_mut_data()?;
    supplier(sup, &c)?;
    if get_u64(&c, config::COMMIT_UPDATE) != update
        || Some(update) != get_u64(&c, config::UPDATE).checked_add(1)
    {
        return Err(FeedError::WrongUpdate.into());
    }
    let (p_flag, r_flag, at, ids_at, calls_at) = match round {
        ix::NAMES => (
            NAMES_P,
            NAMES_R,
            config::NAMES_REPLIES,
            config::NAMES_IDS,
            config::CALLS + 4,
        ),
        ix::CHOICES => (
            CHOICES_P,
            CHOICES_R,
            config::CHOICES_REPLIES,
            config::CHOICES_IDS,
            config::CALLS + 12,
        ),
        _ => return Err(FeedError::BadInstruction.into()),
    };
    if c[config::FLAGS] & p_flag == 0 {
        return Err(FeedError::PromptsMissing.into());
    }
    let first = c[config::FLAGS] & r_flag == 0;
    commit_once(&mut c, r_flag, at, &hash, calls_at, calls)?;
    if first {
        put(&mut c, ids_at, &ids);
    } else if c[ids_at..ids_at + 32] != ids {
        return Err(FeedError::AlreadyCommitted.into());
    }
    Ok(())
}

/// Accounts: config (writable), supplier (signer), then one feed account (writable) per entry.
/// Data: update (u64), world year (i64), years covered (u32), state fingerprint (32), log hash (32),
/// next commit unix (i64), entry count (u8), then per entry: kind (u8), parts (32), and for a SPLIT the
/// keeper's parts just before and just after the split (32 + 32), so the program rebases it here.
/// An update can come in several batches; the first sets the world's update, later ones must match it.
fn update(program_id: &Pubkey, accounts: &[AccountInfo], mut d: Data) -> ProgramResult {
    let cfg_a = account(accounts, 0)?;
    let sup = account(accounts, 1)?;
    let update = d.u64()?;
    let world_year = d.i64()?;
    let years = d.u32()?;
    let state: [u8; 32] = d.take()?;
    let log_hash: [u8; 32] = d.take()?;
    let next_commit = d.i64()?;
    let n = usize::from(d.u8()?);
    set_up_config(cfg_a, program_id)?;
    let mut c = cfg_a.try_borrow_mut_data()?;
    supplier(sup, &c)?;
    if accounts.len() != 2 + n {
        return Err(FeedError::BadInstruction.into());
    }
    if get_u64(&c, config::COMMIT_UPDATE) != update || c[config::FLAGS] & CHOICES_R == 0 {
        return Err(FeedError::RepliesMissing.into());
    }
    let last = get_u64(&c, config::UPDATE);
    if Some(update) == last.checked_add(1) {
        put(&mut c, config::UPDATE, &update.to_le_bytes());
        put(&mut c, config::STATE, &state);
        put(&mut c, config::NEXT_COMMIT, &next_commit.to_le_bytes());
    } else if update == last {
        if c[config::STATE..config::STATE + 32] != state
            || get_i64(&c, config::NEXT_COMMIT) != next_commit
        {
            return Err(FeedError::BatchMismatch.into());
        }
    } else {
        return Err(FeedError::WrongUpdate.into());
    }
    let world: [u8; 32] = get(&c, config::WORLD);
    for i in 0..n {
        let kind = d.u8()?;
        let parts = d.parts()?;
        let split = match kind {
            ix::PLAIN => None,
            ix::SPLIT => Some((d.parts()?, d.parts()?)),
            _ => return Err(FeedError::BadInstruction.into()),
        };
        let fa = account(accounts, 2 + i)?;
        owned(fa, program_id, feed::LEN)?;
        let mut f = fa.try_borrow_mut_data()?;
        if &f[..4] != feed::MAGIC || f[feed::WORLD..feed::WORLD + 32] != world {
            return Err(FeedError::WrongWorld.into());
        }
        if get_u64(&f, feed::LATEST) >= update {
            return Err(FeedError::OldUpdate.into());
        }
        let prev = latest_record(&f)?;
        if prev.status == Status::Extinct {
            return Err(FeedError::FeedEnded.into());
        }
        let mut bases = Bases {
            headcount: get_u128(&f, feed::BASES),
            food: get_u128(&f, feed::BASES + 16),
            skills: get_u128(&f, feed::BASES + 32),
        };
        if let Some((before, after)) = split {
            bases = rebase(&before, &bases, &after).map_err(|_| FeedError::IndexError)?;
        }
        let idx = index(&parts, &bases).map_err(|_| FeedError::IndexError)?;
        let status = if idx == 0 {
            Status::Extinct
        } else if split.is_some() {
            Status::Rebased
        } else {
            status_for(prev.index, idx)
        };
        let rec = FeedRecord {
            world_id: world,
            people_id: prev.people_id,
            code_version: CODE_VERSION,
            formula_version: FORMULA_VERSION,
            update,
            world_year,
            years_covered: years,
            parts,
            bases,
            index: idx,
            status,
            state_fingerprint: state,
            log_hash,
            next_commit_unix: next_commit,
        };
        push_record(&mut f, &rec);
    }
    d.done()
}
