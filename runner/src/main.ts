// The runner: wakes on every UTC quarter hour and runs one update. `--once` runs a single update now
// (the hand-pushed fallback). Settings come from the environment only:
//   GLORY_STATE   state folder (default ./state)
//   GLORY_RUN     path to the glory_run binary (default glory_run on PATH)
//   ANTHROPIC_API_KEY  read by the Anthropic SDK itself
import { existsSync } from "node:fs";
import { join } from "node:path";
import { ClaudeAsker } from "./ai.ts";
import { LocalChain, type Chain } from "./chain.ts";
import { nextTick, YEARS_PER_UPDATE } from "./clock.ts";
import { GloryRun } from "./engine.ts";
import { loadSupplier, SolanaChain } from "./solana.ts";
import { PublicKey } from "@solana/web3.js";
import { loadPlugins } from "./plugins.ts";
import { ReplyStore } from "./store.ts";
import { runUpdate, type Ctx } from "./update.ts";
import { serve, type HttpPlugin } from "./serve.ts";
import { readFileSync } from "node:fs";

const dir = process.env.GLORY_STATE ?? "./state";
const bin = process.env.GLORY_RUN ?? "glory_run";
//   GLORY_CHAIN   "solana" for devnet (else the local log); then SOLANA_RPC, GLORY_FEED_PROGRAM and the
//                 supplier key (GLORY_SUPPLIER_KEY or GLORY_SUPPLIER_KEYFILE)
const FEED_PROGRAM = "5EcvJji8Wr5beUCdv2MKCu5VFKe8G12SCfn9JY78RBwC";
const chain: Chain =
  process.env.GLORY_CHAIN === "solana"
    ? new SolanaChain({
        rpc: process.env.SOLANA_RPC ?? "https://api.devnet.solana.com",
        supplier: loadSupplier(),
        program: new PublicKey(process.env.GLORY_FEED_PROGRAM ?? FEED_PROGRAM),
        dir,
        years: YEARS_PER_UPDATE,
      })
    : new LocalChain(dir);
const ctx: Ctx = {
  dir,
  engine: new GloryRun(bin, dir, () => existsSync(join(dir, "world.bin"))),
  chain,
  asker: new ClaudeAsker(),
  store: new ReplyStore(dir),
  years: YEARS_PER_UPDATE,
  now: () => Date.now(),
  //   GLORY_PLUGINS comma list of plug-in modules (e.g. ../plugins/market/keeper/src/keeper.ts)
  plugins: await loadPlugins(process.env.GLORY_PLUGINS),
};

// The website and /api/world, when PORT is set (Railway sets it).
if (process.env.PORT) {
  serve({
    port: Number(process.env.PORT),
    webDist: process.env.GLORY_WEB_DIST ?? "../web/dist",
    stateDir: dir,
    plugins: (ctx.plugins ?? []) as HttpPlugin[],
    chainInfo: async () => {
      if (!(chain instanceof SolanaChain)) return { cluster: "local" };
      const f = join(dir, "world.json");
      const ids = existsSync(f) ? (JSON.parse(readFileSync(f, "utf8")).state.peoples as { id: number }[]).map((p) => p.id) : [];
      return chain.describe(ids);
    },
  });
}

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
