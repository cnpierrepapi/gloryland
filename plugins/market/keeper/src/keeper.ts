// The market plug-in's keeper (session 5): after every update it resolves that update's markets from the
// feed and opens the next update's markets, one per living people. It plugs into the runner through the
// runner's neutral after-update hook (runner/src/plugins.ts); the runner itself holds no money code.
//
// Public rules (his calls, 28 Nov): a market asks "will people X's index be at least LINE after update N?",
// LINE = the index now + 1%, rounded to 0.01; bets close 60 seconds before update N; settled only from the
// glory_feed account (plugins/market/program). The supplier key creates the market accounts and pays their
// rent; bettors pay for their own stake records.
import { ComputeBudgetProgram, Connection, Keypair, PublicKey, SystemProgram, Transaction, TransactionInstruction } from "@solana/web3.js";
import { rpc, sendTx } from "./sendtx.ts";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import { join } from "node:path";
import { Wallets } from "./wallets.ts";

export const MARKET_PROGRAM = "GF8Ssu8fGsnq1j6ohqs5dvBZrkV3AVe7pPKfErEBRbMB";
export const FEED_PROGRAM = "5EcvJji8Wr5beUCdv2MKCu5VFKe8G12SCfn9JY78RBwC";
export const MARKET_LEN = 170;
/** Lamports the keeper never spends on new markets (fees for settling, claiming and closing). */
export const KEEPER_RESERVE = Math.round(Number(process.env.MARKET_RESERVE_SOL ?? 0.03) * 1e9);
const ONE = 10n ** 12n;
const CENT = 10n ** 10n; // 0.01 at 10^12

type People = { id: number; status: string; index: string };
type State = { world_id: string; update: number; peoples: People[] };
export type AfterUpdate = { update: number; state: State; nextTickMs: number; dir: string };
export type Market = {
  address: string; people: number; update: number; line: string; closeUnix: number; resolved: boolean;
  /** Set once the market's rent is back with the supplier (settled with no bets) or it is kept (it took bets). */
  closed?: boolean; kept?: boolean; outcome?: string;
};

export function fixedToBig(s: string): bigint {
  const m = /^(\d+)\.(\d{12})$/.exec(s);
  if (!m) throw new Error(`not a 12-place fixed number: ${s}`);
  return BigInt(m[1]) * ONE + BigInt(m[2]);
}

export const bigToFixed = (v: bigint) => `${v / ONE}.${(v % ONE).toString().padStart(12, "0")}`;

/** LINE = index x 1.01, rounded to the nearest 0.01 (halves up). Exact integers throughout. */
export function lineFor(index: string): bigint {
  const x = fixedToBig(index) * 101n; // the line x 100
  const d = 100n * CENT;
  return ((x + d / 2n) / d) * CENT;
}

export const marketSeed = (tag: string, world: string, people: number, update: number) => `mk-${tag}-${world.slice(0, 8)}-${people}-${update}`;
/** glory_feed's public address rule (runner/src/solana.ts). */
export const feedSeed = (tag: string, world: string, people: number) => `gf-${tag}-${world.slice(0, 8)}-${people}`;

export function createMarketData(update: number, line: bigint, closeUnix: number): Buffer {
  const b = Buffer.alloc(1 + 8 + 16 + 8);
  b[0] = 0;
  b.writeBigUInt64LE(BigInt(update), 1);
  b.writeBigUInt64LE(line & ((1n << 64n) - 1n), 9);
  b.writeBigUInt64LE(line >> 64n, 17);
  b.writeBigInt64LE(BigInt(closeUnix), 25);
  return b;
}

function txSize(tx: Transaction): number {
  try {
    return tx.serializeMessage().length + 1 + 64;
  } catch (e) {
    if (e instanceof RangeError) return Number.POSITIVE_INFINITY;
    throw e;
  }
}

export class Keeper {
  name = "market";
  conn: Connection;
  supplier: Keypair;
  program: PublicKey;
  feedProgram: PublicKey;
  tag: string;
  stateDir: string;
  wallets: Wallets;
  constructor(o: { rpc: string; supplier: Keypair; tag: string; stateDir: string; fundLamports?: number; cap?: number; program?: string; feedProgram?: string }) {
    this.conn = new Connection(o.rpc, "confirmed");
    this.supplier = o.supplier;
    this.program = new PublicKey(o.program ?? MARKET_PROGRAM);
    this.feedProgram = new PublicKey(o.feedProgram ?? FEED_PROGRAM);
    this.tag = o.tag;
    this.stateDir = o.stateDir;
    this.wallets = new Wallets({ dir: o.stateDir, conn: this.conn, supplier: o.supplier, program: this.program, fundLamports: o.fundLamports ?? 30_000_000, cap: o.cap ?? 15 });
  }

  /** The plug-in's own web routes (/api/market/*). */
  http(req: IncomingMessage, res: ServerResponse, url: URL): Promise<boolean> {
    return this.wallets.http(req, res, url, this.stateDir);
  }

  private load(dir: string): Market[] {
    const f = join(dir, "markets.json");
    return existsSync(f) ? (JSON.parse(readFileSync(f, "utf8")) as Market[]) : [];
  }

  private save(dir: string, m: Market[]) {
    writeFileSync(join(dir, "markets.json"), JSON.stringify(m, null, 1));
  }

  /** Send instruction groups in as few transactions as fit (1,232 bytes each), three transactions in flight at a
   *  time, two in flight (each backs off on its own when the RPC says 429; three drew 100 429s on 29 Nov). `landed(first, count)` runs as each batch confirms,
   *  so the page can show progress instead of waiting for the last one. */
  private async sendAll(label: string, groups: TransactionInstruction[][], landed: (first: number, count: number) => void = () => {}) {
    const batches: [number, number][] = [];
    for (let i = 0; i < groups.length; ) {
      let n = groups.length - i;
      for (;;) {
        const tx = new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 1_400_000 }), ...groups.slice(i, i + n).flat());
        tx.feePayer = this.supplier.publicKey;
        tx.recentBlockhash = PublicKey.default.toBase58();
        if (txSize(tx) <= 1232 || n === 1) break;
        n--;
      }
      batches.push([i, n]);
      i += n;
    }
    let next = 0, failed: Error | null = null;
    const worker = async (k: number) => {
      await new Promise((r) => setTimeout(r, k * 250)); // stagger the first sends
      while (!failed && next < batches.length) {
        const [i, n] = batches[next++];
        try {
          const tx = new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 1_400_000 }), ...groups.slice(i, i + n).flat());
          const sig = await sendTx(this.conn, tx, [this.supplier]);
          console.log(`${label} ${i}..${i + n - 1}: ${sig}`);
          landed(i, n);
        } catch (e) {
          failed = e as Error;
        }
      }
    };
    await Promise.all([0, 1].map(worker));
    if (failed) throw failed;
  }

  /** The market program's `close` on settled markets with no bets: their rent goes back to the supplier. */
  private async closeIdle(dir: string) {
    const markets = this.load(dir);
    const cand = markets.filter((m) => m.resolved && !m.closed && !m.kept);
    if (!cand.length) return;
    const infos: Awaited<ReturnType<Connection["getMultipleAccountsInfo"]>> = [];
    for (let i = 0; i < cand.length; i += 100) infos.push(...(await rpc(() => this.conn.getMultipleAccountsInfo(cand.slice(i, i + 100).map((m) => new PublicKey(m.address))))));
    const ixs: TransactionInstruction[][] = [];
    const closing: Market[] = [];
    cand.forEach((m, i) => {
      const d = infos[i]?.data;
      if (!d) return void (m.closed = true);
      if (d[121] === 0) return; // not settled on chain yet
      m.outcome = ["open", "yes", "no", "refund"][d[121]];
      if (d.readBigUInt64LE(105) !== 0n || d.readBigUInt64LE(113) !== 0n) return void (m.kept = true);
      closing.push(m);
      ixs.push([new TransactionInstruction({
        programId: this.program,
        keys: [
          { pubkey: new PublicKey(m.address), isSigner: false, isWritable: true },
          { pubkey: this.supplier.publicKey, isSigner: false, isWritable: true },
        ],
        data: Buffer.from([4]),
      })]);
    });
    this.save(dir, markets);
    if (!ixs.length) return;
    const before = await rpc(() => this.conn.getBalance(this.supplier.publicKey));
    await this.sendAll("close markets", ixs, (first, count) => {
      for (const m of closing.slice(first, first + count)) m.closed = true;
      this.save(dir, markets);
      this.wallets.invalidate();
    });
    const after = await rpc(() => this.conn.getBalance(this.supplier.publicKey));
    console.log(`closed ${closing.length} settled markets with no bets: +${((after - before) / 1e9).toFixed(4)} SOL back to the supplier`);
  }

  async afterUpdate(x: AfterUpdate) {
    const w = x.state.world_id;
    const markets = this.load(x.dir);
    // 1. Open the next update's markets first, one per living people, so bets can start at once.
    const next = x.update + 1;
    const closeUnix = Math.floor(x.nextTickMs / 1000) - 60;
    const rent = await rpc(() => this.conn.getMinimumBalanceForRentExemption(MARKET_LEN));
    const opens: TransactionInstruction[][] = [];
    const fresh: Market[] = [];
    // Only peoples with a feed on chain can be settled, and only as many markets as the supplier can afford above
    // its reserve (29 Nov: devnet SOL is finite; the runner may hold newborn feeds back when it is short).
    const alive = x.state.peoples.filter((q) => q.status === "alive" && !markets.some((m) => m.people === q.id && m.update === next));
    const feedKeys = await Promise.all(alive.map((q) => PublicKey.createWithSeed(this.supplier.publicKey, feedSeed(this.tag, w, q.id), this.feedProgram)));
    const onChain = new Set<number>();
    for (let i = 0; i < feedKeys.length; i += 100) {
      const infos = await rpc(() => this.conn.getMultipleAccountsInfo(feedKeys.slice(i, i + 100)));
      infos.forEach((a, k) => { if (a) onChain.add(alive[i + k].id); });
    }
    const balance = await rpc(() => this.conn.getBalance(this.supplier.publicKey));
    const afford = Math.max(0, Math.floor((balance - KEEPER_RESERVE) / (rent + 10_000)));
    const chosen = alive.filter((q) => onChain.has(q.id)).slice(0, afford);
    if (chosen.length < alive.length) console.log(`markets for u${next}: ${chosen.length} of ${alive.length} (${alive.length - onChain.size} without a feed yet, supplier ${(balance / 1e9).toFixed(3)} SOL)`);
    for (const p of chosen) {
      const seed = marketSeed(this.tag, w, p.id, next);
      const address = await PublicKey.createWithSeed(this.supplier.publicKey, seed, this.program);
      const feed = await PublicKey.createWithSeed(this.supplier.publicKey, feedSeed(this.tag, w, p.id), this.feedProgram);
      const line = lineFor(p.index);
      opens.push([
        SystemProgram.createAccountWithSeed({ fromPubkey: this.supplier.publicKey, newAccountPubkey: address, basePubkey: this.supplier.publicKey, seed, lamports: rent, space: MARKET_LEN, programId: this.program }),
        new TransactionInstruction({
          programId: this.program,
          keys: [
            { pubkey: address, isSigner: false, isWritable: true },
            { pubkey: this.supplier.publicKey, isSigner: true, isWritable: false },
            { pubkey: feed, isSigner: false, isWritable: false },
          ],
          data: createMarketData(next, line, closeUnix),
        }),
      ]);
      fresh.push({ address: address.toBase58(), people: p.id, update: next, line: bigToFixed(line), closeUnix, resolved: false });
    }
    let openFailed: Error | null = null;
    if (opens.length) {
      const live: Market[] = [];
      // A failed open must not stop this update's markets from settling, so settle first, then report it.
      await this.sendAll(`open markets u${next}`, opens, (first, count) => {
        live.push(...fresh.slice(first, first + count));
        this.save(x.dir, [...markets, ...live]);
        this.wallets.invalidate();
      }).catch((e) => { openFailed = e as Error; console.error(`opening u${next} markets failed after ${live.length} of ${opens.length}: ${openFailed.message}`); });
      markets.push(...live);
    }
    // 2. Then settle this update's markets from the feed.
    const due = markets.filter((m) => m.update === x.update && !m.resolved);
    const resolves: TransactionInstruction[][] = [];
    for (const m of due) {
      const feed = await PublicKey.createWithSeed(this.supplier.publicKey, feedSeed(this.tag, w, m.people), this.feedProgram);
      resolves.push([
        new TransactionInstruction({
          programId: this.program,
          keys: [
            { pubkey: new PublicKey(m.address), isSigner: false, isWritable: true },
            { pubkey: feed, isSigner: false, isWritable: false },
          ],
          data: Buffer.from([2]),
        }),
      ]);
    }
    if (resolves.length) {
      await this.sendAll(`resolve u${x.update}`, resolves);
      for (const m of due) m.resolved = true;
      this.save(x.dir, markets);
      this.wallets.invalidate();
      // The demo accounts' winnings and refunds go straight back to them.
      await this.wallets.claimAll(due).catch((e) => console.error(`claims failed: ${(e as Error).message}`));
    }
    // 3. Give back the rent of every settled market that never took a bet, this update's and any older ones.
    await this.closeIdle(x.dir).catch((e) => console.error(`closing markets failed: ${(e as Error).message}`));
    if (openFailed) throw openFailed;
  }
}

/** The plug-in the runner loads (GLORY_PLUGINS). Same supplier key and run tag as the runner. */
export async function makePlugin(): Promise<Keeper> {
  const raw = process.env.GLORY_SUPPLIER_KEY ?? (process.env.GLORY_SUPPLIER_KEYFILE ? readFileSync(process.env.GLORY_SUPPLIER_KEYFILE, "utf8") : null);
  if (!raw) throw new Error("market keeper: no supplier key");
  const tag = /^[a-z0-9]{1,4}$/.test(process.env.GLORY_RUN_TAG ?? "") ? process.env.GLORY_RUN_TAG! : "w1";
  return new Keeper({
    rpc: process.env.SOLANA_RPC ?? "https://api.devnet.solana.com",
    supplier: Keypair.fromSecretKey(Uint8Array.from(JSON.parse(raw) as number[])),
    tag,
    stateDir: process.env.GLORY_STATE ?? "./state",
    fundLamports: Number(process.env.MARKET_FUND_LAMPORTS ?? 30_000_000),
    cap: Number(process.env.MARKET_MAX_WALLETS ?? 15),
  });
}
