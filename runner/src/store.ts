// Replies are stored by (update, round, people) under <state>/replies/. A rerun of the same update reuses
// a stored reply and asks nothing (PLAN 2a: an answer can never be asked again until it looks good). A
// stored reply whose prompt fingerprint differs from today's prompt is an error, never a silent re-ask.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Asked } from "./ai.ts";

export type Stored<T> = Asked<T> & { prompt: string };

export class ReplyStore {
  dir: string;
  constructor(stateDir: string) {
    this.dir = join(stateDir, "replies");
  }
  private file(update: number, round: string, people: number) {
    return join(this.dir, `u${update}`, `${round}-p${people}.json`);
  }
  get<T>(update: number, round: string, people: number, prompt: string): Stored<T> | null {
    const f = this.file(update, round, people);
    if (!existsSync(f)) return null;
    const s = JSON.parse(readFileSync(f, "utf8")) as Stored<T>;
    if (s.prompt !== prompt) throw new Error(`stored reply ${f} was asked with another prompt`);
    return s;
  }
  put<T>(update: number, round: string, people: number, s: Stored<T>) {
    const f = this.file(update, round, people);
    mkdirSync(join(this.dir, `u${update}`), { recursive: true });
    writeFileSync(f, JSON.stringify(s, null, 1));
  }
}
