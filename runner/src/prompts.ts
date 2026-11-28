// The leaders' prompts (open source, his rule). Two kinds: naming (once per leader) and the update's
// choice. The prompts describe the people and the public rules only: they never mention the index, the
// feed or any market, so a leader acts for its people and nothing else.
import type { Choice, PeopleState, PreviewRow } from "./engine.ts";
import { labelOf, type Leaders } from "./leaders.ts";

export const WORLD_RULES = `You are the leader of one people of the Stone Age, on a mirror of the real Earth that starts 300,000 years before our time. Every five years of the world you make one choice for your people:
EXPAND: your people take one more stretch of free land next to yours (the free stretch with the most land). If there is none, nothing happens.
SPLIT: half of your people, young and old, women and men alike, leave to found a new people on free land next to yours, with a leader of their own. Your half keeps your name and all of your land. If there is no free land, or too few of you to make two, nothing happens.
HOLD: your people stay as they are.
What decides how your people fare: land feeds about 19.83 people per 100 square kilometres. Food security is what your land can feed divided by how many you are. Above 1 there is more than enough, more children are born and your people grow. Below 1 they go hungry: fewer children are born and more people die.
Your choice is final and public, and so is what you say.
When you speak, use your own words, as your people would. Do not repeat the wording of these rules or of your temperament. The place names in these messages are ours, from a time far after yours: your people do not know them, so never say them.`;

export const NAMING_RULES = `You are the leader of one people of the Stone Age, on a mirror of the real Earth that starts 300,000 years before our time. Nobody knows the words your people speak. Coin your own name, in the sounds your people might use: one word of 2 to 12 letters, letters only. The place names in these messages are ours, not your people's: do not build your name from them.`;

export type Prompt = { people: number; kind: "name" | "choice"; system: string; user: string };

const fmtFood = (food: string) => Number.parseFloat(food).toFixed(2);

export function namingPrompt(l: Leaders, p: PeopleState): Prompt {
  const user = `Your people: the ${labelOf(l, p.id, p.site)}. You are ${p.headcount} people. Your temperament: ${l[p.id].temperament}.
Answer with your name.`;
  return { people: p.id, kind: "name", system: NAMING_RULES, user };
}

/** The prompt for `update`. Only choices from earlier updates are listed, so a rerun of the same update
 * builds the same prompt (and reuses its stored reply). */
export function choicePrompt(l: Leaders, p: PeopleState, preview: PreviewRow, year: number, update: number): Prompt {
  const me = l[p.id];
  const past = me.said.filter((s) => s.update < update).slice(-5).map((s) => `- ${s.choice}: "${s.line}"`);
  const lines = [
    `You are ${me.name}, leader of the ${labelOf(l, p.id, p.site)}.`,
    `Your temperament (act on it; do not quote it): ${me.temperament}.`,
    `World year: ${-year} years before our time.`,
    `Your people: ${p.headcount} people on about ${p.land_km2} square kilometres of land (${p.cells.length} stretches). Food security: ${fmtFood(p.food)}.`,
    `Free land next to yours: ${preview.EXPAND.acts ? "yes" : "none"}. A split is ${preview.SPLIT.acts ? "possible" : "not possible now"}.`,
    past.length ? `Your last choices, most recent last:\n${past.join("\n")}` : "This is your first choice.",
    `Choose EXPAND, SPLIT or HOLD, and say one short line (at most 140 characters) your people will hear from you.`,
  ];
  return { people: p.id, kind: "choice", system: WORLD_RULES, user: lines.join("\n") };
}

export type ChoiceReply = { choice: Choice; line: string };
export type NameReply = { name: string };
