// What the runner posts to Solana (PLAN 8): `commit_prompts` before any AI call, `commit_replies` after
// the calls, then `update` with every people's parts. Step 3 adds the devnet implementation; until then
// LocalChain writes the same records, in the same order, to <state>/chain_log.jsonl.
import { appendFileSync } from "node:fs";
import { join } from "node:path";
import type { WorldState } from "./engine.ts";

export type Round = "names" | "choices";

export interface Chain {
  /** Before an update: whatever the chain needs first (accounts, finishing a half-posted update). */
  prepare?(state: WorldState): Promise<void>;
  commitPrompts(update: number, round: Round, hash: string, calls: number): Promise<void>;
  commitReplies(update: number, round: Round, hash: string, requestIds: (string | null)[], calls: number): Promise<void>;
  postUpdate(update: number, state: WorldState, nextCommitUnix: number): Promise<void>;
}

export class LocalChain implements Chain {
  file: string;
  constructor(stateDir: string) {
    this.file = join(stateDir, "chain_log.jsonl");
  }
  private write(rec: object) {
    appendFileSync(this.file, JSON.stringify({ at: new Date().toISOString(), ...rec }) + "\n");
  }
  async commitPrompts(update: number, round: Round, hash: string, calls: number) {
    this.write({ ix: "commit_prompts", update, round, hash, calls });
  }
  async commitReplies(update: number, round: Round, hash: string, requestIds: (string | null)[], calls: number) {
    this.write({ ix: "commit_replies", update, round, hash, requestIds, calls });
  }
  async postUpdate(update: number, state: WorldState, nextCommitUnix: number) {
    this.write({ ix: "update", update, year: state.year, state_hash: state.state_hash, log_hash: state.log_hash, nextCommitUnix, peoples: state.peoples.map((p) => ({ id: p.id, headcount: p.headcount, food: p.food, skills: p.skills, index: p.index })) });
  }
}
