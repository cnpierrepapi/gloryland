// GLORYLAND page shell: the floating world, the peoples, the HUD, and the market plug-in's panel.
import { startWorld } from "./world.js";
import { createPeople, SITE_LABEL } from "./people.js";
import { createHud } from "./hud.js";
import { createGuide } from "./guide.js";
import { createMarkets } from "../../plugins/market/ui/panel.js";

const stills = new URLSearchParams(location.search).has("stills");
const hudEl = document.getElementById("hud");
hudEl.innerHTML = `<div class="gl-brand"><span class="gl-mark"></span>GLORYLAND</div>
  <div class="gl-hint">drag to turn · right-drag to slide · scroll to zoom · tap a people</div>`;

const world = await startWorld(document.getElementById("world"), document.getElementById("plates"), { stills });

/** The world as the runner wrote it: the live API, or the local test copy while developing. */
let worldTag = null;
async function fetchWorld() {
  for (const url of ["/api/world", "/dev/world.json"]) {
    try {
      // "no-cache" revalidates: the server answers 304 while the world is unchanged, and the browser reuses its copy.
      const r = await fetch(url, { cache: "no-cache" });
      if (!r.ok || !(r.headers.get("content-type") ?? "").includes("json")) continue;
      const tag = r.headers.get("etag");
      if (tag && tag === worldTag) return "same";
      worldTag = tag;
      const d = await r.json();
      if (!d.markets) d.markets = await fetch("/dev/markets.json").then((x) => (x.ok ? x.json() : [])).catch(() => []);
      return d;
    } catch {}
  }
  return null;
}

let data = null;
const people = createPeople(world, { onSelect: (id) => window.dispatchEvent(new CustomEvent("gl:select", { detail: id })) });
const hud = createHud(hudEl);
const markets = createMarkets(hudEl, { getWorld: () => data, select: (id) => people.select(id), siteLabel: SITE_LABEL });
const guide = createGuide(hudEl, { select: (id) => people.select(id) });
// The dossier and the markets share one right-hand column, so they can never overlap.
const right = document.createElement("div");
right.className = "gl-right";
hudEl.append(right);
right.append(document.getElementById("gl-dossier"), document.getElementById("gl-markets"));
async function refresh() {
  const d = await fetchWorld();
  if (!d || d === "same") return;
  data = d;
  people.update(d);
  hud.update(d);
  guide.update(d);
}
await refresh();
markets.refresh();
// The world every 20 s, and every 3 s from the moment an update is due until the new one has landed.
(function worldLoop() {
  const due = data && Date.now() / 1000 >= data.nextUpdateUnix - 2;
  setTimeout(() => refresh().finally(worldLoop), due ? 3000 : 20000);
})();
window.__world = { ...world, people, hud, markets };
