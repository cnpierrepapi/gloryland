//! `glory_market`: a GLORYLAND plug-in (session 5, the dev3pack slice). Pari-mutuel yes/no markets on
//! "will people X's index be at least LINE after update N?", settled only from the `glory_feed` account.
//! This is the only money code in the repo, and it lives under `plugins/` (his one-repo call, 28 Nov).
//!
//! Rules (all public):
//! - No seed money and no fee: the pot is exactly what bettors put in.
//! - Bets close at the market's close time (update time minus 60 seconds, set by the runner).
//! - `resolve` reads update N from a feed account owned by `glory_feed`, for the market's people. YES wins
//!   when the index is at or above the line. If either side has no bets, everyone gets their stake back.
//! - `claim` pays a winner stake x pot / winning side's total, rounded down; rounding dust stays in the
//!   market account. Anyone may send a claim, but the SOL only ever goes to the bettor who staked it.
//! - `close` (29 Nov: devnet SOL is finite) gives a settled market that never took a bet back to the creator
//!   who paid its rent: no bets means nobody is owed anything. Markets with bets are never closed. Anyone may
//!   send it; the SOL only ever goes to the market's creator.
//!
//! Accounts: Market (made by the runner, owned here; holds the pot on top of its rent) and Stake, one per
//! (market, bettor), at the address derived from ["stake", market, bettor].

use solana_account_info::AccountInfo;
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_program_error::{ProgramError, ProgramResult};
use solana_pubkey::Pubkey;

#[cfg(not(feature = "no-entrypoint"))]
solana_program_entrypoint::entrypoint!(process_instruction);

/// The feed this plug-in reads (programs/glory_feed on devnet).
pub const FEED_PROGRAM: Address =
    solana_address::address!("5EcvJji8Wr5beUCdv2MKCu5VFKe8G12SCfn9JY78RBwC");

/// glory_feed's feed layout (programs/glory_feed/src/lib.rs `feed` and `glory_index::feed`).
pub mod feed {
    pub const MAGIC: &[u8; 4] = b"GLFD";
    pub const WORLD: usize = 5;
    pub const PEOPLE: usize = 37;
    pub const RING: usize = 104;
    pub const RING_SLOTS: usize = 16;
    pub const LEN: usize = RING + RING_SLOTS * RECORD;
    pub const RECORD: usize = 232;
    pub const REC_UPDATE: usize = 43;
    pub const REC_INDEX: usize = 143;
}

pub mod market {
    pub const MAGIC: &[u8; 4] = b"GLMK";
    pub const VERSION: usize = 4;
    pub const CREATOR: usize = 5;
    pub const FEED: usize = 37;
    pub const PEOPLE: usize = 69;
    pub const UPDATE: usize = 73;
    pub const LINE: usize = 81;
    pub const CLOSE: usize = 97;
    pub const YES: usize = 105;
    pub const NO: usize = 113;
    /// 0 open, 1 yes won, 2 no won, 3 refund.
    pub const OUTCOME: usize = 121;
    pub const WORLD: usize = 122;
    /// The index the feed reported for update N (fixed point), once resolved.
    pub const SETTLED_INDEX: usize = 154;
    pub const LEN: usize = 170;
}

pub mod stake {
    pub const MAGIC: &[u8; 4] = b"GLST";
    pub const BUMP: usize = 4;
    pub const MARKET: usize = 5;
    pub const BETTOR: usize = 37;
    pub const YES: usize = 69;
    pub const NO: usize = 77;
    pub const CLAIMED: usize = 85;
    pub const LEN: usize = 86;
}

pub const OPEN: u8 = 0;
pub const YES_WON: u8 = 1;
pub const NO_WON: u8 = 2;
pub const REFUND: u8 = 3;

pub mod ix {
    pub const CREATE_MARKET: u8 = 0;
    pub const BET: u8 = 1;
    pub const RESOLVE: u8 = 2;
    pub const CLAIM: u8 = 3;
    pub const CLOSE: u8 = 4;
    pub const YES: u8 = 1;
    pub const NO: u8 = 0;
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketError {
    BadInstruction = 1,
    NotSigner = 2,
    WrongOwner = 3,
    BadAccount = 4,
    AlreadySetUp = 5,
    NotAFeed = 6,
    UpdateAlreadyPosted = 7,
    Closed = 8,
    NotOpen = 9,
    WrongFeed = 10,
    UpdateNotPosted = 11,
    NotResolved = 12,
    AlreadyClaimed = 13,
    WrongStake = 14,
    BadClock = 15,
    ZeroBet = 16,
    Overflow = 17,
    HasBets = 18,
    NotCreator = 19,
}

impl From<MarketError> for ProgramError {
    fn from(e: MarketError) -> Self {
        ProgramError::Custom(e as u32)
    }
}

fn err<T>(e: MarketError) -> Result<T, ProgramError> {
    Err(e.into())
}

struct Data<'a> {
    d: &'a [u8],
    at: usize,
}

impl Data<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], ProgramError> {
        let end = self.at.checked_add(N).ok_or(MarketError::BadInstruction)?;
        let s = self
            .d
            .get(self.at..end)
            .ok_or(MarketError::BadInstruction)?;
        self.at = end;
        s.try_into().map_err(|_| MarketError::BadInstruction.into())
    }
    fn u8(&mut self) -> Result<u8, ProgramError> {
        Ok(self.take::<1>()?[0])
    }
    fn u64(&mut self) -> Result<u64, ProgramError> {
        Ok(u64::from_le_bytes(self.take()?))
    }
    fn i64(&mut self) -> Result<i64, ProgramError> {
        Ok(i64::from_le_bytes(self.take()?))
    }
    fn u128(&mut self) -> Result<u128, ProgramError> {
        Ok(u128::from_le_bytes(self.take()?))
    }
    fn done(&self) -> ProgramResult {
        if self.at == self.d.len() {
            Ok(())
        } else {
            err(MarketError::BadInstruction)
        }
    }
}

fn get<const N: usize>(d: &[u8], at: usize) -> [u8; N] {
    let mut o = [0u8; N];
    o.copy_from_slice(&d[at..at + N]);
    o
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
    a: &'a [AccountInfo<'b>],
    i: usize,
) -> Result<&'a AccountInfo<'b>, ProgramError> {
    a.get(i).ok_or(ProgramError::NotEnoughAccountKeys)
}

fn same(a: &Address, b: &[u8]) -> bool {
    a.as_ref() == b
}

/// A market this program owns, set up.
fn market_account(a: &AccountInfo, program_id: &Pubkey) -> ProgramResult {
    if !same(a.owner, program_id.as_ref()) {
        return err(MarketError::WrongOwner);
    }
    if a.data_len() != market::LEN || !a.is_writable || &a.try_borrow_data()?[..4] != market::MAGIC
    {
        return err(MarketError::BadAccount);
    }
    Ok(())
}

/// A glory_feed feed account (owner, size, magic).
fn feed_account(a: &AccountInfo) -> ProgramResult {
    if !same(a.owner, FEED_PROGRAM.as_ref())
        || a.data_len() != feed::LEN
        || &a.try_borrow_data()?[..4] != feed::MAGIC
    {
        return err(MarketError::NotAFeed);
    }
    Ok(())
}

fn clock_unix(a: &AccountInfo) -> Result<i64, ProgramError> {
    if !same(a.key, solana_sdk_ids::sysvar::clock::ID.as_ref()) {
        return err(MarketError::BadClock);
    }
    let d = a.try_borrow_data()?;
    if d.len() < 40 {
        return err(MarketError::BadClock);
    }
    Ok(get_i64(&d, 32))
}

/// The index recorded for `update` in a feed's ring, if it is there.
fn index_at(f: &[u8], update: u64) -> Option<u128> {
    (0..feed::RING_SLOTS).find_map(|s| {
        let at = feed::RING + s * feed::RECORD;
        let r = &f[at..at + feed::RECORD];
        (r[0] == 1 && get_u64(r, feed::REC_UPDATE) == update).then(|| get_u128(r, feed::REC_INDEX))
    })
}

fn latest_update(f: &[u8]) -> u64 {
    (0..feed::RING_SLOTS)
        .map(|s| {
            let r = &f[feed::RING + s * feed::RECORD..];
            if r[0] == 1 {
                get_u64(r, feed::REC_UPDATE)
            } else {
                0
            }
        })
        .max()
        .unwrap_or(0)
}

pub fn process_instruction(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let mut d = Data { d: data, at: 0 };
    match d.u8()? {
        ix::CREATE_MARKET => create_market(program_id, accounts, d),
        ix::BET => bet(program_id, accounts, d),
        ix::RESOLVE => resolve(program_id, accounts, d),
        ix::CLAIM => claim(program_id, accounts, d),
        ix::CLOSE => close(program_id, accounts, d),
        _ => err(MarketError::BadInstruction),
    }
}

/// Accounts: market (writable, empty, owned here), creator (signer), feed account.
/// Data: update (u64), line (u128, fixed point 10^12), close unix (i64).
fn create_market(program_id: &Pubkey, accounts: &[AccountInfo], mut d: Data) -> ProgramResult {
    let m = account(accounts, 0)?;
    let creator = account(accounts, 1)?;
    let f = account(accounts, 2)?;
    let update = d.u64()?;
    let line = d.u128()?;
    let close = d.i64()?;
    d.done()?;
    if !creator.is_signer {
        return err(MarketError::NotSigner);
    }
    if !same(m.owner, program_id.as_ref()) {
        return err(MarketError::WrongOwner);
    }
    if m.data_len() != market::LEN || !m.is_writable {
        return err(MarketError::BadAccount);
    }
    feed_account(f)?;
    let fd = f.try_borrow_data()?;
    if latest_update(&fd) >= update {
        return err(MarketError::UpdateAlreadyPosted);
    }
    let mut md = m.try_borrow_mut_data()?;
    if md.iter().any(|&b| b != 0) {
        return err(MarketError::AlreadySetUp);
    }
    put(&mut md, 0, market::MAGIC);
    md[market::VERSION] = 1;
    put(&mut md, market::CREATOR, creator.key.as_ref());
    put(&mut md, market::FEED, f.key.as_ref());
    put(&mut md, market::PEOPLE, &fd[feed::PEOPLE..feed::PEOPLE + 4]);
    put(&mut md, market::UPDATE, &update.to_le_bytes());
    put(&mut md, market::LINE, &line.to_le_bytes());
    put(&mut md, market::CLOSE, &close.to_le_bytes());
    put(&mut md, market::WORLD, &fd[feed::WORLD..feed::WORLD + 32]);
    Ok(())
}

fn system_ix(accounts: Vec<AccountMeta>, data: Vec<u8>) -> Instruction {
    Instruction {
        program_id: solana_sdk_ids::system_program::ID,
        accounts,
        data,
    }
}

/// Accounts: market (writable), stake (writable; created here on a first bet), bettor (signer, writable),
/// System Program, Clock sysvar. Data: side (u8: 1 yes, 0 no), amount (u64), stake rent (u64, what the
/// client read for an 86-byte account; the runtime refuses to create the stake with less).
fn bet(program_id: &Pubkey, accounts: &[AccountInfo], mut d: Data) -> ProgramResult {
    let m = account(accounts, 0)?;
    let st = account(accounts, 1)?;
    let bettor = account(accounts, 2)?;
    let system = account(accounts, 3)?;
    let now = clock_unix(account(accounts, 4)?)?;
    let side = d.u8()?;
    let amount = d.u64()?;
    let rent = d.u64()?;
    d.done()?;
    if side > 1 {
        return err(MarketError::BadInstruction);
    }
    if amount == 0 {
        return err(MarketError::ZeroBet);
    }
    if !bettor.is_signer {
        return err(MarketError::NotSigner);
    }
    market_account(m, program_id)?;
    {
        let md = m.try_borrow_data()?;
        if md[market::OUTCOME] != OPEN {
            return err(MarketError::NotOpen);
        }
        if now >= get_i64(&md, market::CLOSE) {
            return err(MarketError::Closed);
        }
    }
    let (want, bump) =
        Address::find_program_address(&[b"stake", m.key.as_ref(), bettor.key.as_ref()], program_id);
    if st.key != &want {
        return err(MarketError::WrongStake);
    }
    if st.data_len() == 0 {
        // First bet on this market: make the stake account, paid by the bettor, owned here.
        let mut data = vec![0u8, 0, 0, 0];
        data.extend_from_slice(&rent.to_le_bytes());
        data.extend_from_slice(&(stake::LEN as u64).to_le_bytes());
        data.extend_from_slice(program_id.as_ref());
        let create = system_ix(
            vec![
                AccountMeta::new(*bettor.key, true),
                AccountMeta::new(*st.key, true),
            ],
            data,
        );
        solana_cpi::invoke_signed(
            &create,
            &[bettor.clone(), st.clone(), system.clone()],
            &[&[b"stake", m.key.as_ref(), bettor.key.as_ref(), &[bump]]],
        )?;
        let mut sd = st.try_borrow_mut_data()?;
        put(&mut sd, 0, stake::MAGIC);
        sd[stake::BUMP] = bump;
        put(&mut sd, stake::MARKET, m.key.as_ref());
        put(&mut sd, stake::BETTOR, bettor.key.as_ref());
    }
    if !same(st.owner, program_id.as_ref()) || st.data_len() != stake::LEN {
        return err(MarketError::WrongStake);
    }
    // The stake moves from the bettor into the market account.
    let mut data = vec![2u8, 0, 0, 0];
    data.extend_from_slice(&amount.to_le_bytes());
    let transfer = system_ix(
        vec![
            AccountMeta::new(*bettor.key, true),
            AccountMeta::new(*m.key, false),
        ],
        data,
    );
    solana_cpi::invoke(&transfer, &[bettor.clone(), m.clone(), system.clone()])?;
    let total_at = if side == ix::YES {
        market::YES
    } else {
        market::NO
    };
    let mine_at = if side == ix::YES {
        stake::YES
    } else {
        stake::NO
    };
    let mut md = m.try_borrow_mut_data()?;
    let total = get_u64(&md, total_at)
        .checked_add(amount)
        .ok_or(MarketError::Overflow)?;
    put(&mut md, total_at, &total.to_le_bytes());
    let mut sd = st.try_borrow_mut_data()?;
    let mine = get_u64(&sd, mine_at)
        .checked_add(amount)
        .ok_or(MarketError::Overflow)?;
    put(&mut sd, mine_at, &mine.to_le_bytes());
    Ok(())
}

/// Accounts: market (writable), the market's feed account. Anyone may send it.
fn resolve(program_id: &Pubkey, accounts: &[AccountInfo], d: Data) -> ProgramResult {
    let m = account(accounts, 0)?;
    let f = account(accounts, 1)?;
    d.done()?;
    market_account(m, program_id)?;
    feed_account(f)?;
    let mut md = m.try_borrow_mut_data()?;
    if md[market::OUTCOME] != OPEN {
        return err(MarketError::NotOpen);
    }
    if &md[market::FEED..market::FEED + 32] != f.key.as_ref() {
        return err(MarketError::WrongFeed);
    }
    let fd = f.try_borrow_data()?;
    if fd[feed::PEOPLE..feed::PEOPLE + 4] != md[market::PEOPLE..market::PEOPLE + 4] {
        return err(MarketError::WrongFeed);
    }
    let idx = index_at(&fd, get_u64(&md, market::UPDATE)).ok_or(MarketError::UpdateNotPosted)?;
    let (yes, no) = (get_u64(&md, market::YES), get_u64(&md, market::NO));
    md[market::OUTCOME] = if yes == 0 || no == 0 {
        REFUND
    } else if idx >= get_u128(&md, market::LINE) {
        YES_WON
    } else {
        NO_WON
    };
    put(&mut md, market::SETTLED_INDEX, &idx.to_le_bytes());
    Ok(())
}

/// What a stake gets back once the market is resolved.
pub fn payout(outcome: u8, my_yes: u64, my_no: u64, yes: u64, no: u64) -> Option<u64> {
    let pot = u128::from(yes) + u128::from(no);
    let won = match outcome {
        REFUND => return my_yes.checked_add(my_no),
        YES_WON => u128::from(my_yes).checked_mul(pot)? / u128::from(yes),
        NO_WON => u128::from(my_no).checked_mul(pot)? / u128::from(no),
        _ => return None,
    };
    u64::try_from(won).ok()
}

/// Accounts: market (writable), stake (writable), the stake's bettor (writable). Anyone may send it.
fn claim(program_id: &Pubkey, accounts: &[AccountInfo], d: Data) -> ProgramResult {
    let m = account(accounts, 0)?;
    let st = account(accounts, 1)?;
    let bettor = account(accounts, 2)?;
    d.done()?;
    market_account(m, program_id)?;
    if !same(st.owner, program_id.as_ref()) || st.data_len() != stake::LEN || !st.is_writable {
        return err(MarketError::WrongStake);
    }
    let md = m.try_borrow_data()?;
    let outcome = md[market::OUTCOME];
    if outcome == OPEN {
        return err(MarketError::NotResolved);
    }
    let mut sd = st.try_borrow_mut_data()?;
    if &sd[..4] != stake::MAGIC
        || sd[stake::MARKET..stake::MARKET + 32] != *m.key.as_ref()
        || sd[stake::BETTOR..stake::BETTOR + 32] != *bettor.key.as_ref()
    {
        return err(MarketError::WrongStake);
    }
    if sd[stake::CLAIMED] != 0 {
        return err(MarketError::AlreadyClaimed);
    }
    let pay = payout(
        outcome,
        get_u64(&sd, stake::YES),
        get_u64(&sd, stake::NO),
        get_u64(&md, market::YES),
        get_u64(&md, market::NO),
    )
    .ok_or(MarketError::Overflow)?;
    sd[stake::CLAIMED] = 1;
    drop(md);
    if pay > 0 {
        let mut from = m.try_borrow_mut_lamports()?;
        let mut to = bettor.try_borrow_mut_lamports()?;
        **from = from.checked_sub(pay).ok_or(MarketError::Overflow)?;
        **to = to.checked_add(pay).ok_or(MarketError::Overflow)?;
    }
    Ok(())
}

/// Accounts: market (writable), the market's creator (writable). Anyone may send it.
fn close(program_id: &Pubkey, accounts: &[AccountInfo], d: Data) -> ProgramResult {
    let m = account(accounts, 0)?;
    let to = account(accounts, 1)?;
    d.done()?;
    market_account(m, program_id)?;
    {
        let md = m.try_borrow_data()?;
        if md[market::OUTCOME] == OPEN {
            return err(MarketError::NotResolved);
        }
        if get_u64(&md, market::YES) != 0 || get_u64(&md, market::NO) != 0 {
            return err(MarketError::HasBets);
        }
        if md[market::CREATOR..market::CREATOR + 32] != *to.key.as_ref() || !to.is_writable {
            return err(MarketError::NotCreator);
        }
    }
    m.try_borrow_mut_data()?.fill(0);
    let mut from = m.try_borrow_mut_lamports()?;
    let mut dest = to.try_borrow_mut_lamports()?;
    **dest = dest.checked_add(**from).ok_or(MarketError::Overflow)?;
    **from = 0;
    Ok(())
}
