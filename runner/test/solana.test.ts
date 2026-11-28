// Session 5 step 3: the runner's Solana side, offline. The byte layouts must be exactly what
// programs/glory_feed reads (its Data reader refuses one byte too many or too few).
import assert from "node:assert/strict";
import { test } from "node:test";
import { ComputeBudgetProgram, Keypair, PublicKey, Transaction, TransactionInstruction } from "@solana/web3.js";
import type { WorldState } from "../src/engine.ts";
import { configSeed, data, feedSeed, fixedToBig, txSize, updateData, type Entry } from "../src/solana.ts";

const p = { headcount: 612, food: "1.864012345678", skills: 1 };
const hash = "ab".repeat(32);
const state = { world_id: "cd".repeat(32), update: 1, year: -299995, state_hash: hash, log_hash: hash } as WorldState;

test("fixed-point food converts exactly", () => {
  assert.equal(fixedToBig("1.864012345678"), 1_864_012_345_678n);
  assert.equal(fixedToBig("0.000000000001"), 1n);
  assert.equal(fixedToBig("100.000000000000"), 100_000_000_000_000n);
  assert.throws(() => fixedToBig("1.86"), /12-place/);
});

test("instruction data has the program's exact lengths", () => {
  const k = Keypair.generate().publicKey;
  assert.equal(data.init(k, hash).length, 1 + 32 + 32);
  assert.equal(data.create(3, p, -300000).length, 1 + 4 + 32 + 8);
  assert.equal(data.prompts(1, 1, hash, 11).length, 1 + 8 + 1 + 32 + 4);
  assert.equal(data.replies(1, 1, hash, hash, 11).length, 1 + 8 + 1 + 32 + 32 + 4);
  const plain: Entry = { people: 0, parts: p };
  const split: Entry = { people: 1, parts: p, split: { before: p, after: p } };
  assert.equal(updateData(1, state, 5, 0, [plain, split]).length, 94 + 33 + 97);
  const d = data.create(3, p, -300000);
  assert.equal(d[0], 1);
  assert.equal(d.readUInt32LE(1), 3);
  assert.equal(d.readBigUInt64LE(5), 612n);
  assert.equal(d.readBigUInt64LE(13) + (d.readBigUInt64LE(21) << 64n), 1_864_012_345_678n, "food u128 little-endian");
  assert.equal(d.readBigInt64LE(37), -300000n);
});

test("seeds fit Solana's 32-character limit", () => {
  assert.equal(configSeed("cd".repeat(32), "t1"), "gc-t1-cdcdcdcd");
  assert.notEqual(configSeed("cd".repeat(32), "t1"), configSeed("cd".repeat(32), "w1"), "a test run never touches the live world");
  assert.ok(feedSeed("cd".repeat(32), 4_000_000, "abcd").length <= 32);
});

test("how many feeds fit in one update transaction (measured offline)", () => {
  const prog = Keypair.generate().publicKey;
  const sup = Keypair.generate().publicKey;
  let fit = 0;
  for (let n = 1; n <= 40; n++) {
    const feeds = Array.from({ length: n }, () => Keypair.generate().publicKey);
    const entries: Entry[] = feeds.map((_, i) => ({ people: i, parts: p }));
    const ix = new TransactionInstruction({
      programId: prog,
      keys: [{ pubkey: sup, isSigner: false, isWritable: true }, { pubkey: sup, isSigner: true, isWritable: false }, ...feeds.map((pubkey) => ({ pubkey, isSigner: false, isWritable: true }))],
      data: updateData(1, state, 5, 0, entries),
    });
    const tx = new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 1_400_000 }), ix);
    tx.feePayer = sup;
    tx.recentBlockhash = PublicKey.default.toBase58();
    if (txSize(tx) <= 1232) fit = n;
  }
  console.log(`plain update entries per transaction: ${fit}`);
  assert.ok(fit >= 8, `${fit}`);
});
