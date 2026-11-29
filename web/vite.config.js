import { defineConfig } from "vite";
import { fileURLToPath } from "node:url";

const here = (p) => fileURLToPath(new URL(p, import.meta.url));

// The market panel lives in ../plugins/market/ui (money code only under plugins/); let Vite read it, and resolve its
// Solana imports from this app's node_modules (a file outside web/ never looks in web/node_modules on its own).
export default defineConfig({
  server: { fs: { allow: [".."] } },
  resolve: { alias: { "@solana/web3.js": here("./node_modules/@solana/web3.js"), buffer: here("./node_modules/buffer") } },
  build: { rollupOptions: { input: { landing: "index.html", main: "world.html", judges: "judges.html" } } },
});
