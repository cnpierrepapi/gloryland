// The HUD: the clock dial, the Earth panel (start state), and a people's dossier (the "judging people" tool,
// PLAN 10: who they are, what they chose and said; no forecasts, the laws are public).
import { SITE_LABEL, colourOf } from "./people.js";

const fmtYears = (year) => `${(-year).toLocaleString("en-GB")} years before our time`;
const mmss = (s) => (s <= 0 ? "now" : `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`);
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const explorer = (addr) => `https://explorer.solana.com/address/${addr}?cluster=devnet`;

export function createHud(root, { onSelect } = {}) {
  root.insertAdjacentHTML(
    "beforeend",
    `<div class="gl-dial" id="gl-dial">loading the world…</div>
     <aside class="gl-card gl-earth" id="gl-earth"></aside>
     <aside class="gl-card gl-dossier" id="gl-dossier" hidden></aside>`,
  );
  const dial = root.querySelector("#gl-dial"), earth = root.querySelector("#gl-earth"), dossier = root.querySelector("#gl-dossier");
  let data = null, selected = null;

  earth.innerHTML = `<h3>The Earth at the start</h3>
    <dl>
      <dt>sea level</dt><dd>−42.88 m</dd>
      <dt>CO₂</dt><dd>248.9 ppm</dd>
      <dt>temperature</dt><dd>−1.23 °C vs today</dd>
      <dt>ice volume</dt><dd>0.283 of the ice-age peak</dd>
    </dl>
    <p>300,000 years ago. Sea level from Spratt &amp; Lisiecki 2016; CO₂, temperature and ice from Talento &amp; Ganopolski 2021's
    model as rebuilt here. Land colour is today's Earth (NASA Blue Marble) standing in for the start.</p>`;

  function tick() {
    if (!data) return;
    const now = Date.now() / 1000, s = data.state;
    dial.innerHTML = now >= data.nextUpdateUnix
      ? `update ${s.update} · ${fmtYears(s.year)} · <b>update ${s.update + 1} is running…</b> the leaders are choosing`
      : `update ${s.update} · ${fmtYears(s.year)} · next update in <b>${mmss(data.nextUpdateUnix - now)}</b> · markets close in <b>${now >= data.marketsCloseUnix ? "closed until the update" : mmss(data.marketsCloseUnix - now)}</b>`;
  }
  setInterval(tick, 1000);

  const fullSaid = new Map();
  function renderDossier() {
    if (selected == null || !data) return;
    const p = data.state.peoples.find((q) => q.id === selected);
    const l = data.leaders[selected];
    if (!p) return;
    const site = p.site && SITE_LABEL[p.site];
    const parent = l?.parent != null ? data.leaders[l.parent]?.name : null;
    // The world carries the last 10 lines; fetch the full history once per people per update when there is more.
    const full = fullSaid.get(selected);
    const short = l?.said ?? [];
    if ((l?.saidTotal ?? short.length) > short.length && full?.total !== l.saidTotal) {
      const id = selected, total = l.saidTotal;
      fullSaid.set(id, { total, said: short });
      fetch(`/api/leader?id=${id}`).then((r) => (r.ok ? r.json() : null)).then((x) => {
        if (x?.said) { fullSaid.set(id, { total, said: x.said }); if (selected === id) renderDossier(); }
      }).catch(() => {});
    }
    const said = [...(full?.total === l?.saidTotal ? full.said : short)].reverse();
    const feed = data.chain?.feeds?.[selected];
    dossier.hidden = false;
    dossier.style.setProperty("--people", `#${colourOf(selected).toString(16).padStart(6, "0")}`);
    dossier.innerHTML = `<button class="gl-x" aria-label="close">×</button>
      <h2>${esc(l?.name ?? "a new people")}</h2>
      <p class="gl-meta">${esc(site ?? (parent ? `split from ${parent}'s people` : "a new people"))}${p.status !== "alive" ? ` · ${esc(p.status)}` : ""}</p>
      <p class="gl-temper">${esc(l?.temperament ?? "")}</p>
      <div class="gl-nums">
        <div><b>${Number.parseFloat(p.index).toFixed(1)}</b><small>index (100 = start)</small></div>
        <div><b>${p.headcount.toLocaleString("en-GB")}</b><small>people</small></div>
        <div><b>${Number.parseFloat(p.food).toFixed(2)}</b><small>food security</small></div>
        <div><b>${p.land_km2.toLocaleString("en-GB")}</b><small>km² of land</small></div>
      </div>
      <div id="gl-dossier-market" class="gl-dmarket"></div>
      <h3>What they chose</h3>
      <ol class="gl-said">${said.map((x) => `<li><span class="gl-choice ${x.choice.toLowerCase()}">${x.choice}</span> ${x.fallback ? "<i>(no answer: held by the public rule)</i>" : `“${esc(x.line)}”`} <small>update ${x.update}</small></li>`).join("") || "<li><i>no choices yet</i></li>"}</ol>
      <details><summary>What the temperament does</summary><p>It is one line in the leader's prompt every update, so it shapes what the AI chooses. No law reads it: food, births, deaths and the index only change through the choices.</p></details>
      <details><summary>How their numbers work</summary><p>Food security is what their land feeds (19.83 people per 100 km²) over how many they are. Above 1 they grow, below 1 they go hungry. The index is 100 × √(people / people at start) × (food / food at start)^¼ × (skills)^¼, and skills don't move yet.</p></details>
      ${(() => { const kids = Object.values(data.leaders).filter((x) => x.parent === selected); return kids.length || parent ? `<details><summary>Family</summary><p>${parent ? `Split from ${esc(parent)}'s people. ` : ""}${kids.length ? `Peoples that split from them: ${kids.map((k) => esc(k.name ?? `people ${k.people}`)).join(", ")}.` : ""}</p></details>` : ""; })()}
      ${feed ? `<a class="gl-chain" href="${explorer(feed)}" target="_blank" rel="noopener">this people's feed on Solana ↗</a>` : ""}`;
    dossier.querySelector(".gl-x").addEventListener("click", () => { dossier.hidden = true; selected = null; });
    window.dispatchEvent(new CustomEvent("gl:dossier", { detail: { id: selected, el: dossier.querySelector("#gl-dossier-market") } }));
  }

  window.addEventListener("gl:select", (e) => { selected = e.detail; renderDossier(); });

  return {
    update(d) {
      data = d;
      tick();
      renderDossier();
    },
    select: (id) => { selected = id; renderDossier(); onSelect?.(id); },
  };
}
