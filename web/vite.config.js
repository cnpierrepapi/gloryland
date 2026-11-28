import { defineConfig } from "vite";

// The market panel lives in ../plugins/market/ui (money code only under plugins/); let Vite read it.
export default defineConfig({ server: { fs: { allow: [".."] } } });
