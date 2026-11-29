// The market plug-in's demo accounts (his call, 28 Nov): a mock email sign-in that makes a server wallet per email,
// funded with a little devnet SOL from the supplier, so a visitor can bet without any wallet of their own. The
// server signs that wallet's bets; winnings are claimed for it after each update. Demo only: no email check.
//
// Routes: POST /api/market/signin {email}; GET /api/market/me; POST /api/market/bet {market, side, sol};
//         GET /api/market/list (open and recent markets with their pots, read from chain).
import { Connection, Keypair, PublicKey, SystemProgram, SYSVAR_CLOCK_PUBKEY, Transaction, TransactionInstruction } from "@solana/web3.js";
import { rpc, sendTx } from "./sendtx.ts";
import { createHash, randomBytes } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import { join } from "node:path";
import type { Market } from "./keeper.ts";

export const STAKE_LEN = 86;
const OUTCOMES = ["open", "yes", "no", "refund"];

function json(res: ServerResponse, status: number, body: unknown) {
  res.writeHead(status, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
  res.end(JSON.stringify(body));
}

async function body(req: IncomingMessage): Promise<Record<string, unknown>> {
  let s = "";
  for await (const chunk of req) {
    s += chunk;
    if (s.length > 4096) throw new Error("body too large");
  }
  return s ? (JSON.parse(s) as Record<string, unknown>) : {};
}

export const stakeAddress = (program: PublicKey, market: PublicKey, bettor: PublicKey) =>
  PublicKey.findProgramAddressSync([Buffer.from("stake"), market.toBuffer(), bettor.toBuffer()], program)[0];

export function betIx(program: PublicKey, market: PublicKey, bettor: PublicKey, yes: boolean, lamports: bigint, rent: number) {
  const d = Buffer.alloc(18);
  d[0] = 1;
  d[1] = yes ? 1 : 0;
  d.writeBigUInt64LE(lamports, 2);
  d.writeBigUInt64LE(BigInt(rent), 10);
  return new TransactionInstruction({
    programId: program,
    data: d,
    keys: [
      { pubkey: market, isSigner: false, isWritable: true },
      { pubkey: stakeAddress(program, market, bettor), isSigner: false, isWritable: true },
      { pubkey: bettor, isSigner: true, isWritable: true },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
      { pubkey: SYSVAR_CLOCK_PUBKEY, isSigner: false, isWritable: false },
    ],
  });
}

export function claimIx(program: PublicKey, market: PublicKey, bettor: PublicKey) {
  return new TransactionInstruction({
    programId: program,
    data: Buffer.from([3]),
    keys: [
      { pubkey: market, isSigner: false, isWritable: true },
      { pubkey: stakeAddress(program, market, bettor), isSigner: false, isWritable: true },
      { pubkey: bettor, isSigner: false, isWritable: true },
    ],
  });
}

export class Wallets {
  dir: string;
  conn: Connection;
  supplier: Keypair;
  program: PublicKey;
  fund: number;
  cap: number;
  private listCache: { at: number; body: unknown } | null = null;
  constructor(o: { dir: string; conn: Connection; supplier: Keypair; program: PublicKey; fundLamports: number; cap: number }) {
    this.dir = join(o.dir, "wallets");
    this.conn = o.conn;
    this.supplier = o.supplier;
    this.program = o.program;
    this.fund = o.fundLamports;
    this.cap = o.cap;
    mkdirSync(this.dir, { recursive: true });
  }

  private sessions(): Record<string, string> {
    const f = join(this.dir, "sessions.json");
    return existsSync(f) ? (JSON.parse(readFileSync(f, "utf8")) as Record<string, string>) : {};
  }

  private keyOf(id: string): Keypair {
    return Keypair.fromSecretKey(Uint8Array.from(JSON.parse(readFileSync(join(this.dir, `${id}.json`), "utf8")) as number[]));
  }

  /** Drop the cached market list (the keeper calls this whenever markets.json changes). */
  invalidate() {
    this.listCache = null;
  }

  /** getMultipleAccountsInfo in chunks of 100, the RPC's limit per call. */
  private async many(keys: PublicKey[]) {
    const out: Awaited<ReturnType<Connection["getMultipleAccountsInfo"]>> = [];
    for (let i = 0; i < keys.length; i += 100) out.push(...(await rpc(() => this.conn.getMultipleAccountsInfo(keys.slice(i, i + 100)))));
    return out;
  }

  ids(): string[] {
    return readdirSync(this.dir).filter((f) => /^[0-9a-f]{16}\.json$/.test(f)).map((f) => f.slice(0, 16));
  }

  private auth(req: IncomingMessage): string | null {
    const t = /^Bearer ([0-9a-f]{48})$/.exec(req.headers.authorization ?? "")?.[1];
    return t ? (this.sessions()[t] ?? null) : null;
  }

  private markets(stateDir: string): Market[] {
    const f = join(stateDir, "markets.json");
    return existsSync(f) ? (JSON.parse(readFileSync(f, "utf8")) as Market[]) : [];
  }

  /** Claim every winning or refunded stake of every demo wallet in these resolved markets (the supplier pays the fees). */
  async claimAll(resolved: Market[]) {
    const pairs: [PublicKey, PublicKey][] = [];
    for (const id of this.ids()) for (const m of resolved) pairs.push([new PublicKey(m.address), this.keyOf(id).publicKey]);
    const ixs: TransactionInstruction[] = [];
    for (let i = 0; i < pairs.length; i += 100) {
      const chunk = pairs.slice(i, i + 100);
      const infos = await rpc(() => this.conn.getMultipleAccountsInfo(chunk.map(([m, w]) => stakeAddress(this.program, m, w))));
      infos.forEach((st, k) => { if (st && st.data[85] === 0) ixs.push(claimIx(this.program, chunk[k][0], chunk[k][1])); });
    }
    for (let i = 0; i < ixs.length; i += 6) {
      const sig = await sendTx(this.conn, new Transaction().add(...ixs.slice(i, i + 6)), [this.supplier]);
      console.log(`claims ${i}..${Math.min(ixs.length, i + 6) - 1}: ${sig}`);
    }
  }

  async http(req: IncomingMessage, res: ServerResponse, url: URL, stateDir: string): Promise<boolean> {
    if (!url.pathname.startsWith("/api/market/")) return false;
    const route = `${req.method} ${url.pathname}`;
    if (route === "POST /api/market/signin") {
      const email = String((await body(req)).email ?? "").trim().toLowerCase();
      if (!/^[^@\s]{1,64}@[^@\s]{1,253}\.[^@\s]{2,}$/.test(email)) return json(res, 400, { error: "that does not look like an email" }), true;
      const id = createHash("sha256").update(email).digest("hex").slice(0, 16);
      const file = join(this.dir, `${id}.json`);
      if (!existsSync(file)) {
        if (this.ids().length >= this.cap) return json(res, 429, { error: "the demo is full; try again later" }), true;
        const k = Keypair.generate();
        writeFileSync(file, JSON.stringify([...k.secretKey]));
        const tx = new Transaction().add(SystemProgram.transfer({ fromPubkey: this.supplier.publicKey, toPubkey: k.publicKey, lamports: this.fund }));
        await sendTx(this.conn, tx, [this.supplier]);
      }
      const token = randomBytes(24).toString("hex");
      const s = this.sessions();
      s[token] = id;
      writeFileSync(join(this.dir, "sessions.json"), JSON.stringify(s));
      const address = this.keyOf(id).publicKey;
      return json(res, 200, { token, address: address.toBase58(), sol: (await this.conn.getBalance(address)) / 1e9 }), true;
    }
    if (route === "GET /api/market/list") {
      if (this.listCache && Date.now() - this.listCache.at < 8000) return json(res, 200, this.listCache.body), true;
      const all = this.markets(stateDir);
      const top = Math.max(0, ...all.map((m) => m.update));
      const recent = all.filter((m) => m.update >= top - 1);
      // The RPC reads at most 100 accounts a call; with 70+ peoples two updates of markets is more than that.
      const infos = await this.many(recent.map((m) => new PublicKey(m.address)));
      const out = recent.map((m, i) => {
        const d = infos[i]?.data;
        return { ...m, yes: d ? Number(d.readBigUInt64LE(105)) / 1e9 : 0, no: d ? Number(d.readBigUInt64LE(113)) / 1e9 : 0, outcome: d ? OUTCOMES[d[121]] : "open" };
      });
      this.listCache = { at: Date.now(), body: out };
      return json(res, 200, out), true;
    }
    const id = this.auth(req);
    if (!id) return json(res, 401, { error: "sign in first" }), true;
    const me = this.keyOf(id);
    if (route === "GET /api/market/me") {
      // Every bet in the last ten updates' markets, each with its market's pots and outcome, so the page can show
      // open bets and a history (won, lost, refunded, and what came back). Read in chunks of 100 accounts.
      const all = this.markets(stateDir);
      const top = Math.max(0, ...all.map((m) => m.update));
      const recent = all.filter((m) => m.update > top - 10);
      const st = await this.many(recent.map((m) => stakeAddress(this.program, new PublicKey(m.address), me.publicKey)));
      const mine = recent.flatMap((m, i) => (st[i] ? [{ m, d: st[i]!.data }] : []));
      const mk = await this.many(mine.map(({ m }) => new PublicKey(m.address)));
      const stakes = mine.map(({ m, d }, i) => {
        const yes = Number(d.readBigUInt64LE(69)) / 1e9, no = Number(d.readBigUInt64LE(77)) / 1e9;
        const md = mk[i]?.data;
        const Y = md ? Number(md.readBigUInt64LE(105)) / 1e9 : 0, N = md ? Number(md.readBigUInt64LE(113)) / 1e9 : 0;
        const outcome = md ? OUTCOMES[md[121]] : "open";
        // Pari-mutuel, no fee: the winning side shares the whole pot in proportion to stake; a refund returns stakes.
        const payout = outcome === "yes" ? (Y > 0 ? (yes * (Y + N)) / Y : 0) : outcome === "no" ? (N > 0 ? (no * (Y + N)) / N : 0) : outcome === "refund" ? yes + no : null;
        return { market: m.address, people: m.people, update: m.update, line: m.line, closeUnix: m.closeUnix, yes, no, potYes: Y, potNo: N, outcome, payout, claimed: d[85] === 1 };
      });
      return json(res, 200, { address: me.publicKey.toBase58(), sol: (await this.conn.getBalance(me.publicKey)) / 1e9, stakes }), true;
    }
    if (route === "POST /api/market/bet") {
      const b = await body(req);
      const m = this.markets(stateDir).find((x) => x.address === b.market);
      if (!m || m.resolved) return json(res, 400, { error: "no such open market" }), true;
      if (Date.now() / 1000 >= m.closeUnix) return json(res, 400, { error: "bets on this market have closed" }), true;
      const sol = Number(b.sol);
      if (!(sol >= 0.001 && sol <= 0.02)) return json(res, 400, { error: "bet between 0.001 and 0.02 SOL" }), true;
      const rent = await this.conn.getMinimumBalanceForRentExemption(STAKE_LEN);
      const ix = betIx(this.program, new PublicKey(m.address), me.publicKey, b.side === "YES", BigInt(Math.round(sol * 1e9)), rent);
      const sig = await sendTx(this.conn, new Transaction().add(ix), [me]);
      this.listCache = null;
      return json(res, 200, { signature: sig }), true;
    }
    return json(res, 404, { error: "no such route" }), true;
  }
}
