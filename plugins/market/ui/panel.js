// The market plug-in's screens (money code lives only under plugins/). A demo sign-in makes a server wallet with a
// little devnet SOL; then each people's market for the next update can be bet on, UP or DOWN, until it closes a
// minute before the update. Pots and outcomes are read from chain by the server (/api/market/list, /api/market/me).
//
// Three places: a short "hot markets" card in the corner, the full Markets screen (search, sort, every open market,
// my open bets, my history), and an UP/DOWN block inside each people's dossier.
// The Solana library (~800 KB) loads only when someone connects their own wallet, never for everyone.
let sol3 = null;
const solana = () => (sol3 ??= Promise.all([import("buffer"), import("@solana/web3.js")]).then(([b, w]) => ({ Buffer: b.Buffer, ...w })));

// Your own wallet: Phantom signs each bet in its own window; the server only passes the signed bet on to devnet.
const phantom = () => window.phantom?.solana ?? (window.solana?.isPhantom ? window.solana : null);

/** The market program's bet instruction (same bytes as the keeper's betIx). */
function betIx({ Buffer, PublicKey, SystemProgram, SYSVAR_CLOCK_PUBKEY, TransactionInstruction }, program, market, bettor, yes, lamports, rent) {
  const d = Buffer.alloc(18);
  d[0] = 1;
  d[1] = yes ? 1 : 0;
  d.writeBigUInt64LE(BigInt(lamports), 2);
  d.writeBigUInt64LE(BigInt(rent), 10);
  const stake = PublicKey.findProgramAddressSync([Buffer.from("stake"), market.toBuffer(), bettor.toBuffer()], program)[0];
  return new TransactionInstruction({
    programId: program,
    data: d,
    keys: [
      { pubkey: market, isSigner: false, isWritable: true },
      { pubkey: stake, isSigner: false, isWritable: true },
      { pubkey: bettor, isSigner: true, isWritable: true },
      { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
      { pubkey: SYSVAR_CLOCK_PUBKEY, isSigner: false, isWritable: false },
    ],
  });
}

const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const mmss = (s) => (s <= 0 ? "closed" : `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`);
const sol = (x) => `${(+x).toFixed(3)} SOL`;
const MARKET_PROGRAM = "GF8Ssu8fGsnq1j6ohqs5dvBZrkV3AVe7pPKfErEBRbMB";
const explorer = (a) => `https://explorer.solana.com/address/${a}?cluster=devnet`;
const SIDE = { YES: "UP", NO: "DOWN" };
const STAKES = [0.005, 0.01, 0.02];

export function createMarkets(root, { getWorld, select, siteLabel = {} }) {
  root.insertAdjacentHTML(
    "beforeend",
    `<aside class="gl-card gl-markets" id="gl-markets"><h3>Markets <small id="gl-mclose"></small></h3><div id="gl-me"></div><div id="gl-mlist"><p class="gl-muted">loading…</p></div>
       <button class="gl-mopen">All markets · search · my bets</button></aside>
     <div class="gl-mview" id="gl-mview" hidden><div class="gl-mview-card">
       <header>
         <div><h2>Markets</h2><p class="gl-muted" id="gl-mv-q"></p></div>
         <div class="gl-mv-clock"><b id="gl-mv-close">–</b><small>until bets close</small></div>
         <button class="gl-x" aria-label="close">×</button>
       </header>
       <div class="gl-mv-me" id="gl-mv-me"></div>
       <nav class="gl-mv-tabs"><button data-tab="open" class="on">Open markets <i id="gl-mv-n-open"></i></button><button data-tab="mine">My bets <i id="gl-mv-n-mine"></i></button><button data-tab="past">History <i id="gl-mv-n-past"></i></button></nav>
       <div class="gl-mv-tools">
         <input type="search" id="gl-mv-search" placeholder="Search a leader, a people, a species or a place (e.g. Java, naledi, Tarumba)" aria-label="search" />
         <select id="gl-mv-sort" aria-label="sort">
           <option value="pot">Biggest pot</option><option value="hi">Highest index</option><option value="lo">Lowest index</option>
           <option value="name">Name A to Z</option><option value="new">Newest peoples</option>
         </select>
         <span class="gl-mv-stake" role="group" aria-label="stake">${STAKES.map((s, i) => `<button data-stake="${s}" class="${i === 0 ? "on" : ""}">${s}</button>`).join("")}<small>SOL a bet</small></span>
       </div>
       <div class="gl-mv-body" id="gl-mv-body"></div>
       <p class="gl-muted gl-mv-foot">Pari-mutuel, no fee, no house money: the winning side shares the whole pot. UP wins if the index ends at or above the line (the index now + 1%). Settled only from the feed, by
         <a href="${explorer(MARKET_PROGRAM)}" target="_blank" rel="noopener">the market program ↗</a>. Winnings are paid into your wallet on their own after each update.</p>
     </div></div>`,
  );
  const meEl = root.querySelector("#gl-me"), listEl = root.querySelector("#gl-mlist");
  const view = root.querySelector("#gl-mview"), body = view.querySelector("#gl-mv-body"), search = view.querySelector("#gl-mv-search"), sortSel = view.querySelector("#gl-mv-sort");
  let token = localStorage.getItem("gl-token"), me = null, markets = [], busy = false, tab = "open", stake = STAKES[0];
  let own = null; // the connected Phantom wallet's public key, when there is one

  // The Markets chip goes first in the top-right row, once the guide has made the row.
  setTimeout(() => {
    const chips = root.querySelector(".gl-chips");
    if (!chips) return;
    const b = document.createElement("button");
    b.className = "gl-chip-markets";
    b.textContent = "Markets";
    b.addEventListener("click", () => openView("open"));
    chips.prepend(b);
  }, 0);

  async function api(path, opts = {}) {
    const r = await fetch(path, { ...opts, headers: { "content-type": "application/json", ...(token ? { authorization: `Bearer ${token}` } : {}), ...(opts.headers ?? {}) } });
    if (!(r.headers.get("content-type") ?? "").includes("json")) throw new Error(`no market service (HTTP ${r.status})`);
    const j = await r.json();
    if (!r.ok) throw new Error(j.error ?? `HTTP ${r.status}`);
    return j;
  }

  // Everything known about a people, for cards and search.
  function info(id) {
    const w = getWorld();
    const p = w?.state.peoples.find((q) => q.id === id);
    const L = w?.leaders[id];
    let k = id, g = 0;
    while (w?.leaders[k]?.parent != null && g++ < 50) k = w.leaders[k].parent;
    const rootP = w?.state.peoples.find((q) => q.id === k);
    const parent = L?.parent != null ? (w.leaders[L.parent]?.name ?? `people ${L.parent}`) : null;
    const last = L?.said?.at(-1);
    const name = L?.name ?? `people ${id}`;
    const line = siteLabel[rootP?.site] ?? "";
    return { id, name, line, parent, last, temperament: L?.temperament ?? "", index: +(p?.index ?? 0), head: p?.headcount ?? 0,
      text: `${name} ${line} ${parent ?? ""} ${L?.temperament ?? ""}`.toLowerCase() };
  }

  // The update being bet on is the one after the world's current update (or a newer one the list already has).
  // Right after an update the keeper opens its markets batch by batch, so for a short while only some are open.
  const nextUpdate = () => Math.max((getWorld()?.state.update ?? -1) + 1, ...markets.map((m) => m.update), 0);
  // Open = not settled and not past its close time (bets close a minute before the update).
  const openMarkets = () => markets.filter((m) => m.update === nextUpdate() && m.outcome === "open" && Date.now() / 1000 < m.closeUnix);
  const alive = () => getWorld()?.state.peoples.filter((p) => p.status === "alive").length ?? 0;
  const running = () => { const w = getWorld(); return !!w && Date.now() / 1000 >= w.nextUpdateUnix - 1; };
  const opening = () => !running() && markets.filter((m) => m.update === nextUpdate()).length < alive();
  function status() {
    const w = getWorld(), n = nextUpdate();
    if (running()) return `Update ${(w?.state.update ?? 0) + 1} is running: the leaders are choosing. New markets open right after.`;
    if (opening()) return `Update ${n - 1} is settling. Markets for update ${n} are opening: <b>${markets.filter((m) => m.update === n).length} of ${alive()}</b> so far.`;
    return "";
  }
  // What 1 SOL on a side would return if the pots stayed as they are after your bet.
  const pays = (m, side) => { const Y = +m.yes + (side === "YES" ? stake : 0), N = +m.no + (side === "NO" ? stake : 0), mine = side === "YES" ? Y : N; return mine > 0 ? (Y + N) / mine : 1; };

  function renderMe() {
    const signin = `<form class="gl-signin"><input type="email" required placeholder="email (demo sign-in)" aria-label="email" /><button>Sign in</button></form>
      <p class="gl-muted">Demo: no email is sent. You get a wallet with a little devnet SOL to bet with.</p>
      ${phantom() ? `<button class="gl-phantom">Connect Phantom</button>` : `<a class="gl-phantom" href="https://phantom.com/download" target="_blank" rel="noopener">Get Phantom to bet from your own wallet ↗</a>`}
      <p class="gl-muted">Your own wallet: set Phantom to devnet (Settings → Developer settings → Testnet mode, Solana Devnet).</p>`;
    const open = me ? me.stakes.filter((s) => s.outcome === "open") : [];
    const wallet = me ? `<p class="gl-wallet">${own ? "<span class=\"gl-ph-tag\">Phantom</span> " : ""}<a href="${explorer(me.address)}" target="_blank" rel="noopener">${me.address.slice(0, 4)}…${me.address.slice(-4)}</a> · <b>${sol(me.sol)}</b>${open.length ? ` · <button class="gl-link" data-go="mine">${open.length} open bet${open.length > 1 ? "s" : ""}</button>` : ""} · <button class="gl-link" data-out>${own ? "disconnect" : "sign out"}</button></p>
      ${own && me.sol < 0.01 ? `<p class="gl-muted">Need devnet SOL? <a href="https://faucet.solana.com/" target="_blank" rel="noopener">faucet.solana.com ↗</a></p>` : ""}` : signin;
    for (const el of [meEl, view.querySelector("#gl-mv-me")]) {
      el.innerHTML = wallet;
      el.querySelector("form")?.addEventListener("submit", async (e) => {
        e.preventDefault();
        const btn = e.target.querySelector("button");
        btn.textContent = "making your wallet…";
        try {
          const r = await api("/api/market/signin", { method: "POST", body: JSON.stringify({ email: e.target.querySelector("input").value }) });
          token = r.token;
          localStorage.setItem("gl-token", token);
          await refreshMe();
        } catch (err) {
          btn.textContent = err.message;
        }
      });
      el.querySelector("[data-go]")?.addEventListener("click", (e) => openView(e.target.dataset.go));
      el.querySelector("button.gl-phantom")?.addEventListener("click", (e) => connect(e.target));
      el.querySelector("[data-out]")?.addEventListener("click", async () => {
        if (own) { await phantom()?.disconnect?.().catch(() => {}); own = null; localStorage.removeItem("gl-phantom"); }
        else { token = null; localStorage.removeItem("gl-token"); }
        me = null;
        renderMe();
        renderView();
        renderCorner();
      });
    }
    const n = (k, v) => (view.querySelector(`#gl-mv-n-${k}`).textContent = v ? v : "");
    n("mine", open.length);
    n("past", me ? me.stakes.length - open.length : 0);
  }

  async function connect(btn) {
    try {
      btn.textContent = "opening Phantom…";
      const r = await phantom().connect();
      own = r.publicKey.toString();
      localStorage.setItem("gl-phantom", "1");
      await refreshMe();
      renderCorner();
    } catch (err) {
      btn.textContent = err?.message ? `Phantom: ${err.message}`.slice(0, 60) : "Connect Phantom";
    }
  }

  async function refreshMe() {
    if (own) {
      try { me = await api(`/api/market/stakes?address=${own}`); } catch { /* keep the last read */ }
      renderMe();
      if (!view.hidden) renderView();
      return;
    }
    if (token) {
      try { me = await api("/api/market/me"); } catch { me = null; token = null; localStorage.removeItem("gl-token"); }
    }
    renderMe();
    if (!view.hidden) renderView();
  }

  const betButtons = (m) => (me && Date.now() / 1000 < m.closeUnix
    ? `<span class="gl-bets"><button data-m="${m.address}" data-side="YES">UP <small>×${pays(m, "YES").toFixed(2)}</small></button><button data-m="${m.address}" data-side="NO">DOWN <small>×${pays(m, "NO").toFixed(2)}</small></button></span>`
    : "");

  // The corner card: when bets close and the four biggest pots.
  function renderCorner() {
    const rows = [...openMarkets()].sort((a, b) => b.yes + b.no - (a.yes + a.no) || a.people - b.people).slice(0, 4);
    const st = status();
    listEl.innerHTML = (st ? `<p class="gl-opening">${st}</p>` : "") + (rows.length
      ? `<p class="gl-q">UP or DOWN at update ${nextUpdate()}: <b>${openMarkets().length}</b> markets open.</p>
         <ul>${rows.map((m) => `<li data-people="${m.people}"><button class="gl-who">${esc(info(m.people).name)}</button>
           <span class="gl-line">${info(m.people).index.toFixed(1)} → ${(+m.line).toFixed(2)}</span>
           <span class="gl-pots"><em class="yes">▲ ${sol(m.yes)}</em> <em class="no">▼ ${sol(m.no)}</em></span>${betButtons(m)}</li>`).join("")}</ul>`
      : st ? "" : `<p class="gl-muted">The next markets open after the next update.</p>`);
    wire(listEl);
  }

  function wire(el) {
    el.querySelectorAll("[data-people] .gl-who, .gl-who[data-people]").forEach((b) => b.addEventListener("click", () => {
      const id = +(b.dataset.people ?? b.closest("[data-people]").dataset.people);
      view.hidden = true;
      select(id);
    }));
    el.querySelectorAll(".gl-bets button").forEach((b) => b.addEventListener("click", () => bet(b.dataset.m, b.dataset.side, b)));
  }

  function openView(t) {
    tab = t;
    view.hidden = false;
    view.querySelectorAll(".gl-mv-tabs button").forEach((b) => b.classList.toggle("on", b.dataset.tab === tab));
    renderView();
    if (tab === "open") search.focus();
  }

  function matches(id) {
    const q = search.value.trim().toLowerCase();
    return !q || q.split(/\s+/).every((w) => info(id).text.includes(w));
  }

  function renderView() {
    if (view.hidden) return;
    const next = nextUpdate();
    const st = status();
    view.querySelector("#gl-mv-q").innerHTML = `Will each people's index end <b>UP</b> (at or above its line) or <b>DOWN</b> after update ${next}?${st ? `<span class="gl-opening">${st}</span>` : ""}`;
    view.querySelector("#gl-mv-n-open").textContent = openMarkets().length || "";
    view.querySelector(".gl-mv-tools").style.display = tab === "open" ? "" : "none";
    if (tab === "open") {
      const sorters = {
        pot: (a, b) => b.yes + b.no - (a.yes + a.no) || a.people - b.people,
        hi: (a, b) => info(b.people).index - info(a.people).index,
        lo: (a, b) => info(a.people).index - info(b.people).index,
        name: (a, b) => info(a.people).name.localeCompare(info(b.people).name),
        new: (a, b) => b.people - a.people,
      };
      const rows = openMarkets().filter((m) => matches(m.people)).sort(sorters[sortSel.value]);
      const mineOn = new Map((me?.stakes ?? []).filter((s) => s.outcome === "open").map((s) => [s.market, s]));
      body.innerHTML = rows.length
        ? `<div class="gl-mv-grid">${rows.map((m) => {
            const p = info(m.people), pot = m.yes + m.no, upShare = pot > 0 ? (m.yes / pot) * 100 : 50, my = mineOn.get(m.address);
            const move = p.index - 100;
            return `<article class="gl-mcard" data-people="${m.people}">
              <header><button class="gl-who">${esc(p.name)}</button><small>${esc(p.line || (p.parent ? `split from ${p.parent}'s people` : "a new people"))}</small></header>
              <div class="gl-mcard-nums"><div><b>${p.index.toFixed(1)}</b><small>index now <i class="${move >= 0 ? "up" : "down"}">${move >= 0 ? "▲" : "▼"} ${Math.abs(move).toFixed(1)}% since the start</i></small></div>
                <div><b>${(+m.line).toFixed(2)}</b><small>the line</small></div><div><b>${p.head.toLocaleString("en-GB")}</b><small>people</small></div></div>
              ${p.last ? `<p class="gl-mcard-said"><span class="gl-chose ${p.last.choice.toLowerCase()}">${p.last.choice}</span> ${p.last.fallback ? "<i>no answer: held by the public rule</i>" : `“${esc(p.last.line)}”`} <small>update ${p.last.update}</small></p>` : ""}
              <p class="gl-mcard-temp">${esc(p.temperament)}</p>
              <div class="gl-potbar" title="share of the pot on each side"><span class="yes" style="width:${upShare}%">▲ ${sol(m.yes)}</span><span class="no" style="width:${100 - upShare}%">▼ ${sol(m.no)}</span></div>
              ${my ? `<p class="gl-mine">Your bet: ${my.yes ? `UP ${sol(my.yes)}` : ""}${my.yes && my.no ? " · " : ""}${my.no ? `DOWN ${sol(my.no)}` : ""}</p>` : ""}
              ${betButtons(m) || (me ? `<p class="gl-muted">Bets closed.</p>` : `<p class="gl-muted">Sign in above to bet.</p>`)}
            </article>`;
          }).join("")}</div>`
        : `<p class="gl-muted">${openMarkets().length ? "No people matches that search." : st || "The next markets open after the next update."}</p>`;
    } else if (!me) {
      body.innerHTML = `<p class="gl-muted">Sign in above to see your bets.</p>`;
    } else {
      const list = me.stakes.filter((s) => (tab === "mine" ? s.outcome === "open" : s.outcome !== "open")).sort((a, b) => b.update - a.update || a.people - b.people);
      const side = (s) => [s.yes ? `UP ${sol(s.yes)}` : "", s.no ? `DOWN ${sol(s.no)}` : ""].filter(Boolean).join(" + ");
      const result = (s) => {
        if (s.outcome === "open") return `<span class="gl-res wait">waiting for update ${s.update}${Date.now() / 1000 < s.closeUnix ? `, bets close in ${mmss(s.closeUnix - Date.now() / 1000)}` : ""}</span>`;
        if (s.outcome === "refund") return `<span class="gl-res refund">refunded</span>`;
        const won = (s.outcome === "yes" && s.yes > 0) || (s.outcome === "no" && s.no > 0);
        return `<span class="gl-res ${won ? "won" : "lost"}">${s.outcome === "yes" ? "UP" : "DOWN"} won · you ${won ? "won" : "lost"}</span>`;
      };
      const staked = list.reduce((a, s) => a + s.yes + s.no, 0), back = list.reduce((a, s) => a + (s.payout ?? 0), 0);
      body.innerHTML = list.length
        ? `${tab === "past" ? `<p class="gl-mv-sum">${list.length} settled bet${list.length > 1 ? "s" : ""} · staked <b>${sol(staked)}</b> · came back <b>${sol(back)}</b> · net <b class="${back - staked >= 0 ? "up" : "down"}">${back - staked >= 0 ? "+" : ""}${(back - staked).toFixed(3)} SOL</b></p>` : ""}
           <table class="gl-mv-table"><thead><tr><th>People</th><th>Update</th><th>Your bet</th><th>Line</th><th>Pot ▲ / ▼</th><th>Result</th><th>${tab === "past" ? "Came back" : "Pays now"}</th><th></th></tr></thead><tbody>
           ${list.map((s) => {
             const now = s.outcome === "open" ? (s.yes ? (s.yes * (s.potYes + s.potNo)) / (s.potYes || 1) : 0) + (s.no ? (s.no * (s.potYes + s.potNo)) / (s.potNo || 1) : 0) : s.payout;
             return `<tr data-people="${s.people}"><td><button class="gl-who">${esc(info(s.people).name)}</button></td><td>${s.update}</td><td>${side(s)}</td><td>${(+s.line).toFixed(2)}</td>
               <td>${s.potYes.toFixed(3)} / ${s.potNo.toFixed(3)}</td><td>${result(s)}</td><td>${s.outcome === "open" ? "if it won: " : ""}${sol(now ?? 0)}${s.outcome !== "open" && s.payout > 0 ? (s.claimed ? " · paid" : " · paying") : ""}</td>
               <td><a href="${explorer(s.market)}" target="_blank" rel="noopener">chain ↗</a></td></tr>`;
           }).join("")}</tbody></table>`
        : `<p class="gl-muted">${tab === "mine" ? "No open bets. Pick a people on the Open markets tab." : "No settled bets yet. They show here after the update they were on."}</p>`;
    }
    wire(body);
  }

  async function bet(market, side, btn) {
    if (busy) return;
    busy = true;
    const was = btn.innerHTML;
    btn.textContent = "placing…";
    try {
      if (own) {
        btn.textContent = "approve in Phantom…";
        const [c, S] = await Promise.all([api("/api/market/chain"), solana()]);
        const me58 = new S.PublicKey(own);
        const tx = new S.Transaction({ feePayer: me58, recentBlockhash: c.blockhash })
          .add(betIx(S, new S.PublicKey(c.program), new S.PublicKey(market), me58, side === "YES", Math.round(stake * 1e9), c.stakeRent));
        const signed = await phantom().signTransaction(tx);
        btn.textContent = "placing…";
        await api("/api/market/relay", { method: "POST", body: JSON.stringify({ tx: S.Buffer.from(signed.serialize()).toString("base64") }) });
      } else {
        await api("/api/market/bet", { method: "POST", body: JSON.stringify({ market, side, sol: stake }) });
      }
      btn.textContent = `${SIDE[side]} ✓`;
      await Promise.all([refreshList(), refreshMe()]);
    } catch (err) {
      btn.textContent = err.message.slice(0, 40);
      btn.title = err.message;
      setTimeout(() => (btn.innerHTML = was), 4000);
    } finally {
      busy = false;
    }
  }

  async function refreshList() {
    try {
      const list = await api("/api/market/list");
      if (!Array.isArray(list)) throw new Error("bad list");
      markets = list;
    } catch {
      const w = getWorld();
      markets = (w?.markets ?? []).map((m) => ({ ...m, yes: 0, no: 0, outcome: m.resolved ? "settled" : "open" }));
    }
    renderCorner();
    renderView();
    renderDossier();
  }

  // The selected people's own market inside its dossier, with its own UP/DOWN.
  let dossier = null;
  function renderDossier() {
    if (!dossier?.el?.isConnected) return;
    const m = markets.find((x) => x.people === dossier.id && x.outcome === "open");
    if (!m) { dossier.el.innerHTML = ""; return; }
    dossier.el.innerHTML = `<h3>Its market</h3><p>UP if the index ends at or above <b>${(+m.line).toFixed(2)}</b> after update ${m.update}, DOWN if below. ▲ UP ${sol(m.yes)} · ▼ DOWN ${sol(m.no)}</p>
      ${betButtons(m) || `<button class="gl-link" data-go="open">${me ? "Bets closed. See all markets" : "Sign in to bet"}</button>`}`;
    dossier.el.querySelectorAll(".gl-bets button").forEach((b) => b.addEventListener("click", () => bet(b.dataset.m, b.dataset.side, b)));
    dossier.el.querySelector("[data-go]")?.addEventListener("click", () => openView("open"));
  }
  window.addEventListener("gl:dossier", (e) => { dossier = e.detail; renderDossier(); });

  view.querySelector(".gl-x").addEventListener("click", () => (view.hidden = true));
  view.addEventListener("click", (e) => { if (e.target === view) view.hidden = true; });
  window.addEventListener("keydown", (e) => { if (e.key === "Escape") view.hidden = true; });
  view.querySelectorAll(".gl-mv-tabs button").forEach((b) => b.addEventListener("click", () => openView(b.dataset.tab)));
  search.addEventListener("input", renderView);
  sortSel.addEventListener("change", renderView);
  view.querySelectorAll("[data-stake]").forEach((b) => b.addEventListener("click", () => {
    stake = +b.dataset.stake;
    view.querySelectorAll("[data-stake]").forEach((x) => x.classList.toggle("on", x === b));
    renderView();
    renderCorner();
  }));
  root.querySelector(".gl-mopen").addEventListener("click", () => openView("open"));

  // The clocks tick every second without redrawing anything you might be typing in.
  setInterval(() => {
    const m = openMarkets()[0];
    const t = m ? mmss(m.closeUnix - Date.now() / 1000) : running() ? "running" : opening() ? "opening" : "–";
    view.querySelector("#gl-mv-close").textContent = t;
    root.querySelector("#gl-mclose").textContent = m ? `· bets close in ${t}` : "";
  }, 1000);

  // Every 15 s normally; every 3 s while an update runs or its markets are still opening.
  async function loop() {
    await refreshList();
    setTimeout(loop, running() || opening() ? 3000 : 15000);
  }
  if (localStorage.getItem("gl-phantom") && phantom()) {
    phantom().connect({ onlyIfTrusted: true }).then((r) => { own = r.publicKey.toString(); refreshMe(); renderCorner(); }).catch(() => localStorage.removeItem("gl-phantom"));
  }
  refreshMe();
  loop();
  setInterval(refreshMe, 30000);
  return { refresh: refreshList, open: openView };
}
