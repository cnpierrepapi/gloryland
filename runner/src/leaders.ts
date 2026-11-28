// The leaders (his yes, 28 Nov): one leader per people, a name the AI coins in its own people's sounds,
// a temperament from a small public list (assigned by people id), and the record of past choices and
// lines that goes into every prompt. Kept in <state>/leaders.json.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Choice } from "./engine.ts";

export const TEMPERAMENTS = [
  "cautious: keeps what the people have and moves only when hunger presses",
  "ambitious: wants more land and more people",
  "restless: dislikes staying long in one place",
  "steadfast: keeps the people together above all",
  "generous: lets the young go and found camps of their own",
  "proud: wants the people to be the greatest under the sky",
] as const;

/** Public rule: people `id` gets temperament `id mod 6`. */
export const temperamentFor = (id: number) => TEMPERAMENTS[id % TEMPERAMENTS.length];

/** Who each start people is (sources/START_STATE.md). A people born of a SPLIT is described by its parent. */
export const PEOPLE_LABELS: Record<string, string> = {
  sapiens_north: "early Homo sapiens people of Jebel Irhoud, north-west Africa",
  sapiens_east: "early Homo sapiens people of Olorgesailie, east Africa",
  sapiens_south: "early Homo sapiens people of Florisbad, southern Africa",
  kabwe: "Kabwe people of Broken Hill, south-central Africa, a lineage living alongside early sapiens",
  naledi: "Homo naledi people of the Rising Star caves, southern Africa",
  neanderthal_early: "early Neanderthal people of Steinheim, central Europe",
  qesem: "Qesem Cave people of the Levant",
  east_asia: "Hualongdong people of eastern China, an archaic human line",
  java_erectus: "Homo erectus people of the Solo River, Java",
  flores: "Mata Menge people of Flores, the line of Homo floresiensis",
  luzon: "Kalinga people of northern Luzon, makers of stone tools whose species is unknown",
};

export type Said = { update: number; choice: Choice; line: string; fallback: boolean };
export type Leader = { people: number; name: string | null; temperament: string; parent: number | null; said: Said[] };
export type Leaders = Record<string, Leader>;

export function loadLeaders(dir: string): Leaders {
  const f = join(dir, "leaders.json");
  return existsSync(f) ? (JSON.parse(readFileSync(f, "utf8")) as Leaders) : {};
}

export function saveLeaders(dir: string, l: Leaders) {
  writeFileSync(join(dir, "leaders.json"), JSON.stringify(l, null, 1));
}

export function ensureLeader(l: Leaders, people: number, parent: number | null) {
  l[people] ??= { people, name: null, temperament: temperamentFor(people), parent, said: [] };
}

/** How a people is described: its start label, or "a people that split from <parent>". */
export function labelOf(l: Leaders, people: number, site: string | null): string {
  if (site && PEOPLE_LABELS[site]) return PEOPLE_LABELS[site];
  const p = l[people]?.parent;
  if (p == null) return "a people of the Stone Age";
  const pn = l[p]?.name;
  return `a people that split from the ${pn ? `people of ${pn}` : `people ${p}`}`;
}

/** Public rule for a coined name: keep letters only (any script), 2 to 12 of them, first one capital. */
export function cleanName(raw: string): string | null {
  const letters = [...raw.normalize("NFC")].filter((ch) => /\p{L}/u.test(ch));
  if (letters.length < 2 || letters.length > 12) return null;
  const s = letters.join("").toLowerCase();
  return s[0].toUpperCase() + s.slice(1);
}

/** Public rule for the spoken line: whitespace collapsed, control characters dropped, at most 140
 * characters. A longer line is cut at the last space before the limit and ends with "…" (never mid-word). */
export function cleanLine(raw: string): string {
  const flat = [...raw.replace(/\p{Cc}/gu, " ").replace(/\s+/g, " ").trim()];
  if (flat.length <= 140) return flat.join("");
  const head = flat.slice(0, 139).join("");
  const cut = head.lastIndexOf(" ");
  return (cut > 0 ? head.slice(0, cut) : head).trimEnd() + "…";
}
