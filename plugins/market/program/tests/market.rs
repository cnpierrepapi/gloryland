//! Session 5 step 4: the market plug-in in Mollusk, with real System Program transfers and feed accounts
//! built byte for byte the way glory_feed writes them.

use glory_index::feed::FeedRecord;
use glory_index::{Bases, FORMULA_VERSION, ONE, Parts, Status};
use glory_market::{
    FEED_PROGRAM, MarketError, NO_WON, REFUND, YES_WON, feed, ix, market, payout, stake,
};
use mollusk_svm::Mollusk;
use mollusk_svm::result::{InstructionResult, ProgramResult};
use solana_account::Account;
use solana_instruction4::{AccountMeta, Instruction};
use solana_pubkey::Pubkey;
use std::collections::BTreeMap;

const SOL: u64 = 1_000_000_000;
// Mollusk checks rent at mainnet's rate (6,960 per byte with the 128-byte overhead), above devnet's measured
// 5,080: (128 + 86) x 6,960 = 1,489,440 for a stake, (128 + 170) x 6,960 = 2,074,080 for a market.
const STAKE_RENT: u64 = 1_500_000;
const MARKET_RENT: u64 = 2_100_000;
const CLOSE: i64 = 10_000;

fn feed_program() -> Pubkey {
    Pubkey::new_from_array(FEED_PROGRAM.to_bytes())
}

fn custom(e: MarketError) -> ProgramResult {
    ProgramResult::Failure(solana_program_error::ProgramError::Custom(e as u32))
}

/// A feed account as glory_feed writes it: people `people`, a record for each (update, index) given.
fn feed_data(people: u32, records: &[(u64, u128)]) -> Vec<u8> {
    let mut d = vec![0u8; feed::LEN];
    d[..4].copy_from_slice(feed::MAGIC);
    d[4] = 1;
    d[feed::WORLD..feed::WORLD + 32].copy_from_slice(&[7; 32]);
    d[feed::PEOPLE..feed::PEOPLE + 4].copy_from_slice(&people.to_le_bytes());
    let parts = Parts {
        headcount: 600,
        food: ONE.unsigned_abs(),
        skills: 1,
    };
    for (slot, &(update, index)) in records.iter().enumerate() {
        let r = FeedRecord {
            world_id: [7; 32],
            people_id: people,
            code_version: 1,
            formula_version: FORMULA_VERSION,
            update,
            world_year: -300_000,
            years_covered: 5,
            parts,
            bases: Bases::from_parts(&parts),
            index,
            status: Status::Live,
            state_fingerprint: [0; 32],
            log_hash: [0; 32],
            next_commit_unix: 0,
        };
        let at = feed::RING + slot * feed::RECORD;
        d[at..at + feed::RECORD].copy_from_slice(&r.to_bytes());
    }
    d
}

fn idx(x100: u128) -> u128 {
    x100 * ONE.unsigned_abs() / 100
}

struct T {
    m: Mollusk,
    program: Pubkey,
    accounts: BTreeMap<Pubkey, Account>,
    creator: Pubkey,
    market: Pubkey,
    feed: Pubkey,
}

#[allow(deprecated)]
fn acct(bal: u64, space: usize, owner: &Pubkey) -> Account {
    Account::new(bal, space, owner)
}

impl T {
    /// A market on people 4, update 2, line 101.00, with its feed at update 1 (index 100).
    fn new() -> T {
        let program = Pubkey::new_unique();
        let m = Mollusk::new(&program, "glory_market");
        let (creator, market, feed) = (
            Pubkey::new_unique(),
            Pubkey::new_unique(),
            Pubkey::new_unique(),
        );
        let mut accounts = BTreeMap::new();
        accounts.insert(creator, acct(10 * SOL, 0, &Pubkey::default()));
        accounts.insert(market, acct(MARKET_RENT, market::LEN, &program));
        let mut f = acct(SOL, feed::LEN, &feed_program());
        f.data = feed_data(4, &[(0, idx(10_000)), (1, idx(10_000))]);
        accounts.insert(feed, f);
        let mut t = T {
            m,
            program,
            accounts,
            creator,
            market,
            feed,
        };
        let r = t.create(t.market, t.feed, 2, idx(10_100));
        assert!(r.program_result.is_ok(), "{:?}", r.program_result);
        t
    }

    fn run(&mut self, data: Vec<u8>, metas: Vec<AccountMeta>) -> InstructionResult {
        let clock = self.m.sysvars.keyed_account_for_clock_sysvar();
        let system = mollusk_svm::program::keyed_account_for_system_program();
        let keyed: Vec<(Pubkey, Account)> = metas
            .iter()
            .map(|a| {
                if a.pubkey == clock.0 {
                    clock.clone()
                } else if a.pubkey == system.0 {
                    system.clone()
                } else {
                    (
                        a.pubkey,
                        self.accounts.get(&a.pubkey).cloned().unwrap_or_default(),
                    )
                }
            })
            .collect();
        let r = self.m.process_instruction(
            &Instruction {
                program_id: self.program,
                accounts: metas,
                data,
            },
            &keyed,
        );
        if r.program_result.is_ok() {
            for (k, a) in &r.resulting_accounts {
                if *k != clock.0 && *k != system.0 {
                    self.accounts.insert(*k, a.clone());
                }
            }
        }
        r
    }

    fn create(
        &mut self,
        market: Pubkey,
        feed: Pubkey,
        update: u64,
        line: u128,
    ) -> InstructionResult {
        let mut d = vec![ix::CREATE_MARKET];
        d.extend_from_slice(&update.to_le_bytes());
        d.extend_from_slice(&line.to_le_bytes());
        d.extend_from_slice(&CLOSE.to_le_bytes());
        let metas = vec![
            AccountMeta::new(market, false),
            AccountMeta::new_readonly(self.creator, true),
            AccountMeta::new_readonly(feed, false),
        ];
        self.run(d, metas)
    }

    fn bettor(&mut self, sol: u64) -> Pubkey {
        let k = Pubkey::new_unique();
        self.accounts.insert(k, acct(sol, 0, &Pubkey::default()));
        k
    }

    fn stake_of(&self, bettor: &Pubkey) -> Pubkey {
        Pubkey::find_program_address(
            &[b"stake", self.market.as_ref(), bettor.as_ref()],
            &self.program,
        )
        .0
    }

    fn bet_with(
        &mut self,
        bettor: Pubkey,
        stake: Pubkey,
        side: u8,
        amount: u64,
    ) -> InstructionResult {
        let mut d = vec![ix::BET, side];
        d.extend_from_slice(&amount.to_le_bytes());
        d.extend_from_slice(&STAKE_RENT.to_le_bytes());
        let clock = self.m.sysvars.keyed_account_for_clock_sysvar().0;
        let system = mollusk_svm::program::keyed_account_for_system_program().0;
        let metas = vec![
            AccountMeta::new(self.market, false),
            AccountMeta::new(stake, false),
            AccountMeta::new(bettor, true),
            AccountMeta::new_readonly(system, false),
            AccountMeta::new_readonly(clock, false),
        ];
        self.run(d, metas)
    }

    fn bet(&mut self, bettor: Pubkey, side: u8, amount: u64) -> InstructionResult {
        let s = self.stake_of(&bettor);
        self.bet_with(bettor, s, side, amount)
    }

    fn post(&mut self, update: u64, x100: u128) {
        let f = self.accounts.get_mut(&self.feed).unwrap();
        f.data = feed_data(
            4,
            &[(0, idx(10_000)), (1, idx(10_000)), (update, idx(x100))],
        );
    }

    fn resolve_with(&mut self, feed: Pubkey) -> InstructionResult {
        let (m, f) = (self.market, feed);
        self.run(
            vec![ix::RESOLVE],
            vec![
                AccountMeta::new(m, false),
                AccountMeta::new_readonly(f, false),
            ],
        )
    }

    fn resolve(&mut self) -> InstructionResult {
        let f = self.feed;
        self.resolve_with(f)
    }

    fn claim_for(&mut self, stake: Pubkey, to: Pubkey) -> InstructionResult {
        let m = self.market;
        self.run(
            vec![ix::CLAIM],
            vec![
                AccountMeta::new(m, false),
                AccountMeta::new(stake, false),
                AccountMeta::new(to, false),
            ],
        )
    }

    fn claim(&mut self, bettor: Pubkey) -> InstructionResult {
        let s = self.stake_of(&bettor);
        self.claim_for(s, bettor)
    }

    fn bal(&self, k: &Pubkey) -> u64 {
        self.accounts[k].lamports
    }
}

#[test]
fn winners_share_the_pot_pro_rata_rounded_down_and_never_more_than_it() {
    let mut t = T::new();
    let (a, b, c) = (t.bettor(SOL), t.bettor(SOL), t.bettor(SOL));
    let market_start = t.bal(&t.market);
    for (who, side, amt) in [
        (a, ix::YES, 1_000_000),
        (b, ix::YES, 2_000_001),
        (c, ix::NO, 3_000_000),
    ] {
        let r = t.bet(who, side, amt);
        assert!(r.program_result.is_ok(), "{:?}", r.program_result);
    }
    assert!(
        t.bet(a, ix::YES, 333).program_result.is_ok(),
        "a second bet adds to the same stake"
    );
    assert_eq!(
        t.bal(&t.market),
        market_start + 6_000_334,
        "the pot is exactly the bets"
    );
    assert_eq!(
        t.resolve().program_result,
        custom(MarketError::UpdateNotPosted),
        "no update 2 yet"
    );
    t.post(2, 10_100); // exactly on the line: YES
    assert!(t.resolve().program_result.is_ok());
    assert_eq!(t.accounts[&t.market].data[market::OUTCOME], YES_WON);
    let before: Vec<u64> = [a, b, c].iter().map(|k| t.bal(k)).collect();
    for k in [a, b, c] {
        let r = t.claim(k);
        assert!(r.program_result.is_ok(), "{:?}", r.program_result);
    }
    let got: Vec<u64> = [a, b, c]
        .iter()
        .zip(&before)
        .map(|(k, b0)| t.bal(k) - b0)
        .collect();
    let (pot, yes) = (6_000_334u128, 3_000_334u128);
    assert_eq!(u128::from(got[0]), 1_000_333 * pot / yes);
    assert_eq!(u128::from(got[1]), 2_000_001 * pot / yes);
    assert_eq!(got[2], 0, "the losing side gets nothing");
    let paid: u64 = got.iter().sum();
    assert!(
        paid <= 6_000_334 && 6_000_334 - paid < 3,
        "rounding dust {} stays",
        6_000_334 - paid
    );
    assert_eq!(t.bal(&t.market), market_start + 6_000_334 - paid);
    assert_eq!(
        t.claim(a).program_result,
        custom(MarketError::AlreadyClaimed)
    );
}

#[test]
fn no_wins_below_the_line_and_a_one_sided_market_refunds() {
    let mut t = T::new();
    let (a, c) = (t.bettor(SOL), t.bettor(SOL));
    t.bet(a, ix::YES, 5_000);
    t.bet(c, ix::NO, 7_000);
    t.post(2, 10_099); // one hundredth under the line
    assert!(t.resolve().program_result.is_ok());
    assert_eq!(t.accounts[&t.market].data[market::OUTCOME], NO_WON);
    let c0 = t.bal(&c);
    assert!(t.claim(c).program_result.is_ok());
    assert_eq!(
        t.bal(&c) - c0,
        12_000,
        "the only NO stake takes the whole pot"
    );

    let mut u = T::new();
    let (x, y) = (u.bettor(SOL), u.bettor(SOL));
    u.bet(x, ix::YES, 4_000);
    u.bet(y, ix::YES, 6_000);
    u.post(2, 20_000);
    assert!(u.resolve().program_result.is_ok());
    assert_eq!(
        u.accounts[&u.market].data[market::OUTCOME],
        REFUND,
        "nobody took the other side"
    );
    for (k, amt) in [(x, 4_000), (y, 6_000)] {
        let b0 = u.bal(&k);
        assert!(u.claim(k).program_result.is_ok());
        assert_eq!(u.bal(&k) - b0, amt);
    }
}

#[test]
fn bets_close_on_time_and_only_while_open() {
    let mut t = T::new();
    let a = t.bettor(SOL);
    t.m.sysvars.clock.unix_timestamp = CLOSE - 1;
    assert!(
        t.bet(a, ix::YES, 1_000).program_result.is_ok(),
        "one second before the close"
    );
    t.m.sysvars.clock.unix_timestamp = CLOSE;
    assert_eq!(
        t.bet(a, ix::YES, 1_000).program_result,
        custom(MarketError::Closed),
        "at the close"
    );
    t.m.sysvars.clock.unix_timestamp = 0;
    assert_eq!(
        t.bet(a, ix::YES, 0).program_result,
        custom(MarketError::ZeroBet)
    );
    let b = t.bettor(SOL);
    t.bet(b, ix::NO, 1_000);
    t.post(2, 10_500);
    assert!(t.resolve().program_result.is_ok());
    assert_eq!(
        t.bet(a, ix::YES, 1_000).program_result,
        custom(MarketError::NotOpen),
        "after it resolved"
    );
    assert_eq!(
        t.resolve().program_result,
        custom(MarketError::NotOpen),
        "resolves once"
    );
}

#[test]
fn only_the_markets_own_feed_from_glory_feed_settles_it() {
    let mut t = T::new();
    let a = t.bettor(SOL);
    t.bet(a, ix::YES, 1_000);
    let c = t.bettor(SOL);
    t.bet(c, ix::NO, 1_000);
    // A look-alike feed owned by some other program.
    let fake = Pubkey::new_unique();
    let mut f = acct(SOL, feed::LEN, &Pubkey::new_unique());
    f.data = feed_data(4, &[(2, idx(99_999))]);
    t.accounts.insert(fake, f);
    assert_eq!(
        t.resolve_with(fake).program_result,
        custom(MarketError::NotAFeed)
    );
    // A real glory_feed account, but another people's.
    let other = Pubkey::new_unique();
    let mut g = acct(SOL, feed::LEN, &feed_program());
    g.data = feed_data(5, &[(2, idx(99_999))]);
    t.accounts.insert(other, g);
    assert_eq!(
        t.resolve_with(other).program_result,
        custom(MarketError::WrongFeed)
    );
    let m2 = Pubkey::new_unique();
    t.accounts
        .insert(m2, acct(MARKET_RENT, market::LEN, &t.program));
    assert_eq!(
        t.create(m2, fake, 3, idx(10_100)).program_result,
        custom(MarketError::NotAFeed)
    );
    assert_eq!(
        t.create(m2, t.feed, 1, idx(10_100)).program_result,
        custom(MarketError::UpdateAlreadyPosted),
        "only future updates"
    );
    assert_eq!(
        t.create(t.market, t.feed, 5, idx(10_100)).program_result,
        custom(MarketError::AlreadySetUp)
    );
}

#[test]
fn a_stake_pays_only_its_own_bettor_once() {
    let mut t = T::new();
    let (a, c, thief) = (t.bettor(SOL), t.bettor(SOL), t.bettor(SOL));
    t.bet(a, ix::YES, 1_000);
    t.bet(c, ix::NO, 1_000);
    let wrong = t.stake_of(&c);
    assert_eq!(
        t.bet_with(a, wrong, ix::YES, 1_000).program_result,
        custom(MarketError::WrongStake),
        "another bettor's stake address"
    );
    assert_eq!(t.claim(a).program_result, custom(MarketError::NotResolved));
    t.post(2, 11_000);
    assert!(t.resolve().program_result.is_ok());
    let sa = t.stake_of(&a);
    assert_eq!(
        t.claim_for(sa, thief).program_result,
        custom(MarketError::WrongStake),
        "a's winnings never go to someone else"
    );
    let a0 = t.bal(&a);
    assert!(
        t.claim_for(sa, a).program_result.is_ok(),
        "anyone may send it; a is paid"
    );
    assert_eq!(t.bal(&a) - a0, 2_000);
    assert_eq!(t.accounts[&sa].data[stake::CLAIMED], 1);
}

#[test]
fn payout_rule_edges() {
    assert_eq!(payout(YES_WON, 1, 0, 3, 3), Some(2), "1 x 6 / 3");
    assert_eq!(
        payout(YES_WON, 1, 0, 7, 3),
        Some(1),
        "1 x 10 / 7 rounds down"
    );
    assert_eq!(
        payout(NO_WON, 5, 0, 5, 5),
        Some(0),
        "a YES stake gets nothing when NO wins"
    );
    assert_eq!(payout(REFUND, 2, 3, 0, 5), Some(5));
    assert_eq!(payout(0, 1, 1, 1, 1), None, "not resolved");
    assert_eq!(
        payout(YES_WON, u64::MAX, 0, u64::MAX, u64::MAX),
        None,
        "too big for u64 is refused, not wrapped"
    );
}

impl T {
    fn close_to(&mut self, to: Pubkey) -> InstructionResult {
        let m = self.market;
        self.run(
            vec![ix::CLOSE],
            vec![AccountMeta::new(m, false), AccountMeta::new(to, false)],
        )
    }
}

#[test]
fn a_settled_market_with_no_bets_gives_its_rent_back_to_its_creator() {
    let mut t = T::new();
    let c = t.creator;
    assert_eq!(
        t.close_to(c).program_result,
        custom(MarketError::NotResolved)
    );
    t.post(2, 10_200);
    assert!(t.resolve().program_result.is_ok());
    let stranger = t.bettor(SOL);
    assert_eq!(
        t.close_to(stranger).program_result,
        custom(MarketError::NotCreator)
    );
    let (before, rent) = (t.bal(&c), t.bal(&t.market.clone()));
    assert!(t.close_to(c).program_result.is_ok());
    assert_eq!(t.bal(&c), before + rent);
    assert_eq!(t.bal(&t.market.clone()), 0);
}

#[test]
fn a_market_that_took_bets_is_never_closed() {
    let mut t = T::new();
    let a = t.bettor(SOL);
    assert!(t.bet(a, ix::YES, 5_000).program_result.is_ok());
    t.post(2, 10_200);
    assert!(t.resolve().program_result.is_ok());
    assert!(t.claim(a).program_result.is_ok());
    let c = t.creator;
    assert_eq!(t.close_to(c).program_result, custom(MarketError::HasBets));
}
