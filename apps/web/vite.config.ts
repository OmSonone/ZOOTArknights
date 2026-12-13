import { defineConfig } from "vite";
import type { Plugin } from "vite";
import react from "@vitejs/plugin-react";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { importApiMiddleware } from "./server/api.mjs";

const WEB_DIR = path.dirname(fileURLToPath(import.meta.url));
const SHARED_DATA_DIR = path.resolve(WEB_DIR, "../../data");
const DATA_FILES = ["operators.json", "items.json", "skins.json", "factions.json", "manifest.json"];

/**
 * Mounts /api/import in dev and preview so the game data import can make
 * server-side requests (the game APIs do not send CORS headers).
 */
const importApi: Plugin = {
  name: "zoot-import-api",
  configureServer(server) {
    server.middlewares.use(importApiMiddleware);
  },
  configurePreviewServer(server) {
    server.middlewares.use(importApiMiddleware);
  },
};

/**
 * Serves shared game data from `<repo>/data` under `/data/*.json` during dev/preview
 * and copies it into `dist/data/` during production builds.
 */
const sharedData: Plugin = {
  name: "zoot-shared-data",
  configureServer(server) {
    server.middlewares.use("/data", (req, res, next) => {
      const file = (req.url ?? "").replace(/^\/+/, "").split("?")[0];
      if (!DATA_FILES.includes(file)) return next();
      const target = path.join(SHARED_DATA_DIR, file);
      if (!fs.existsSync(target)) return next();
      res.setHeader("Content-Type", "application/json; charset=utf-8");
      res.end(fs.readFileSync(target));
    });
  },
  configurePreviewServer(server) {
    server.middlewares.use("/data", (req, res, next) => {
      const file = (req.url ?? "").replace(/^\/+/, "").split("?")[0];
      if (!DATA_FILES.includes(file)) return next();
      const target = path.join(SHARED_DATA_DIR, file);
      if (!fs.existsSync(target)) return next();
      res.setHeader("Content-Type", "application/json; charset=utf-8");
      res.end(fs.readFileSync(target));
    });
  },
  closeBundle() {
    const outDir = path.join(WEB_DIR, "dist", "data");
    fs.mkdirSync(outDir, { recursive: true });
    for (const file of DATA_FILES) {
      const src = path.join(SHARED_DATA_DIR, file);
      if (fs.existsSync(src)) {
        fs.copyFileSync(src, path.join(outDir, file));
      }
    }
  },
};

export default defineConfig({
  envDir: "../..",
  base: "/",
  plugins: [react(), importApi, sharedData],
  server: {
    port: 5173,
    open: false,
  },
  build: {
    target: "es2022",
    chunkSizeWarningLimit: 900,
  },
});
