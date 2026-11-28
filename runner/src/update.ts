// One update, in the PLAN's order (section 8, kept for the slice):
//   markets closed 1 minute before (the market program enforces it)
//   -> leaders without a name: naming round (commit_prompts -> calls -> commit_replies)
//   -> choice round: commit_prompts (fingerprint of every call) BEFORE any AI call -> the calls ->
//      commit_replies (fingerprint of the replies, every request ID, the call count)
//   -> glory_run applies the choices and runs the update's world years
//   -> `update` posts every people's parts -> world.json for the website.
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { askWithRetry, callSpec, type Asked, type Asker } from "./ai.ts";
import { fingerprint } from "./canon.ts";
import type { Chain, Round } from "./chain.ts";
import { closeTime, nextTick } from "./clock.ts";
import { living, type Choice, type Engine, type WorldState } from "./engine.ts";
import { cleanLine, cleanName, ensureLeader, loadLeaders, saveLeaders, type Leaders } from "./leaders.ts";
import { choicePrompt, namingPrompt, type ChoiceReply, type NameReply, type Prompt } from "./prompts.ts";
import { tellPlugins, type Plugin } from "./plugins.ts";
import type { ReplyStore } from "./store.ts";

export type Ctx = {
  dir: string;
  engine: Engine;
  chain: Chain;
  asker: Asker;
  store: ReplyStore;
  years: number;
  now: () => number;
  plugins?: Plugin[];
};

/** One round of calls: commit the prompts, ask (or reuse stored replies), commit the replies. */
export async function round<T>(ctx: Ctx, update: number, r: Round, prompts: Prompt[]): Promise<Map<number, Asked<T>>> {
  const specs = prompts.map(callSpec);
  await ctx.chain.commitPrompts(update, r, fingerprint(specs), prompts.length);
  const results = await Promise.all(
    prompts.map(async (p, k): Promise<[number, Asked<T>]> => {
      const pf = fingerprint(specs[k]);
      const old = ctx.store.get<T>(update, r, p.people, pf);
      if (old) return [p.people, { value: old.value, attempts: old.attempts }];
      const asked = await askWithRetry<T>(ctx.asker, p);
      ctx.store.put(update, r, p.people, { ...asked, prompt: pf });
      return [p.people, asked];
    }),
  );
  const replies = results.map(([people, a]) => ({ people, value: a.value, attempts: a.attempts }));
  const ids = replies.flatMap((x) => x.attempts.map((a) => a.requestId));
  await ctx.chain.commitReplies(update, r, fingerprint(replies), ids, ids.length);
  return new Map(results);
}

/** Public fallback when a leader's name could not be coined: "Leader <people id>". */
export const fallbackName = (people: number) => `Leader ${people}`;

export async function runUpdate(ctx: Ctx): Promise<WorldState> {
  mkdirSync(ctx.dir, { recursive: true });
  if (!ctx.engine.exists()) ctx.engine.init();
  const s = ctx.engine.state();
  await ctx.chain.prepare?.(s);
  const update = s.update + 1;
  const leaders: Leaders = loadLeaders(ctx.dir);
  const alive = living(s);
  for (const p of alive) ensureLeader(leaders, p.id, null);

  const unnamed = alive.filter((p) => !leaders[p.id].name);
  if (unnamed.length) {
    const got = await round<NameReply>(ctx, update, "names", unnamed.map((p) => namingPrompt(leaders, p)));
    for (const p of unnamed) {
      const raw = got.get(p.id)?.value?.name;
      leaders[p.id].name = (raw && cleanName(raw)) || fallbackName(p.id);
    }
    saveLeaders(ctx.dir, leaders);
  }

  const preview = new Map(ctx.engine.preview(ctx.years).peoples.map((r) => [r.id, r]));
  const prompts = alive.map((p) => choicePrompt(leaders, p, preview.get(p.id)!, s.year, update));
  const got = await round<ChoiceReply>(ctx, update, "choices", prompts);
  const choices = new Map<number, Choice>();
  for (const p of alive) {
    const v = got.get(p.id)?.value ?? null;
    const choice: Choice = v ? v.choice : "HOLD";
    choices.set(p.id, choice);
    const said = leaders[p.id].said;
    if (said.at(-1)?.update !== update) said.push({ update, choice, line: v ? cleanLine(v.line) : "", fallback: !v });
  }
  saveLeaders(ctx.dir, leaders);

  const after = ctx.engine.step(ctx.years, choices);
  for (const e of after.events) if (e.kind === "split" && e.new_people != null) ensureLeader(leaders, e.new_people, e.people);
  saveLeaders(ctx.dir, leaders);

  const tick = nextTick(ctx.now());
  await ctx.chain.postUpdate(update, after, Math.floor(tick / 1000));
  writeWorld(ctx.dir, after, leaders, tick, ctx.years);
  await tellPlugins(ctx.plugins ?? [], { update, state: after, nextTickMs: tick, dir: ctx.dir });
  return after;
}

/** What the website reads: the world, the leaders, and the clock. */
export function writeWorld(dir: string, state: WorldState, leaders: Leaders, tick: number, years: number) {
  if (!existsSync(dir)) mkdirSync(dir, { recursive: true });
  const world = { state, leaders, yearsPerUpdate: years, nextUpdateUnix: Math.floor(tick / 1000), marketsCloseUnix: Math.floor(closeTime(tick) / 1000) };
  writeFileSync(join(dir, "world.json"), JSON.stringify(world));
}
