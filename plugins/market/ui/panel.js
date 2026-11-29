// The market plug-in's panel (money code lives only under plugins/). A demo sign-in makes a server wallet with a
// little devnet SOL; then each people's market for the next update can be bet on, YES or NO, until it closes a
// minute before the update. Pots and outcomes are read from chain by the server (/api/market/list).
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const mmss = (s) => (s <= 0 ? "closed" : `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`);
const sol = (x) => `${(+x).toFixed(3)} SOL`;
const MARKET_PROGRAM = "GF8Ssu8fGsnq1j6ohqs5dvBZrkV3AVe7pPKfErEBRbMB";

export function createMarkets(root, { getWorld, select }) {
  root.insertAdjacentHTML("beforeend", `<aside class="gl-card gl-markets" id="gl-markets"><h3>Markets</h3><div id="gl-me"></div><div id="gl-mlist"><p class="gl-muted">loading…</p></div>
    <p class="gl-muted">Pari-mutuel, no fee, no house money: winners share the pot. Settled from the feed by
    <a href="https://explorer.solana.com/address/${MARKET_PROGRAM}?cluster=devnet" target="_blank" rel="noopener">the market program ↗</a>.</p></aside>`);
  const meEl = root.querySelector("#gl-me"), listEl = root.querySelector("#gl-mlist");
  let token = localStorage.getItem("gl-token"), me = null, markets = [], busy = false;

  async function api(path, opts = {}) {
    const r = await fetch(path, { ...opts, headers: { "content-type": "application/json", ...(token ? { authorization: `Bearer ${token}` } : {}), ...(opts.headers ?? {}) } });
    if (!(r.headers.get("content-type") ?? "").includes("json")) throw new Error(`no market service (HTTP ${r.status})`);
    const j = await r.json();
    if (!r.ok) throw new Error(j.error ?? `HTTP ${r.status}`);
    return j;
  }

  function renderMe() {
    if (!me) {
      meEl.innerHTML = `<form class="gl-signin"><input type="email" required placeholder="email (demo sign-in)" aria-label="email" /><button>Sign in</button></form>
        <p class="gl-muted">Demo: no email is sent. You get a wallet with a little devnet SOL to bet with.</p>`;
      meEl.querySelector("form").addEventListener("submit", async (e) => {
        e.preventDefault();
        const email = e.target.querySelector("input").value;
        meEl.querySelector("button").textContent = "making your wallet…";
        try {
          const r = await api("/api/market/signin", { method: "POST", body: JSON.stringify({ email }) });
          token = r.token;
          localStorage.setItem("gl-token", token);
          await refreshMe();
        } catch (err) {
          meEl.querySelector("button").textContent = err.message;
        }
      });
      return;
    }
    const open = me.stakes.filter((s) => !s.claimed);
    meEl.innerHTML = `<p class="gl-wallet"><a href="https://explorer.solana.com/address/${me.address}?cluster=devnet" target="_blank" rel="noopener">${me.address.slice(0, 4)}…${me.address.slice(-4)}</a> · <b>${sol(me.sol)}</b>${open.length ? ` · ${open.length} open bet${open.length > 1 ? "s" : ""}` : ""}</p>`;
  }

  async function refreshMe() {
    if (!token) return renderMe();
    try { me = await api("/api/market/me"); } catch { me = null; token = null; localStorage.removeItem("gl-token"); }
    renderMe();
  }

  function render() {
    const w = getWorld();
    if (!w) return;
    const now = Date.now() / 1000;
    const next = Math.max(0, ...markets.map((m) => m.update));
    const rows = markets.filter((m) => m.update === next).sort((a, b) => a.people - b.people);
    const last = markets.filter((m) => m.update === next - 1 && m.outcome !== "open");
    const name = (id) => w.leaders[id]?.name ?? `people ${id}`;
    const nowIdx = (id) => +(w.state.peoples.find((p) => p.id === id)?.index ?? 0);
    const said = { yes: "UP", no: "DOWN", refund: "refunded" };
    listEl.innerHTML = rows.length
      ? `<p class="gl-q">UP or DOWN at update ${next}? <b>UP</b> wins if a people's index ends at or above its line (the index now + 1%), <b>DOWN</b> if it ends below. Closes in <b>${mmss(rows[0].closeUnix - now)}</b>.</p>
         <ul>${rows.map((m) => `<li data-people="${m.people}">
           <button class="gl-who">${esc(name(m.people))}</button>
           <span class="gl-line">${nowIdx(m.people).toFixed(1)} → ${(+m.line).toFixed(2)}</span>
           <span class="gl-pots"><em class="yes">▲ ${sol(m.yes)}</em> <em class="no">▼ ${sol(m.no)}</em></span>
           ${me && now < m.closeUnix ? `<span class="gl-bets"><button data-m="${m.address}" data-side="YES">UP</button><button data-m="${m.address}" data-side="NO">DOWN</button></span>` : ""}
         </li>`).join("")}</ul>
         ${me ? "" : `<p class="gl-muted">Sign in above to bet UP or DOWN (0.005 SOL a tap).</p>`}
         ${last.length ? `<p class="gl-muted">Update ${next - 1}: ${last.map((m) => `${esc(name(m.people))} ${said[m.outcome] ?? m.outcome}`).join(" · ")}</p>` : ""}`
      : `<p class="gl-muted">The next markets open after the next update.</p>`;
    listEl.querySelectorAll(".gl-who").forEach((b) => b.addEventListener("click", () => select(+b.closest("li").dataset.people)));
    listEl.querySelectorAll(".gl-bets button").forEach((b) => b.addEventListener("click", () => bet(b.dataset.m, b.dataset.side, b)));
  }

  async function bet(market, side, btn) {
    if (busy) return;
    busy = true;
    btn.textContent = "…";
    try {
      await api("/api/market/bet", { method: "POST", body: JSON.stringify({ market, side, sol: 0.005 }) });
      await Promise.all([refreshList(), refreshMe()]);
    } catch (err) {
      btn.textContent = "!";
      btn.title = err.message;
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
    render();
  }

  // A people's own market inside its dossier.
  window.addEventListener("gl:dossier", (e) => {
    const m = markets.find((x) => x.people === e.detail.id && x.outcome === "open");
    if (!m || !e.detail.el) return;
    e.detail.el.innerHTML = `<h3>Its market</h3><p>UP if the index ends at or above <b>${(+m.line).toFixed(2)}</b> after update ${m.update}, DOWN if below. ▲ UP ${sol(m.yes)} · ▼ DOWN ${sol(m.no)}</p>`;
  });

  refreshMe();
  refreshList();
  setInterval(refreshList, 15000);
  setInterval(render, 1000);
  return { refresh: refreshList };
}
