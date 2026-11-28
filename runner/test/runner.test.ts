// Session 5 step 2: the runner's rules, with a stand-in engine and a fake AI (no paid calls).
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { AskError, askWithRetry, type Asker } from "../src/ai.ts";
import { canonical, fingerprint, sha256hex } from "../src/canon.ts";
import type { Chain, Round } from "../src/chain.ts";
import { closeTime, nextTick } from "../src/clock.ts";
import { choiceArg, type Choice, type Engine, type PeopleState, type Preview, type WorldState } from "../src/engine.ts";
import { cleanLine, cleanName, loadLeaders, temperamentFor } from "../src/leaders.ts";
import { choicePrompt, namingPrompt, WORLD_RULES, NAMING_RULES, type Prompt } from "../src/prompts.ts";
import { ReplyStore } from "../src/store.ts";
import { runUpdate, type Ctx } from "../src/update.ts";

const ms = (iso: string) => Date.parse(iso);

test("the clock ticks on the UTC quarter hour and markets close a minute before", () => {
  assert.equal(nextTick(ms("2026-11-28T20:07:31Z")), ms("2026-11-28T20:15:00Z"));
  assert.equal(nextTick(ms("2026-11-28T20:15:00Z")), ms("2026-11-28T20:30:00Z"), "on the tick: the next one");
  assert.equal(nextTick(ms("2026-11-28T23:59:59Z")), ms("2026-11-29T00:00:00Z"));
  assert.equal(closeTime(ms("2026-11-28T20:15:00Z")), ms("2026-11-28T20:14:00Z"));
});

test("fingerprints do not depend on key order", () => {
  assert.equal(canonical({ b: [2, 3], a: 1 }), '{"a":1,"b":[2,3]}');
  assert.equal(fingerprint({ b: [2, 3], a: 1 }), fingerprint({ a: 1, b: [2, 3] }));
  assert.equal(sha256hex("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
});

test("names and lines follow the public rules", () => {
  assert.equal(cleanName("Ka'ru!!"), "Karu");
  assert.equal(cleanName("  ŋaaTI "), "Ŋaati");
  assert.equal(cleanName("x"), null);
  assert.equal(cleanName("abcdefghijklm"), null, "13 letters is too long");
  const long = "We walk ".repeat(40);
  const cut = cleanLine(long);
  assert.ok([...cut].length <= 140 && cut.endsWith("…"), cut);
  assert.ok(long.startsWith(cut.slice(0, -1) + " "), "cut at a space, never mid-word");
  const luzon = "Our land must grow before our hearths grow crowded. Take the free stretch beside us, and I will share its game with every hand that helps carry it home.";
  assert.equal(cleanLine(luzon), "Our land must grow before our hearths grow crowded. Take the free stretch beside us, and I will share its game with every hand that helps…");
  assert.equal(cleanLine("go\n\n  east\tnow"), "go east now");
  assert.equal(temperamentFor(7), temperamentFor(1));
});

const prompt = (people = 0): Prompt => ({ people, kind: "choice", system: "s", user: "u" });

test("a failed call is retried once, and every request ID is kept", async () => {
  let n = 0;
  const flaky: Asker = { async ask() { n++; if (n === 1) throw new AskError("overloaded", "req_1"); return { value: { choice: "EXPAND", line: "east" }, requestId: "req_2" }; } };
  const a = await askWithRetry(flaky, prompt());
  assert.deepEqual(a.value, { choice: "EXPAND", line: "east" });
  assert.deepEqual(a.attempts.map((x) => [x.requestId, x.ok]), [["req_1", false], ["req_2", true]]);

  const broken: Asker = { async ask() { return { value: { choice: "WANDER", line: "x" }, requestId: "req_9" }; } };
  const b = await askWithRetry(broken, prompt());
  assert.equal(b.value, null, "two replies off the menu: fallback");
  assert.equal(b.attempts.length, 2);
  assert.ok(b.attempts.every((x) => !x.ok && x.requestId === "req_9"));
});

test("prompts never mention the index, the feed or markets", () => {
  const p: PeopleState = { id: 3, status: "alive", site: "kabwe", headcount: 594, food: "1.001234567891", skills: 1, bases: ["1", "1", "1"], index: "100.0", land_km2: 2996, home: 1, cells: [1] };
  const leaders = { 3: { people: 3, name: "Tamu", temperament: temperamentFor(3), parent: null, said: [{ update: 1, choice: "HOLD" as Choice, line: "we stay", fallback: false }] } };
  const row = { id: 3, now: "100", HOLD: { index: "1", acts: true }, EXPAND: { index: "1", acts: true }, SPLIT: { index: "1", acts: false } };
  const text = [WORLD_RULES, NAMING_RULES, choicePrompt(leaders, p, row, -299990, 2).user, namingPrompt(leaders, p).user].join("\n").toLowerCase();
  for (const w of ["index", "market", "bet", "price", "solana", "odds", "oracle", "chain", "token", "wager"]) assert.ok(!new RegExp(`\\b${w}`).test(text), `prompt says "${w}"`);
  assert.ok(text.includes("food security: 1.00"));
  assert.ok(text.includes('- hold: "we stay"'));
  assert.ok(text.includes("a split is not possible now"));
  assert.ok(text.includes("use your own words") && text.includes("never say them"), "speak in their own words, no modern place names");
  assert.ok(text.includes("do not quote it"));
});

// ---- the update's order, with a stand-in engine ----

function standIn(n: number): Engine & { steps: string[] } {
  let s: WorldState = { world_id: "00".repeat(32), update: 0, year: -300000, sea_level: "-42.88", density_per_100km2: "19.83", state_hash: "h0", log_hash: "l0", events: [], peoples: [] };
  const people = (id: number): PeopleState => ({ id, status: "alive", site: id < 11 ? "naledi" : null, headcount: 500, food: "1.0", skills: 1, bases: ["1", "1", "1"], index: "100.000000000000", land_km2: 3000, home: id, cells: [id] });
  let made = false;
  const steps: string[] = [];
  return {
    steps,
    exists: () => made,
    init() { made = true; s = { ...s, peoples: Array.from({ length: n }, (_, i) => people(i)) }; return s; },
    state: () => s,
    preview(years: number): Preview {
      return { update: s.update, years, peoples: s.peoples.map((p) => ({ id: p.id, now: p.index, HOLD: { index: "1", acts: true }, EXPAND: { index: "1", acts: true }, SPLIT: { index: "1", acts: true } })) };
    },
    step(_years: number, choices: Map<number, Choice>) {
      steps.push(choiceArg(choices));
      const events = [];
      const peoples = [...s.peoples];
      for (const [id, c] of [...choices].sort((a, b) => a[0] - b[0])) {
        if (c === "SPLIT") { events.push({ kind: "split", year: s.year, people: id, new_people: peoples.length }); peoples.push(people(peoples.length)); }
      }
      s = { ...s, update: s.update + 1, year: s.year + 5, peoples, events };
      return s;
    },
    verify: () => ({ ok: true, update: s.update, state_hash: "h", log_hash: "l" }),
  };
}

function setup(asker: Asker, n = 3) {
  const dir = mkdtempSync(join(tmpdir(), "glory-runner-"));
  const log: string[] = [];
  const chain: Chain = {
    async commitPrompts(u: number, r: Round, _h: string, calls: number) { log.push(`commit_prompts u${u} ${r} ${calls}`); },
    async commitReplies(u: number, r: Round, _h: string, ids: (string | null)[], calls: number) { log.push(`commit_replies u${u} ${r} ${calls} ${ids.join("|")}`); },
    async postUpdate(u: number) { log.push(`update u${u}`); },
  };
  const watched: Asker = { async ask(p) { log.push(`ask ${p.kind} p${p.people}`); return asker.ask(p); } };
  const engine = standIn(n);
  const ctx: Ctx = { dir, engine, chain, asker: watched, store: new ReplyStore(dir), years: 5, now: () => ms("2026-11-28T20:00:00Z") };
  return { dir, log, ctx, engine };
}

const replyFor = (choice: Choice): Asker => ({
  async ask(p) { return p.kind === "name" ? { value: { name: ["Ama", "Bero", "Kesu", "Dano"][p.people] }, requestId: `rn${p.people}` } : { value: { choice, line: `line ${p.people}` }, requestId: `rc${p.people}` }; },
});

test("an update commits prompts before any call and replies after all of them, then steps and posts", async () => {
  const { dir, log, ctx, engine } = setup(replyFor("HOLD"));
  await runUpdate(ctx);
  const firstAsk = (r: string) => log.findIndex((l) => l.startsWith(`ask ${r}`));
  const at = (s: string) => log.findIndex((l) => l.startsWith(s));
  assert.ok(at("commit_prompts u1 names") < firstAsk("name"));
  assert.ok(at("commit_replies u1 names 3") > log.findLastIndex((l) => l.startsWith("ask name")));
  assert.ok(at("commit_prompts u1 choices") > at("commit_replies u1 names"));
  assert.ok(at("commit_prompts u1 choices") < firstAsk("choice"));
  assert.ok(at("commit_replies u1 choices 3 rc0|rc1|rc2") > log.findLastIndex((l) => l.startsWith("ask choice")));
  assert.equal(log.at(-1), "update u1");
  assert.deepEqual(engine.steps, ["0=HOLD,1=HOLD,2=HOLD"]);
  const leaders = loadLeaders(dir);
  assert.equal(leaders[1].name, "Bero");
  assert.deepEqual(leaders[2].said, [{ update: 1, choice: "HOLD", line: "line 2", fallback: false }]);
  const world = JSON.parse(readFileSync(join(dir, "world.json"), "utf8"));
  assert.equal(world.nextUpdateUnix, ms("2026-11-28T20:15:00Z") / 1000);
  assert.equal(world.marketsCloseUnix, ms("2026-11-28T20:14:00Z") / 1000);
  rmSync(dir, { recursive: true });
});

test("a leader whose calls fail twice holds, and a failed name gets the public fallback", async () => {
  const dead: Asker = { async ask() { throw new AskError("boom", "req_x"); } };
  const { dir, log, ctx, engine } = setup(dead, 2);
  await runUpdate(ctx);
  assert.deepEqual(engine.steps, ["0=HOLD,1=HOLD"]);
  assert.ok(log.some((l) => l === "commit_replies u1 choices 4 req_x|req_x|req_x|req_x"), log.join("\n"));
  const leaders = loadLeaders(dir);
  assert.equal(leaders[0].name, "Leader 0");
  assert.equal(leaders[0].said[0].fallback, true);
  rmSync(dir, { recursive: true });
});

test("a rerun of the same update asks nothing new", async () => {
  const { dir, log, ctx, engine } = setup(replyFor("EXPAND"));
  const real = engine.step.bind(engine);
  let crash = true;
  engine.step = (y, c) => { if (crash) { crash = false; throw new Error("power cut"); } return real(y, c); };
  await assert.rejects(runUpdate(ctx), /power cut/);
  const asked = log.filter((l) => l.startsWith("ask")).length;
  assert.equal(asked, 6, "3 names + 3 choices");
  await runUpdate(ctx);
  assert.equal(log.filter((l) => l.startsWith("ask")).length, asked, "the rerun reused every stored reply");
  assert.equal(loadLeaders(dir)[0].said.length, 1, "said once, not twice");
  rmSync(dir, { recursive: true });
});

test("a split's new people gets a leader, named before its first choice", async () => {
  const { dir, log, ctx, engine } = setup(replyFor("SPLIT"), 2);
  await runUpdate(ctx);
  assert.deepEqual(Object.keys(loadLeaders(dir)).sort(), ["0", "1", "2", "3"]);
  log.length = 0;
  (ctx as { asker: Asker }).asker = { async ask(p) { log.push(`ask ${p.kind} p${p.people}`); return replyFor("HOLD").ask(p); } };
  await runUpdate(ctx);
  assert.ok(log.indexOf("ask name p2") >= 0 && log.indexOf("ask name p2") < log.indexOf("ask choice p2"));
  assert.ok(!log.includes("ask name p0"), "named leaders are not renamed");
  assert.equal(engine.steps.at(-1), "0=HOLD,1=HOLD,2=HOLD,3=HOLD");
  assert.equal(loadLeaders(dir)[2].parent, 0);
  rmSync(dir, { recursive: true });
});

test("plug-ins hear every posted update, and a failing one never stops the feed", async () => {
  const { dir, log, ctx } = setup(replyFor("HOLD"), 2);
  const heard: number[] = [];
  const errors: string[] = [];
  const { tellPlugins } = await import("../src/plugins.ts");
  ctx.plugins = [
    { name: "boom", async afterUpdate() { throw new Error("plug-in down"); } },
    { name: "ear", async afterUpdate(x) { heard.push(x.update); log.push(`plugin u${x.update}`); } },
  ];
  await runUpdate(ctx);
  assert.deepEqual(heard, [1]);
  assert.ok(log.indexOf("plugin u1") > log.indexOf("update u1"), "after the update is posted");
  await tellPlugins([{ name: "x", async afterUpdate() { throw new Error("nope"); } }], { update: 9, state: {} as WorldState, nextTickMs: 0, dir }, (s) => errors.push(s));
  assert.match(errors[0], /plug-in x failed after update 9: nope/);
  rmSync(dir, { recursive: true });
});
