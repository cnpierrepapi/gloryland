// The real chain: glory_feed on Solana devnet (programs/glory_feed). Same three calls as LocalChain, in the
// same order, plus `prepare` (make the config and the start feeds once; finish an update a crash left half
// posted). The supplier pays for every account it creates here; the program itself holds and moves no SOL.
//
// Addresses are derived from the supplier key and a seed that includes a public run tag and the world id, so
// anyone can find them: config "gc-<tag>-<first 8 hex of world id>", feed "gf-<tag>-<first 8 hex>-<people>".
// Every fresh start has the same world id, so the tag (GLORY_RUN_TAG: "t1" for test runs, "w1" for the live
// world) keeps a test run off the live world's accounts.
import {
  ComputeBudgetProgram,
  Connection,
  Keypair,
  PublicKey,
  SystemProgram,
  SYSVAR_CLOCK_PUBKEY,
  Transaction,
  TransactionInstruction,
} from "@solana/web3.js";
import { rpc, sendTx } from "./sendtx.ts";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { sha256hex } from "./canon.ts";
import type { Chain, Round } from "./chain.ts";
import type { WorldState } from "./engine.ts";

export const CONFIG_LEN = 384;
export const FEED_LEN = 3816;
/** Lamports the supplier never spends on new feeds: update fees plus the market plug-in's float (GLORY_FEED_RESERVE_SOL). */
export const FEED_RESERVE = Math.round(Number(process.env.GLORY_FEED_RESERVE_SOL ?? 0.35) * 1e9);
export const FEED_LATEST = 89;
export const CONFIG_UPDATE = 101;
const FEED_RING_HEAD = 98;
const FEED_RING = 104;
const RECORD_LEN = 232;
const RECORD_STATUS = 159;
const STATUS_EXTINCT = 3;
const TX_LIMIT = 1232;
const ONE = 10n ** 12n;
const TOO_EARLY = 9;

export type PartsJson = { headcount: number; food: string; skills: number };

/** "1.864000000000" (glory_run's fixed point, 12 places) -> the exact integer at 10^12. */
export function fixedToBig(s: string): bigint {
  const m = /^(\d+)\.(\d{12})$/.exec(s);
  if (!m) throw new Error(`not a 12-place fixed number: ${s}`);
  return BigInt(m[1]) * ONE + BigInt(m[2]);
}

class Bytes {
  parts: Buffer[] = [];
  u8(v: number) { this.parts.push(Buffer.from([v])); return this; }
  u32(v: number) { const b = Buffer.alloc(4); b.writeUInt32LE(v); this.parts.push(b); return this; }
  u64(v: bigint | number) { const b = Buffer.alloc(8); b.writeBigUInt64LE(BigInt(v)); this.parts.push(b); return this; }
  i64(v: bigint | number) { const b = Buffer.alloc(8); b.writeBigInt64LE(BigInt(v)); this.parts.push(b); return this; }
  u128(v: bigint) { const b = Buffer.alloc(16); b.writeBigUInt64LE(v & ((1n << 64n) - 1n)); b.writeBigUInt64LE(v >> 64n, 8); this.parts.push(b); return this; }
  raw(b: Buffer | Uint8Array) { this.parts.push(Buffer.from(b)); return this; }
  hex32(h: string) { const b = Buffer.from(h, "hex"); if (b.length !== 32) throw new Error(`not 32 bytes: ${h}`); return this.raw(b); }
  parts32(p: PartsJson) { return this.u64(p.headcount).u128(fixedToBig(p.food)).u64(p.skills); }
  done() { return Buffer.concat(this.parts); }
}

export const data = {
  init: (supplier: PublicKey, world: string) => new Bytes().u8(0).raw(supplier.toBuffer()).hex32(world).done(),
  create: (people: number, p: PartsJson, year: number) => new Bytes().u8(1).u32(people).parts32(p).i64(year).done(),
  prompts: (update: number, round: number, hash: string, calls: number) => new Bytes().u8(2).u64(update).u8(round).hex32(hash).u32(calls).done(),
  replies: (update: number, round: number, hash: string, ids: string, calls: number) => new Bytes().u8(3).u64(update).u8(round).hex32(hash).hex32(ids).u32(calls).done(),
};

export type Entry = { people: number; parts: PartsJson; split?: { before: PartsJson; after: PartsJson } };

export function updateData(update: number, s: WorldState, years: number, nextCommit: number, entries: Entry[]): Buffer {
  const b = new Bytes().u8(4).u64(update).i64(s.year).u32(years).hex32(s.state_hash).hex32(s.log_hash).i64(nextCommit).u8(entries.length);
  for (const e of entries) {
    b.u8(e.split ? 1 : 0).parts32(e.parts);
    if (e.split) b.parts32(e.split.before).parts32(e.split.after);
  }
  return b.done();
}

/** Signed size of a one-signer transaction; web3.js throws (RangeError) past 1,232 bytes, which counts as too big. */
export function txSize(tx: Transaction): number {
  try {
    return tx.serializeMessage().length + 1 + 64;
  } catch (e) {
    if (e instanceof RangeError) return Number.POSITIVE_INFINITY;
    throw e;
  }
}

export const roundByte = (r: Round) => (r === "names" ? 0 : 1);
export const RUN_TAG = /^[a-z0-9]{1,4}$/.test(process.env.GLORY_RUN_TAG ?? "") ? process.env.GLORY_RUN_TAG! : "w1";
export const configSeed = (world: string, tag = RUN_TAG) => `gc-${tag}-${world.slice(0, 8)}`;
export const feedSeed = (world: string, people: number, tag = RUN_TAG) => `gf-${tag}-${world.slice(0, 8)}-${people}`;

export type SplitJson = { people: number; new_people: number; before: PartsJson; after: PartsJson; new: PartsJson };
export type StepState = WorldState & { world_id: string; splits?: SplitJson[] };

/** Each people's parts as the feed takes them. */
export const partsOf = (p: WorldState["peoples"][number]): PartsJson => ({ headcount: p.headcount, food: p.food, skills: p.skills });

export class SolanaChain implements Chain {
  conn: Connection;
  supplier: Keypair;
  program: PublicKey;
  dir: string;
  years: number;
  log: (s: string) => void;
  constructor(o: { rpc: string; supplier: Keypair; program: PublicKey; dir: string; years: number; log?: (s: string) => void }) {
    this.conn = new Connection(o.rpc, "confirmed");
    this.supplier = o.supplier;
    this.program = o.program;
    this.dir = o.dir;
    this.years = o.years;
    this.log = o.log ?? ((s) => console.log(s));
  }

  private world(): string {
    const f = join(this.dir, "world_id.txt");
    if (!existsSync(f)) throw new Error("world id unknown: prepare() first");
    return readFileSync(f, "utf8").trim();
  }

  async address(seed: string) {
    return PublicKey.createWithSeed(this.supplier.publicKey, seed, this.program);
  }

  private async send(label: string, ixs: TransactionInstruction[]): Promise<string> {
    for (let tries = 0; ; tries++) {
      const tx = new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 1_400_000 }), ...ixs);
      try {
        const sig = await sendTx(this.conn, tx, [this.supplier]);
        this.log(`${label}: ${sig}`);
        return sig;
      } catch (e) {
        const msg = String((e as Error).message ?? e);
        // The chain's clock can trail the wall clock by a second or two at the tick: wait and retry.
        if (msg.includes(`custom program error: 0x${TOO_EARLY.toString(16)}`) && tries < 30) {
          await new Promise((r) => setTimeout(r, 2000));
          continue;
        }
        throw new Error(`${label} failed: ${msg}`);
      }
    }
  }

  private async createIx(seed: string, space: number): Promise<TransactionInstruction> {
    const rent = await rpc(() => this.conn.getMinimumBalanceForRentExemption(space));
    return SystemProgram.createAccountWithSeed({
      fromPubkey: this.supplier.publicKey,
      newAccountPubkey: await this.address(seed),
      basePubkey: this.supplier.publicKey,
      seed,
      lamports: rent,
      space,
      programId: this.program,
    });
  }

  private feedIx(update: number, feeds: PublicKey[], s: StepState, nextCommit: number, entries: Entry[], cfg: PublicKey) {
    return new TransactionInstruction({
      programId: this.program,
      keys: [
        { pubkey: cfg, isSigner: false, isWritable: true },
        { pubkey: this.supplier.publicKey, isSigner: true, isWritable: false },
        ...feeds.map((pubkey) => ({ pubkey, isSigner: false, isWritable: true })),
      ],
      data: updateData(update, s, this.years, nextCommit, entries),
    });
  }

  /** The feed's last posted update and whether it has ended (extinct), or null if it does not exist yet. */
  async feedInfo(people: number): Promise<{ latest: bigint; ended: boolean } | null> {
    return (await this.feedInfos([people])).get(people) ?? null;
  }

  /** Every listed feed in one or a few calls (100 accounts per call), instead of one call per people. */
  async feedInfos(ids: number[]): Promise<Map<number, { latest: bigint; ended: boolean } | null>> {
    const w = this.world();
    const keys = await Promise.all(ids.map((id) => this.address(feedSeed(w, id))));
    const out = new Map<number, { latest: bigint; ended: boolean } | null>();
    for (let i = 0; i < keys.length; i += 100) {
      const infos = await rpc(() => this.conn.getMultipleAccountsInfo(keys.slice(i, i + 100)));
      infos.forEach((a, k) => {
        if (!a) return out.set(ids[i + k], null);
        const head = a.data[FEED_RING_HEAD];
        const last = FEED_RING + ((head + 15) % 16) * RECORD_LEN;
        out.set(ids[i + k], { latest: a.data.readBigUInt64LE(FEED_LATEST), ended: a.data[last + RECORD_STATUS] === STATUS_EXTINCT });
      });
    }
    return out;
  }

  async feedLatest(people: number): Promise<bigint | null> {
    return (await this.feedInfo(people))?.latest ?? null;
  }

  /** Where everything lives on chain, for the website's links (no secrets). */
  async describe(peopleIds: number[]) {
    const f = join(this.dir, "world_id.txt");
    if (!existsSync(f)) return { cluster: "devnet", feedProgram: this.program.toBase58() };
    const w = this.world();
    const feeds: Record<number, string> = {};
    for (const id of peopleIds) feeds[id] = (await this.address(feedSeed(w, id))).toBase58();
    return { cluster: "devnet", feedProgram: this.program.toBase58(), supplier: this.supplier.publicKey.toBase58(), tag: RUN_TAG, worldId: w, config: (await this.address(configSeed(w))).toBase58(), feeds };
  }

  async configUpdate(): Promise<bigint | null> {
    const a = await rpc(async () => this.conn.getAccountInfo(await this.address(configSeed(this.world()))));
    return a ? a.data.readBigUInt64LE(CONFIG_UPDATE) : null;
  }

  private async createFeed(people: number, p: PartsJson, year: number) {
    const w = this.world();
    const cfg = await this.address(configSeed(w));
    const feed = await this.address(feedSeed(w, people));
    const ix = new TransactionInstruction({
      programId: this.program,
      keys: [
        { pubkey: cfg, isSigner: false, isWritable: false },
        { pubkey: feed, isSigner: false, isWritable: true },
        { pubkey: this.supplier.publicKey, isSigner: true, isWritable: false },
      ],
      data: data.create(people, p, year),
    });
    await this.send(`create_feed ${people}`, [await this.createIx(feedSeed(w, people), FEED_LEN), ix]);
  }

  /**
   * Feeds for newborn peoples, within what the supplier can afford (29 Nov: devnet SOL is finite). A feed locks
   * FEED_LEN of rent for the people's whole life, so the supplier keeps a reserve (update fees and the market
   * plug-in's float) and births that don't fit wait in pending_feeds.json. They get their feed later, oldest
   * first, made from their birth numbers, so the index on chain still matches the engine's. A waiting people that
   * splits again before then has moved bases and stays off chain; a people with no feed is simply not posted.
   */
  private async birthFeeds(s: StepState, splits: NonNullable<StepState["splits"]>) {
    const f = join(this.dir, "pending_feeds.json");
    type Birth = { people: number; parts: PartsJson; year: number };
    let pending: Birth[] = existsSync(f) ? (JSON.parse(readFileSync(f, "utf8")) as Birth[]) : [];
    const resplit = new Set(splits.map((sp) => sp.people));
    const gone = pending.filter((b) => resplit.has(b.people));
    if (gone.length) console.log(`off chain for good (split again before their feed): people ${gone.map((b) => b.people).join(", ")}`);
    const alive = new Set(s.peoples.filter((p) => p.status === "alive").map((p) => p.id));
    pending = pending.filter((b) => !resplit.has(b.people) && alive.has(b.people));
    const queue: Birth[] = [...pending, ...splits.map((sp) => ({ people: sp.new_people, parts: sp.new, year: s.year - this.years }))];
    if (!queue.length) return writeFileSync(f, "[]");
    const have = await this.feedInfos(queue.map((b) => b.people));
    const rent = await rpc(() => this.conn.getMinimumBalanceForRentExemption(FEED_LEN));
    let balance = await rpc(() => this.conn.getBalance(this.supplier.publicKey));
    const wait: Birth[] = [];
    for (const b of queue) {
      if (have.get(b.people) != null) continue;
      if (balance - rent < FEED_RESERVE) { wait.push(b); continue; }
      await this.createFeed(b.people, b.parts, b.year);
      balance -= rent + 10_000;
    }
    writeFileSync(f, JSON.stringify(wait));
    if (wait.length) console.log(`feeds waiting for SOL: ${wait.length} (people ${wait.map((b) => b.people).join(", ")}); supplier ${(balance / 1e9).toFixed(3)} SOL`);
  }

  /** Once per world: the config account and the start peoples' feeds, from the state before update 1. */
  async prepare(s: StepState) {
    writeFileSync(join(this.dir, "world_id.txt"), s.world_id);
    const w = s.world_id;
    const cfg = await this.address(configSeed(w));
    if (!(await rpc(() => this.conn.getAccountInfo(cfg)))) {
      const init = new TransactionInstruction({
        programId: this.program,
        keys: [
          { pubkey: cfg, isSigner: false, isWritable: true },
          { pubkey: this.supplier.publicKey, isSigner: true, isWritable: false },
        ],
        data: data.init(this.supplier.publicKey, w),
      });
      await this.send("init_config", [await this.createIx(configSeed(w), CONFIG_LEN), init]);
    }
    if (s.update === 0) {
      const have = await this.feedInfos(s.peoples.map((p) => p.id));
      for (const p of s.peoples) if (have.get(p.id) == null) await this.createFeed(p.id, partsOf(p), s.year);
    }
    // A crash after the engine stepped but before every feed was posted: finish that update first.
    const f = join(this.dir, "last_step.json");
    if (existsSync(f)) {
      const last = JSON.parse(readFileSync(f, "utf8")) as { update: number; nextCommitUnix: number; state: StepState };
      if (last.update === s.update) await this.postUpdate(last.update, last.state, last.nextCommitUnix);
    }
  }

  async commitPrompts(update: number, round: Round, hash: string, calls: number) {
    const cfg = await this.address(configSeed(this.world()));
    await this.send(`commit_prompts u${update} ${round}`, [
      new TransactionInstruction({
        programId: this.program,
        keys: [
          { pubkey: cfg, isSigner: false, isWritable: true },
          { pubkey: this.supplier.publicKey, isSigner: true, isWritable: false },
          { pubkey: SYSVAR_CLOCK_PUBKEY, isSigner: false, isWritable: false },
        ],
        data: data.prompts(update, roundByte(round), hash, calls),
      }),
    ]);
  }

  async commitReplies(update: number, round: Round, hash: string, requestIds: (string | null)[], calls: number) {
    const cfg = await this.address(configSeed(this.world()));
    const ids = sha256hex(JSON.stringify(requestIds));
    await this.send(`commit_replies u${update} ${round}`, [
      new TransactionInstruction({
        programId: this.program,
        keys: [
          { pubkey: cfg, isSigner: false, isWritable: true },
          { pubkey: this.supplier.publicKey, isSigner: true, isWritable: false },
        ],
        data: data.replies(update, roundByte(round), hash, ids, calls),
      }),
    ]);
  }

  /** New peoples' feeds first (from their parts at the split), then every open feed, in batches that fit. */
  async postUpdate(update: number, state: WorldState, nextCommitUnix: number) {
    const s = state as StepState;
    writeFileSync(join(this.dir, "last_step.json"), JSON.stringify({ update, nextCommitUnix, state: s }));
    const w = this.world();
    const cfg = await this.address(configSeed(w));
    const splits = s.splits ?? [];
    await this.birthFeeds(s, splits);
    const infos = await this.feedInfos(s.peoples.map((p) => p.id));
    const entries: Entry[] = [];
    for (const p of s.peoples) {
      const info = infos.get(p.id) ?? null;
      // No feed (gone before it had one), already posted (a rerun), or ended (extinct earlier).
      if (info === null || info.latest >= BigInt(update) || info.ended) continue;
      if (p.status === "merged") continue;
      const sp = splits.find((x) => x.people === p.id);
      entries.push({ people: p.id, parts: partsOf(p), split: sp ? { before: sp.before, after: sp.after } : undefined });
    }
    // An extinct people posts its zero once; the program then ends that feed.
    let i = 0;
    while (i < entries.length) {
      let n = entries.length - i;
      for (;;) {
        const batch = entries.slice(i, i + n);
        const feeds = await Promise.all(batch.map((e) => this.address(feedSeed(w, e.people))));
        const ix = this.feedIx(update, feeds, s, nextCommitUnix, batch, cfg);
        const tx = new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 1_400_000 }), ix);
        tx.feePayer = this.supplier.publicKey;
        tx.recentBlockhash = PublicKey.default.toBase58();
        const size = txSize(tx);
        if (size <= TX_LIMIT || n === 1) {
          await this.send(`update u${update} feeds ${batch[0].people}..${batch.at(-1)!.people} (${size} B)`, [ix]);
          break;
        }
        n--;
      }
      i += n;
    }
  }
}

/** The supplier key from GLORY_SUPPLIER_KEY (the JSON array) or the file GLORY_SUPPLIER_KEYFILE. Never logged. */
export function loadSupplier(): Keypair {
  const raw = process.env.GLORY_SUPPLIER_KEY ?? (process.env.GLORY_SUPPLIER_KEYFILE ? readFileSync(process.env.GLORY_SUPPLIER_KEYFILE, "utf8") : null);
  if (!raw) throw new Error("no supplier key: set GLORY_SUPPLIER_KEY or GLORY_SUPPLIER_KEYFILE");
  return Keypair.fromSecretKey(Uint8Array.from(JSON.parse(raw) as number[]));
}
