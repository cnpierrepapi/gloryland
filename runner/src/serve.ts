// The runner's web side: the built 3D site (web/dist) and /api/world (what the runner last wrote, plus where to
// find it on chain). Plug-ins may answer their own routes first (the market plug-in serves /api/market/*); the
// runner itself has no money routes.
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join, normalize, resolve } from "node:path";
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

export function json(res: ServerResponse, status: number, body: unknown) {
  res.writeHead(status, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
  res.end(JSON.stringify(body));
}

export type ServeOpts = { port: number; webDist: string; stateDir: string; chainInfo: () => Promise<unknown>; plugins: HttpPlugin[] };

export function serve(o: ServeOpts) {
  const root = resolve(o.webDist);
  const server = createServer(async (req, res) => {
    try {
      const url = new URL(req.url ?? "/", "http://local");
      for (const p of o.plugins) if (p.http && (await p.http(req, res, url))) return;
      if (url.pathname === "/api/world") {
        const f = join(o.stateDir, "world.json");
        if (!existsSync(f)) return json(res, 503, { error: "the world has not run its first update yet" });
        const world = JSON.parse(readFileSync(f, "utf8"));
        const mk = join(o.stateDir, "markets.json");
        world.markets = existsSync(mk) ? JSON.parse(readFileSync(mk, "utf8")) : [];
        world.chain = await o.chainInfo();
        return json(res, 200, world);
      }
      if (url.pathname === "/health") return json(res, 200, { ok: true });
      // Static files, never outside web/dist.
      let path = normalize(join(root, decodeURIComponent(url.pathname)));
      if (!path.startsWith(root)) return json(res, 403, { error: "no" });
      if (!existsSync(path) || statSync(path).isDirectory()) path = join(root, "index.html");
      const type = TYPES[extname(path)] ?? "application/octet-stream";
      const cache = /\.(glb|bin)$/.test(path) || path.includes(`${join(root, "assets")}`) ? "public, max-age=86400" : "no-cache";
      res.writeHead(200, { "content-type": type, "cache-control": cache });
      res.end(readFileSync(path));
    } catch (e) {
      json(res, 500, { error: String((e as Error).message ?? e) });
    }
  });
  server.listen(o.port, () => console.log(`serving on :${o.port}`));
  return server;
}
