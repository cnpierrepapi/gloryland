// The engine, through the glory_run command line (crates/glory_run). The runner never computes a world
// number itself: every headcount, food figure, index and fingerprint comes from here.
import { execFileSync } from "node:child_process";

export type Choice = "EXPAND" | "SPLIT" | "HOLD";
export const CHOICES: Choice[] = ["EXPAND", "SPLIT", "HOLD"];

export type PeopleState = {
  id: number;
  status: "alive" | "extinct" | "merged";
  site: string | null;
  headcount: number;
  food: string;
  skills: number;
  bases: [string, string, string];
  index: string;
  land_km2: number;
  home: number;
  cells: number[];
};

export type WorldEvent = { kind: string; year: number; people: number; new_people?: number; cell?: number; into?: number };

export type WorldState = {
  world_id: string;
  update: number;
  year: number;
  sea_level: string;
  density_per_100km2: string;
  state_hash: string;
  log_hash: string;
  peoples: PeopleState[];
  events: WorldEvent[];
};

export type PreviewRow = { id: number; now: string } & Record<Choice, { index: string; acts: boolean }>;
export type Preview = { update: number; years: number; peoples: PreviewRow[] };

export interface Engine {
  exists(): boolean;
  init(): WorldState;
  state(): WorldState;
  step(years: number, choices: Map<number, Choice>): WorldState;
  preview(years: number): Preview;
  verify(): { ok: boolean; update: number; state_hash: string; log_hash: string };
}

/** "0=EXPAND,1=HOLD,..." in people id order. */
export function choiceArg(choices: Map<number, Choice>): string {
  return [...choices.entries()].sort((a, b) => a[0] - b[0]).map(([id, c]) => `${id}=${c}`).join(",");
}

export class GloryRun implements Engine {
  bin: string;
  dir: string;
  exists_: () => boolean;
  constructor(bin: string, dir: string, exists_: () => boolean) {
    this.bin = bin;
    this.dir = dir;
    this.exists_ = exists_;
  }
  private run(args: string[]): unknown {
    return JSON.parse(execFileSync(this.bin, args, { encoding: "utf8" }));
  }
  exists() { return this.exists_(); }
  init() { return this.run(["init", this.dir]) as WorldState; }
  state() { return this.run(["state", this.dir]) as WorldState; }
  step(years: number, choices: Map<number, Choice>) {
    return this.run(["step", this.dir, String(years), choiceArg(choices)]) as WorldState;
  }
  preview(years: number) { return this.run(["preview", this.dir, String(years)]) as Preview; }
  verify() { return this.run(["verify", this.dir]) as ReturnType<Engine["verify"]>; }
}

export const living = (s: WorldState) => s.peoples.filter((p) => p.status === "alive");
