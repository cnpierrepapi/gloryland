//! Session 5 step 3: the feed program in Mollusk (the built .so in SBF_OUT_DIR). Every record the program
//! writes must equal, byte for byte, the record `glory_index` builds natively from the same inputs.

use glory_feed::{FeedError, RING, config, feed, ix};
use glory_index::feed::{FEED_RECORD_LEN, FeedRecord};
use glory_index::{Bases, FORMULA_VERSION, ONE, Parts, Status, index, rebase, status_for};
use mollusk_svm::Mollusk;
use mollusk_svm::result::{InstructionResult, ProgramResult};
use solana_account::Account;
use solana_instruction::{AccountMeta, Instruction};
use solana_pubkey::Pubkey;
use std::collections::BTreeMap;

const WORLD: [u8; 32] = [7; 32];
const BALANCE: u64 = 1_000_000_000;

struct T {
    m: Mollusk,
    program: Pubkey,
    cfg: Pubkey,
    auth: Pubkey,
    sup: Pubkey,
    accounts: BTreeMap<Pubkey, Account>,
    feeds: Vec<Pubkey>,
    cu: Vec<(String, u64)>,
}

/// A funded account of `space` bytes (the balance only has to cover rent; it never changes).
#[allow(deprecated)]
fn acct(space: usize, owner: &Pubkey) -> Account {
    Account::new(BALANCE, space, owner)
}

/// One `update` entry: the feed, its parts, and for a split the keeper's parts before and after it.
type Entry = (Pubkey, Parts, Option<(Parts, Parts)>);

fn parts(h: u64, food_milli: u128, s: u64) -> Parts {
    Parts {
        headcount: h,
        food: food_milli * (ONE.unsigned_abs() / 1000),
        skills: s,
    }
}

fn put_parts(d: &mut Vec<u8>, p: &Parts) {
    d.extend_from_slice(&p.headcount.to_le_bytes());
    d.extend_from_slice(&p.food.to_le_bytes());
    d.extend_from_slice(&p.skills.to_le_bytes());
}

fn custom(e: FeedError) -> ProgramResult {
    ProgramResult::Failure(solana_program_error::ProgramError::Custom(e as u32))
}

impl T {
    fn new() -> T {
        let program = Pubkey::new_unique();
        let mut m = Mollusk::new(&program, "glory_feed");
        m.compute_budget.compute_unit_limit = 1_400_000;
        let (cfg, auth, sup) = (
            Pubkey::new_unique(),
            Pubkey::new_unique(),
            Pubkey::new_unique(),
        );
        let mut accounts = BTreeMap::new();
        accounts.insert(cfg, acct(config::LEN, &program));
        for k in [auth, sup] {
            accounts.insert(k, acct(0, &Pubkey::default()));
        }
        T {
            m,
            program,
            cfg,
            auth,
            sup,
            accounts,
            feeds: Vec::new(),
            cu: Vec::new(),
        }
    }

    /// Run one instruction on the stored accounts; keep the resulting accounts only if it succeeded.
    fn run(&mut self, label: &str, data: Vec<u8>, metas: Vec<AccountMeta>) -> InstructionResult {
        let clock = self.m.sysvars.keyed_account_for_clock_sysvar();
        let keyed: Vec<(Pubkey, Account)> = metas
            .iter()
            .map(|a| {
                if a.pubkey == clock.0 {
                    clock.clone()
                } else {
                    (
                        a.pubkey,
                        self.accounts
                            .get(&a.pubkey)
                            .cloned()
                            .expect("known account"),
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
                if self.accounts.contains_key(k) {
                    self.accounts.insert(*k, a.clone());
                }
            }
        }
        self.cu.push((label.to_string(), r.compute_units_consumed));
        r
    }

    fn init(&mut self) -> InstructionResult {
        let mut d = vec![ix::INIT_CONFIG];
        d.extend_from_slice(self.sup.as_ref());
        d.extend_from_slice(&WORLD);
        let metas = vec![
            AccountMeta::new(self.cfg, false),
            AccountMeta::new_readonly(self.auth, true),
        ];
        self.run("init_config", d, metas)
    }

    fn new_feed_account(&mut self, owner: Pubkey) -> Pubkey {
        let k = Pubkey::new_unique();
        self.accounts.insert(k, acct(feed::LEN, &owner));
        k
    }

    fn create(
        &mut self,
        feed_key: Pubkey,
        people: u32,
        p: &Parts,
        signer: Pubkey,
    ) -> InstructionResult {
        let mut d = vec![ix::CREATE_FEED];
        d.extend_from_slice(&people.to_le_bytes());
        put_parts(&mut d, p);
        d.extend_from_slice(&(-300_000i64).to_le_bytes());
        let metas = vec![
            AccountMeta::new_readonly(self.cfg, false),
            AccountMeta::new(feed_key, false),
            AccountMeta::new_readonly(signer, true),
        ];
        self.run("create_feed", d, metas)
    }

    fn prompts(&mut self, update: u64, round: u8, hash: u8) -> InstructionResult {
        let mut d = vec![ix::COMMIT_PROMPTS];
        d.extend_from_slice(&update.to_le_bytes());
        d.push(round);
        d.extend_from_slice(&[hash; 32]);
        d.extend_from_slice(&11u32.to_le_bytes());
        let clock = self.m.sysvars.keyed_account_for_clock_sysvar().0;
        let metas = vec![
            AccountMeta::new(self.cfg, false),
            AccountMeta::new_readonly(self.sup, true),
            AccountMeta::new_readonly(clock, false),
        ];
        self.run("commit_prompts", d, metas)
    }

    fn replies(&mut self, update: u64, round: u8, hash: u8) -> InstructionResult {
        let mut d = vec![ix::COMMIT_REPLIES];
        d.extend_from_slice(&update.to_le_bytes());
        d.push(round);
        d.extend_from_slice(&[hash; 32]);
        d.extend_from_slice(&[hash ^ 0xff; 32]);
        d.extend_from_slice(&11u32.to_le_bytes());
        let metas = vec![
            AccountMeta::new(self.cfg, false),
            AccountMeta::new_readonly(self.sup, true),
        ];
        self.run("commit_replies", d, metas)
    }

    /// Both rounds committed for `update`.
    fn commit_all(&mut self, update: u64) {
        assert!(self.prompts(update, ix::NAMES, 1).program_result.is_ok());
        assert!(self.replies(update, ix::NAMES, 2).program_result.is_ok());
        assert!(self.prompts(update, ix::CHOICES, 3).program_result.is_ok());
        assert!(self.replies(update, ix::CHOICES, 4).program_result.is_ok());
    }

    fn update(&mut self, update: u64, next_commit: i64, entries: &[Entry]) -> InstructionResult {
        let mut d = vec![ix::UPDATE];
        d.extend_from_slice(&update.to_le_bytes());
        d.extend_from_slice(&(-300_000i64 + 5 * i64::try_from(update).unwrap()).to_le_bytes());
        d.extend_from_slice(&5u32.to_le_bytes());
        d.extend_from_slice(&[0xab; 32]);
        d.extend_from_slice(&[0xcd; 32]);
        d.extend_from_slice(&next_commit.to_le_bytes());
        d.push(u8::try_from(entries.len()).unwrap());
        let mut metas = vec![
            AccountMeta::new(self.cfg, false),
            AccountMeta::new_readonly(self.sup, true),
        ];
        for (k, p, split) in entries {
            match split {
                None => d.push(ix::PLAIN),
                Some(_) => d.push(ix::SPLIT),
            }
            put_parts(&mut d, p);
            if let Some((b, a)) = split {
                put_parts(&mut d, b);
                put_parts(&mut d, a);
            }
            metas.push(AccountMeta::new(*k, false));
        }
        self.run("update", d, metas)
    }

    fn feed_data(&self, k: &Pubkey) -> &[u8] {
        &self.accounts[k].data
    }

    fn latest(&self, k: &Pubkey) -> FeedRecord {
        let f = self.feed_data(k);
        let head = usize::from(f[feed::RING_HEAD]);
        let at = feed::RING + ((head + RING - 1) % RING) * FEED_RECORD_LEN;
        FeedRecord::from_bytes(&f[at..at + FEED_RECORD_LEN]).unwrap()
    }

    fn latest_bytes(&self, k: &Pubkey) -> Vec<u8> {
        let f = self.feed_data(k);
        let head = usize::from(f[feed::RING_HEAD]);
        let at = feed::RING + ((head + RING - 1) % RING) * FEED_RECORD_LEN;
        f[at..at + FEED_RECORD_LEN].to_vec()
    }
}

/// A world with three feeds at update 0.
fn three() -> (T, Vec<Parts>) {
    let mut t = T::new();
    assert!(t.init().program_result.is_ok());
    let start = vec![
        parts(522, 1000, 1),
        parts(613, 1001, 1),
        parts(552, 1002, 1),
    ];
    for (i, p) in start.iter().enumerate() {
        let k = t.new_feed_account(t.program);
        let r = t.create(k, u32::try_from(i).unwrap(), p, t.sup);
        assert!(r.program_result.is_ok(), "{:?}", r.program_result);
        t.feeds.push(k);
    }
    (t, start)
}

#[allow(clippy::too_many_arguments)]
fn native(
    update: u64,
    people: u32,
    p: Parts,
    bases: Bases,
    status: Status,
    years: u32,
    next: i64,
    state: [u8; 32],
    log: [u8; 32],
    year: i64,
) -> Vec<u8> {
    FeedRecord {
        world_id: WORLD,
        people_id: people,
        code_version: glory_feed::CODE_VERSION,
        formula_version: FORMULA_VERSION,
        update,
        world_year: year,
        years_covered: years,
        parts: p,
        bases,
        index: index(&p, &bases).unwrap(),
        status,
        state_fingerprint: state,
        log_hash: log,
        next_commit_unix: next,
    }
    .to_bytes()
    .to_vec()
}

#[test]
fn records_equal_the_engines_byte_for_byte() {
    let (mut t, start) = three();
    for (i, p) in start.iter().enumerate() {
        let k = t.feeds[i];
        let want = native(
            0,
            u32::try_from(i).unwrap(),
            *p,
            Bases::from_parts(p),
            Status::Live,
            0,
            0,
            [0; 32],
            [0; 32],
            -300_000,
        );
        assert_eq!(t.latest_bytes(&k), want, "create_feed record {i}");
        assert_eq!(t.latest(&k).index, 100 * ONE.unsigned_abs());
    }
    t.commit_all(1);
    // People 0 expands (food up), people 1 splits (half leave; flat at the split, then 5 years), people 2 holds.
    let after = [parts(560, 1860, 1), parts(330, 1864, 1), parts(553, 999, 1)];
    let split = (parts(613, 1001, 1), parts(307, 2001, 1));
    let k = t.feeds.clone();
    let r = t.update(
        1,
        1_000,
        &[
            (k[0], after[0], None),
            (k[1], after[1], Some(split)),
            (k[2], after[2], None),
        ],
    );
    assert!(r.program_result.is_ok(), "{:?}", r.program_result);
    println!(
        "update of 3 feeds (one split): {} CU",
        r.compute_units_consumed
    );
    for i in 0..3 {
        let mut bases = Bases::from_parts(&start[i]);
        let status = if i == 1 {
            bases = rebase(&split.0, &bases, &split.1).unwrap();
            Status::Rebased
        } else {
            status_for(100 * ONE.unsigned_abs(), index(&after[i], &bases).unwrap())
        };
        let want = native(
            1,
            u32::try_from(i).unwrap(),
            after[i],
            bases,
            status,
            5,
            1_000,
            [0xab; 32],
            [0xcd; 32],
            -299_995,
        );
        assert_eq!(t.latest_bytes(&k[i]), want, "update record {i}");
    }
    assert_eq!(
        t.latest(&k[0]).status,
        Status::Jump,
        "food x1.86 moves the index more than 8%"
    );
    assert_eq!(t.latest(&k[2]).status, Status::Live);
    // The split itself is flat: before and after parts at the same bases give the same index.
    let b1 = rebase(&split.0, &Bases::from_parts(&start[1]), &split.1).unwrap();
    assert_eq!(
        index(&split.1, &b1).unwrap(),
        index(&split.0, &Bases::from_parts(&start[1])).unwrap()
    );
}

#[test]
fn the_order_of_an_update_is_enforced() {
    let (mut t, start) = three();
    let k = t.feeds.clone();
    let plain = |p: Parts| vec![(k[0], p, None)];
    assert_eq!(
        t.update(1, 0, &plain(start[0])).program_result,
        custom(FeedError::RepliesMissing),
        "no commits"
    );
    assert_eq!(
        t.replies(1, ix::CHOICES, 4).program_result,
        custom(FeedError::WrongUpdate),
        "nothing committed for 1 yet"
    );
    assert_eq!(
        t.prompts(2, ix::CHOICES, 3).program_result,
        custom(FeedError::WrongUpdate),
        "skips update 1"
    );
    assert!(t.prompts(1, ix::NAMES, 1).program_result.is_ok());
    assert_eq!(
        t.prompts(1, ix::CHOICES, 3).program_result,
        custom(FeedError::PromptsMissing),
        "names replies first"
    );
    assert_eq!(
        t.replies(1, ix::CHOICES, 4).program_result,
        custom(FeedError::PromptsMissing),
        "choices prompts first"
    );
    assert!(t.replies(1, ix::NAMES, 2).program_result.is_ok());
    assert!(t.prompts(1, ix::CHOICES, 3).program_result.is_ok());
    assert!(
        t.prompts(1, ix::CHOICES, 3).program_result.is_ok(),
        "the same hash again is a no-op (a rerun)"
    );
    assert_eq!(
        t.prompts(1, ix::CHOICES, 9).program_result,
        custom(FeedError::AlreadyCommitted),
        "never another hash"
    );
    assert_eq!(
        t.prompts(1, ix::NAMES, 1).program_result,
        custom(FeedError::WrongUpdate),
        "no names after choices"
    );
    assert_eq!(
        t.update(1, 0, &plain(start[0])).program_result,
        custom(FeedError::RepliesMissing),
        "choices replies first"
    );
    assert!(t.replies(1, ix::CHOICES, 4).program_result.is_ok());
    assert!(t.update(1, 2_000, &plain(start[0])).program_result.is_ok());
    assert_eq!(
        t.update(1, 2_000, &plain(start[0])).program_result,
        custom(FeedError::OldUpdate),
        "a feed takes update 1 once"
    );
    assert_eq!(
        t.update(1, 2_001, &[(k[1], start[1], None)]).program_result,
        custom(FeedError::BatchMismatch),
        "a later batch must match"
    );
    assert!(
        t.update(1, 2_000, &[(k[1], start[1], None), (k[2], start[2], None)])
            .program_result
            .is_ok(),
        "second batch"
    );
    // Update 2: not before the published commit time.
    t.m.sysvars.clock.unix_timestamp = 1_999;
    assert_eq!(
        t.prompts(2, ix::NAMES, 1).program_result,
        custom(FeedError::TooEarly)
    );
    t.m.sysvars.clock.unix_timestamp = 2_000;
    assert!(
        t.prompts(2, ix::CHOICES, 3).program_result.is_ok(),
        "a round without names is fine"
    );
    assert_eq!(
        t.update(1, 2_000, &plain(start[0])).program_result,
        custom(FeedError::RepliesMissing),
        "update 1 is over"
    );
}

#[test]
fn only_the_supplier_and_only_real_feeds() {
    let (mut t, start) = three();
    assert_eq!(
        t.init().program_result,
        custom(FeedError::AlreadySetUp),
        "set up once"
    );
    let stranger = Pubkey::new_unique();
    t.accounts.insert(stranger, acct(0, &Pubkey::default()));
    let k = t.new_feed_account(t.program);
    assert_eq!(
        t.create(k, 9, &start[0], stranger).program_result,
        custom(FeedError::WrongSupplier)
    );
    let foreign_owner = Pubkey::new_unique();
    let fk = t.new_feed_account(foreign_owner);
    assert_eq!(
        t.create(fk, 9, &start[0], t.sup).program_result,
        custom(FeedError::WrongOwner)
    );
    assert_eq!(
        t.create(k, 9, &parts(0, 1000, 1), t.sup).program_result,
        custom(FeedError::BadInstruction),
        "no empty people"
    );
    assert!(t.create(k, 9, &start[0], t.sup).program_result.is_ok());
    assert_eq!(
        t.create(k, 9, &start[0], t.sup).program_result,
        custom(FeedError::AlreadySetUp)
    );
    // Supplier key present but not signing.
    let mut d = vec![ix::COMMIT_REPLIES];
    d.extend_from_slice(&1u64.to_le_bytes());
    d.push(ix::NAMES);
    d.extend_from_slice(&[0; 64]);
    d.extend_from_slice(&0u32.to_le_bytes());
    let r = t.run(
        "x",
        d,
        vec![
            AccountMeta::new(t.cfg, false),
            AccountMeta::new_readonly(t.sup, false),
        ],
    );
    assert_eq!(r.program_result, custom(FeedError::NotSigner));
    // A feed from another world cannot take this world's update.
    let mut d = vec![ix::INIT_CONFIG];
    d.extend_from_slice(t.sup.as_ref());
    d.extend_from_slice(&[9; 32]);
    let ocfg = Pubkey::new_unique();
    t.accounts.insert(ocfg, acct(config::LEN, &t.program));
    let cfg_main = t.cfg;
    t.cfg = ocfg;
    assert!(
        t.run(
            "init other",
            d,
            vec![
                AccountMeta::new(ocfg, false),
                AccountMeta::new_readonly(t.auth, true)
            ]
        )
        .program_result
        .is_ok()
    );
    let ofeed = t.new_feed_account(t.program);
    assert!(t.create(ofeed, 0, &start[0], t.sup).program_result.is_ok());
    t.cfg = cfg_main;
    t.commit_all(1);
    assert_eq!(
        t.update(1, 0, &[(ofeed, start[0], None)]).program_result,
        custom(FeedError::WrongWorld)
    );
}

#[test]
fn extinction_ends_a_feed_and_the_ring_keeps_the_last_16() {
    let (mut t, start) = three();
    let k = t.feeds.clone();
    for u in 1..=20u64 {
        t.commit_all(u);
        let dying = if u == 3 { parts(0, 0, 1) } else { start[1] };
        let mut entries = vec![(k[0], parts(522 + u, 1000, 1), None)];
        if u <= 3 {
            entries.push((k[1], dying, None));
        }
        let r = t.update(u, 0, &entries);
        assert!(
            r.program_result.is_ok(),
            "update {u}: {:?}",
            r.program_result
        );
    }
    assert_eq!(t.latest(&k[1]).status, Status::Extinct);
    assert_eq!(t.latest(&k[1]).index, 0);
    t.commit_all(21);
    assert_eq!(
        t.update(21, 0, &[(k[1], start[1], None)]).program_result,
        custom(FeedError::FeedEnded)
    );
    let f = t.feed_data(&k[0]);
    assert_eq!(usize::from(f[feed::RING_LEN]), RING);
    let updates: Vec<u64> = (0..RING)
        .map(|s| {
            FeedRecord::from_bytes(
                &f[feed::RING + s * FEED_RECORD_LEN..feed::RING + (s + 1) * FEED_RECORD_LEN],
            )
            .unwrap()
            .update
        })
        .collect();
    let mut sorted = updates.clone();
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        (5..=20).collect::<Vec<u64>>(),
        "the last 16 updates, oldest dropped"
    );
    assert_eq!(t.latest(&k[0]).update, 20);
}

#[test]
fn no_sol_moves_and_compute_is_measured() {
    let (mut t, start) = three();
    let before = t.accounts.clone();
    t.commit_all(1);
    let mut keys = t.feeds.clone();
    for i in 3..8u32 {
        let k = t.new_feed_account(t.program);
        assert!(t.create(k, i, &start[0], t.sup).program_result.is_ok());
        keys.push(k);
    }
    let entries: Vec<_> = keys
        .iter()
        .map(|k| (*k, parts(600, 1900, 1), None))
        .collect();
    let r = t.update(1, 0, &entries);
    assert!(r.program_result.is_ok(), "{:?}", r.program_result);
    println!("update of 8 feeds: {} CU", r.compute_units_consumed);
    assert!(r.compute_units_consumed < 1_400_000);
    for (k, a) in &before {
        let mut same = t.accounts[k].clone();
        same.data = a.data.clone();
        assert_eq!(
            &same, a,
            "only data may change, never the balance or the owner"
        );
    }
    for (label, cu) in &t.cu {
        if label != "update" {
            assert!(*cu < 200_000, "{label} {cu}");
        }
    }
    let max = |l: &str| {
        t.cu.iter()
            .filter(|(x, _)| x == l)
            .map(|(_, c)| *c)
            .max()
            .unwrap_or(0)
    };
    println!(
        "CU: init {} create_feed {} commit_prompts {} commit_replies {}",
        max("init_config"),
        max("create_feed"),
        max("commit_prompts"),
        max("commit_replies")
    );
}
