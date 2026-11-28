// The runner: wakes on every UTC quarter hour and runs one update. `--once` runs a single update now
// (the hand-pushed fallback). Settings come from the environment only:
//   GLORY_STATE   state folder (default ./state)
//   GLORY_RUN     path to the glory_run binary (default glory_run on PATH)
//   ANTHROPIC_API_KEY  read by the Anthropic SDK itself
import { existsSync } from "node:fs";
import { join } from "node:path";
import { ClaudeAsker } from "./ai.ts";
import { LocalChain } from "./chain.ts";
import { nextTick, YEARS_PER_UPDATE } from "./clock.ts";
import { GloryRun } from "./engine.ts";
import { ReplyStore } from "./store.ts";
import { runUpdate, type Ctx } from "./update.ts";

const dir = process.env.GLORY_STATE ?? "./state";
const bin = process.env.GLORY_RUN ?? "glory_run";
const ctx: Ctx = {
  dir,
  engine: new GloryRun(bin, dir, () => existsSync(join(dir, "world.bin"))),
  chain: new LocalChain(dir),
  asker: new ClaudeAsker(),
  store: new ReplyStore(dir),
  years: YEARS_PER_UPDATE,
  now: () => Date.now(),
};

async function once() {
  const s = await runUpdate(ctx);
  console.log(`update ${s.update} done: year ${s.year}, ${s.peoples.length} peoples, state ${s.state_hash.slice(0, 12)}`);
}

if (process.argv.includes("--once")) {
  await once();
} else {
  for (;;) {
    const t = nextTick(Date.now());
    await new Promise((r) => setTimeout(r, Math.max(0, t - Date.now())));
    try {
      await once();
    } catch (e) {
      console.error(`update failed, next tick retries: ${(e as Error).stack ?? e}`);
    }
  }
}
