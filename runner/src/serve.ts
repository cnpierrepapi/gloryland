// The runner's web side: the built 3D site (web/dist) and /api/world (what the runner last wrote, plus where to
// find it on chain). Plug-ins may answer their own routes first (the market plug-in serves /api/market/*); the
// runner itself has no money routes.
//
// Cheap to serve (29 Nov): every file is read once, compressed once (brotli and gzip) and kept in memory with an
// ETag, so a browser that already has it gets a 304 and no body. /api/world is rebuilt only when world.json or
// markets.json changes (every 15 minutes), carries only the markets still in play and each leader's last 10 lines
// (the full history of one people is /api/leader?id=N), and is answered with a 304 to the page's polls in between.
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join, normalize, resolve } from "node:path";
import { createHash } from "node:crypto";
import { brotliCompressSync, constants as zc, gzipSync } from "node:zlib";
import type { Plugin } from "./plugins.ts";

export type HttpPlugin = Plugin & { http?: (req: IncomingMessage, res: ServerResponse, url: URL) => Promise<boolean> };

const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".bin": "application/octet-stream",
  ".glb": "model/gltf-binary",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".txt": "text/plain; charset=utf-8",
};
const COMPRESS = new Set([".html", ".js", ".css", ".json", ".bin", ".glb", ".svg", ".txt"]);
/** How many of each leader's lines /api/world carries; the dossier asks /api/leader for the rest. */
export const SAID_IN_WORLD = 10;

export function json(res: ServerResponse, status: number, body: unknown) {
  res.writeHead(status, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
  res.end(JSON.stringify(body));
}

/** A response body kept ready: raw, brotli and gzip, with its ETag. */
type Packed = { raw: Buffer; br?: Buffer; gz?: Buffer; etag: string; type: string; cache: string };

export function pack(raw: Buffer, type: string, cache: string, compress: boolean, quality = 11): Packed {
  const etag = `"${createHash("sha1").update(raw).digest("base64url").slice(0, 20)}"`;
  if (!compress || raw.length < 1024) return { raw, etag, type, cache };
  const br = brotliCompressSync(raw, { params: { [zc.BROTLI_PARAM_QUALITY]: quality, [zc.BROTLI_PARAM_SIZE_HINT]: raw.length } });
  const gz = gzipSync(raw, { level: quality >= 9 ? 9 : 6 });
  // Already-compressed data (some GLB parts) may not shrink; never send a bigger body.
  return { raw, etag, type, cache, br: br.length < raw.length ? br : undefined, gz: gz.length < raw.length ? gz : undefined };
}

export function send(req: IncomingMessage, res: ServerResponse, p: Packed) {
  const head: Record<string, string> = { "content-type": p.type, "cache-control": p.cache, etag: p.etag, vary: "accept-encoding" };
  if (req.headers["if-none-match"] === p.etag) {
    res.writeHead(304, head);
    return res.end();
  }
  const ae = String(req.headers["accept-encoding"] ?? "");
  let body = p.raw;
  if (p.br && /\bbr\b/.test(ae)) { body = p.br; head["content-encoding"] = "br"; }
  else if (p.gz && /\bgzip\b/.test(ae)) { body = p.gz; head["content-encoding"] = "gzip"; }
  head["content-length"] = String(body.length);
  res.writeHead(200, head);
  res.end(req.method === "HEAD" ? undefined : body);
}

type Said = { update: number };
type Leader = { said?: Said[]; saidTotal?: number };
type MarketRow = { update: number };

/** What the page needs from the runner's files: markets still in play, each leader's last lines. */
export function slimWorld(world: { state: { update: number }; leaders: Record<string, Leader> }, markets: MarketRow[]) {
  const leaders: Record<string, Leader> = {};
  for (const [id, l] of Object.entries(world.leaders)) {
    const said = l.said ?? [];
    leaders[id] = { ...l, said: said.slice(-SAID_IN_WORLD), saidTotal: said.length };
  }
  return { ...world, leaders, markets: markets.filter((m) => m.update >= world.state.update) };
}

export type ServeOpts = { port: number; webDist: string; stateDir: string; chainInfo: () => Promise<unknown>; plugins: HttpPlugin[] };

export function serve(o: ServeOpts) {
  const root = resolve(o.webDist);
  const files = new Map<string, Packed>();
  let worldCache: { key: string; packed: Packed; leaders: Record<string, Leader> } | null = null;

  const mtime = (f: string) => (existsSync(f) ? statSync(f).mtimeMs : 0);

  async function world(): Promise<typeof worldCache> {
    const wf = join(o.stateDir, "world.json"), mf = join(o.stateDir, "markets.json");
    if (!existsSync(wf)) return null;
    const key = `${mtime(wf)}:${mtime(mf)}`;
    if (worldCache?.key === key) return worldCache;
    const raw = JSON.parse(readFileSync(wf, "utf8"));
    const markets = existsSync(mf) ? JSON.parse(readFileSync(mf, "utf8")) : [];
    const body = { ...slimWorld(raw, markets), chain: await o.chainInfo() };
    worldCache = { key, packed: pack(Buffer.from(JSON.stringify(body)), TYPES[".json"], "no-cache", true, 5), leaders: raw.leaders };
    return worldCache;
  }

  function file(path: string): Packed {
    let p = files.get(path);
    if (!p) {
      const ext = extname(path);
      // Vite's hashed files never change under the same name; models and terrain rarely; the pages always revalidate.
      const cache = path.startsWith(join(root, "assets")) ? "public, max-age=31536000, immutable" : /\.(glb|bin)$/.test(path) ? "public, max-age=604800" : "no-cache";
      p = pack(readFileSync(path), TYPES[ext] ?? "application/octet-stream", cache, COMPRESS.has(ext));
      files.set(path, p);
    }
    return p;
  }

  const server = createServer(async (req, res) => {
    try {
      const url = new URL(req.url ?? "/", "http://local");
      for (const p of o.plugins) if (p.http && (await p.http(req, res, url))) return;
      if (url.pathname === "/api/world") {
        const w = await world();
        if (!w) return json(res, 503, { error: "the world has not run its first update yet" });
        return send(req, res, w.packed);
      }
      if (url.pathname === "/api/leader") {
        const w = await world();
        const l = w?.leaders[url.searchParams.get("id") ?? ""];
        if (!l) return json(res, 404, { error: "no such people" });
        return send(req, res, pack(Buffer.from(JSON.stringify(l)), TYPES[".json"], "no-cache", true, 5));
      }
      if (url.pathname === "/health") return json(res, 200, { ok: true });
      // Static files, never outside web/dist.
      let path = normalize(join(root, decodeURIComponent(url.pathname)));
      if (!path.startsWith(root)) return json(res, 403, { error: "no" });
      if (!existsSync(path) || statSync(path).isDirectory()) path = join(root, "index.html");
      return send(req, res, file(path));
    } catch (e) {
      json(res, 500, { error: String((e as Error).message ?? e) });
    }
  });
  server.listen(o.port, () => console.log(`serving on :${o.port}`));
  return server;
}
