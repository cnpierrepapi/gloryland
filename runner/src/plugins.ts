// Plug-ins (PLAN 7: apps that read the feed live outside the engine). After an update is posted, each
// loaded plug-in hears about it. A plug-in that fails is logged and never stops the feed.
// GLORY_PLUGINS: a comma list of module paths, each exporting `makePlugin(): Promise<Plugin>`.
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import type { WorldState } from "./engine.ts";

export type AfterUpdate = { update: number; state: WorldState; nextTickMs: number; dir: string };
export interface Plugin {
  name: string;
  afterUpdate(x: AfterUpdate): Promise<void>;
}

export async function loadPlugins(list: string | undefined): Promise<Plugin[]> {
  const out: Plugin[] = [];
  for (const p of (list ?? "").split(",").map((s) => s.trim()).filter(Boolean)) {
    const mod = (await import(pathToFileURL(resolve(p)).href)) as { makePlugin: () => Promise<Plugin> };
    out.push(await mod.makePlugin());
  }
  return out;
}

export async function tellPlugins(plugins: Plugin[], x: AfterUpdate, log: (s: string) => void = console.error) {
  for (const p of plugins) {
    try {
      await p.afterUpdate(x);
    } catch (e) {
      log(`plug-in ${p.name} failed after update ${x.update}: ${(e as Error).message ?? e}`);
    }
  }
}
