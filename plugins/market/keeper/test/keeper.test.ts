// The keeper's public rules, offline.
import assert from "node:assert/strict";
import { test } from "node:test";
import { bigToFixed, createMarketData, feedSeed, lineFor, marketSeed } from "../src/keeper.ts";

test("the line is the index plus 1%, rounded to 0.01", () => {
  assert.equal(bigToFixed(lineFor("100.000000000000")), "101.000000000000");
  assert.equal(bigToFixed(lineFor("121.048938606276")), "122.260000000000", "122.2594 -> 122.26");
  assert.equal(bigToFixed(lineFor("100.047950145490")), "101.050000000000", "101.0484 -> 101.05");
  assert.equal(bigToFixed(lineFor("99.004950000000")), "99.990000000000", "99.9949995 -> 99.99");
  assert.equal(bigToFixed(lineFor("99.500000000000")), "100.500000000000", "exactly 100.495 rounds half up");
});

test("create_market data is the program's 33 bytes", () => {
  const d = createMarketData(7, 101n * 10n ** 12n, 1_700_000_000);
  assert.equal(d.length, 33);
  assert.equal(d[0], 0);
  assert.equal(d.readBigUInt64LE(1), 7n);
  assert.equal(d.readBigUInt64LE(9) + (d.readBigUInt64LE(17) << 64n), 101n * 10n ** 12n);
  assert.equal(d.readBigInt64LE(25), 1_700_000_000n);
});

test("seeds fit 32 characters and match glory_feed's rule", () => {
  const w = "ab".repeat(32);
  assert.ok(marketSeed("w1", w, 9999, 99999).length <= 32);
  assert.equal(feedSeed("t1", w, 4), "gf-t1-abababab-4");
});
