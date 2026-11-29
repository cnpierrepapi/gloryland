// "How to play" (DO THIS -> GET THIS) and "The world now" (click-to-open numbers about the whole world).
import { SITE_LABEL } from "./people.js";

const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const n = (x) => Math.round(x).toLocaleString("en-GB");

const STEPS = [
  ["Tap any name on the map", "Their leader, what drives them, every choice they made and what they said, and their market."],
  ["Open “The world now”", "Who's growing, who's slipping, what everyone chose last round, and which old line has spread furthest."],
  ["Sign in with any email", "A wallet with a little devnet SOL. Nothing gets emailed. It's a demo."],
  ["Tap UP or DOWN on a people", "A 0.005 SOL bet. UP wins if their index ends at or above the line (the index now + 1%)."],
  ["Wait for the quarter hour", "Bets close a minute before. Then the leaders choose, the world runs five years, and winners get paid on their own."],
  ["Tap “this people's feed on Solana”", "Their record on chain. Anyone can read it, and the market settles from nothing else."],
];

export function createGuide(root, { select }) {
  root.insertAdjacentHTML(
    "beforeend",
    `<nav class="gl-chips"><button id="gl-howto-btn">How to play</button><button id="gl-world-btn">The world now</button><a href="/judges.html">For judges</a></nav>
     <div class="gl-modal" id="gl-howto" hidden><div class="gl-modal-card">
       <button class="gl-x" aria-label="close">×</button>
       <h2>How to play</h2>
       <p class="gl-muted">AI leaders run the human peoples of 300,000 years ago. You read them, then call each one UP or DOWN.</p>
       <ol class="gl-steps">${STEPS.map(([d, g]) => `<li><span class="gl-do">DO THIS</span><b>${d}</b><span class="gl-get">GET THIS</span><span>${g}</span></li>`).join("")}</ol>
       <button class="gl-go">Got it, show me the world</button>
     </div></div>
     <aside class="gl-card gl-world" id="gl-world" hidden></aside>`,
  );
  const howto = root.querySelector("#gl-howto"), panel = root.querySelector("#gl-world");
  const closeHowto = () => { howto.hidden = true; localStorage.setItem("gl-howto-seen", "1"); };
  root.querySelector("#gl-howto-btn").addEventListener("click", () => (howto.hidden = false));
  howto.querySelector(".gl-x").addEventListener("click", closeHowto);
  howto.querySelector(".gl-go").addEventListener("click", closeHowto);
  howto.addEventListener("click", (e) => { if (e.target === howto) closeHowto(); });
  if (!localStorage.getItem("gl-howto-seen") && !new URLSearchParams(location.search).has("stills")) howto.hidden = false;
  root.querySelector("#gl-world-btn").addEventListener("click", () => { panel.hidden = !panel.hidden; });

  let data = null;
  const open = new Set(["chose"]);
  function render() {
    if (!data || panel.hidden) return;
    const { state, leaders } = data;
    const alive = state.peoples.filter((p) => p.status === "alive");
    const name = (id) => leaders[id]?.name ?? `people ${id}`;
    // Each people's oldest ancestor: which start line it comes from.
    const root0 = (id) => { let k = id, guard = 0; while (leaders[k]?.parent != null && guard++ < 50) k = leaders[k].parent; return k; };
    const lines = new Map();
    for (const p of alive) {
      const r = root0(p.id), site = state.peoples.find((q) => q.id === r)?.site;
      const key = SITE_LABEL[site] ?? `line of people ${r}`;
      const v = lines.get(key) ?? { peoples: 0, people: 0, ids: [] };
      v.peoples++; v.people += p.headcount; v.ids.push(p.id);
      lines.set(key, v);
    }
    const chose = { EXPAND: 0, SPLIT: 0, HOLD: 0 };
    for (const p of alive) { const s = leaders[p.id]?.said?.at(-1); if (s && s.update === state.update) chose[s.choice]++; }
    const byIdx = [...alive].sort((a, b) => +b.index - +a.index);
    const item = (p, extra) => `<li><button data-id="${p.id}">${esc(name(p.id))}</button> <span>${extra}</span></li>`;
    const sec = (key, title, body) => `<details data-k="${key}" ${open.has(key) ? "open" : ""}><summary>${title}</summary>${body}</details>`;
    panel.innerHTML = `<button class="gl-x" aria-label="close">×</button><h3>The world now</h3>
      <div class="gl-nums">
        <div><b>${alive.length}</b><small>peoples</small></div>
        <div><b>${n(alive.reduce((a, p) => a + p.headcount, 0))}</b><small>people</small></div>
        <div><b>${n(alive.reduce((a, p) => a + p.land_km2, 0) / 1000)}k</b><small>km² held</small></div>
        <div><b>${state.update}</b><small>updates run</small></div>
      </div>
      ${sec("chose", `What they chose at update ${state.update}`, `<p class="gl-bar"><span class="expand" style="flex:${chose.EXPAND || 0.01}">EXPAND ${chose.EXPAND}</span><span class="split" style="flex:${chose.SPLIT || 0.01}">SPLIT ${chose.SPLIT}</span><span class="hold" style="flex:${chose.HOLD || 0.01}">HOLD ${chose.HOLD}</span></p>`)}
      ${sec("top", "Highest index", `<ol>${byIdx.slice(0, 6).map((p) => item(p, (+p.index).toFixed(1))).join("")}</ol>`)}
      ${sec("low", "Lowest index", `<ol>${byIdx.slice(-6).reverse().map((p) => item(p, (+p.index).toFixed(1))).join("")}</ol>`)}
      ${sec("big", "Biggest peoples", `<ol>${[...alive].sort((a, b) => b.headcount - a.headcount).slice(0, 6).map((p) => item(p, `${n(p.headcount)} people`)).join("")}</ol>`)}
      ${sec("lines", "Old lines and how far they spread", `<ol>${[...lines.entries()].sort((a, b) => b[1].people - a[1].people).map(([k, v]) => `<li><b>${esc(k)}</b> <span>${v.peoples > 1 ? `${v.peoples} peoples` : "one people"}, ${n(v.people)} in all</span></li>`).join("")}</ol>`)}
      <p class="gl-muted">Tap a name to fly there. Everything here comes from the same data the feed posts.</p>`;
    panel.querySelector(".gl-x").addEventListener("click", () => (panel.hidden = true));
    panel.querySelectorAll("details").forEach((d) => d.addEventListener("toggle", () => (d.open ? open.add(d.dataset.k) : open.delete(d.dataset.k))));
    panel.querySelectorAll("button[data-id]").forEach((b) => b.addEventListener("click", () => select(+b.dataset.id)));
  }
  root.querySelector("#gl-world-btn").addEventListener("click", render);
  return { update(d) { data = d; render(); } };
}
