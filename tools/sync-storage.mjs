#!/usr/bin/env node
/**
 * Syncs compiled `data/*.json` -> Supabase Storage `game-data` bucket,
 * and optional extracted `.webp` images -> Supabase Storage `game-assets` bucket.
 *
 * Skips unchanged files using a local SHA-256 manifest cache so incremental syncs
 * only upload newly changed files.
 *
 * Required env (from process.env or .env.local):
 *   SUPABASE_URL (or VITE_SUPABASE_URL)
 *   SUPABASE_SERVICE_ROLE_KEY
 */
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function loadEnvLocal() {
  for (const fname of [".env.local", ".env"]) {
    const p = path.join(ROOT, fname);
    if (!fs.existsSync(p)) continue;
    for (const raw of fs.readFileSync(p, "utf8").split(/\r?\n/)) {
      const line = raw.trim();
      if (!line || line.startsWith("#")) continue;
      const eq = line.indexOf("=");
      if (eq <= 0) continue;
      const k = line.slice(0, eq).trim();
      const v = line.slice(eq + 1).trim().replace(/^["']|["']$/g, "");
      if (k && v && !process.env[k]) {
        process.env[k] = v;
      }
    }
  }
}

loadEnvLocal();

const SUPABASE_URL = (process.env.SUPABASE_URL || process.env.VITE_SUPABASE_URL || "").replace(/\/+$/, "");
const SERVICE_KEY = process.env.SUPABASE_SERVICE_ROLE_KEY || "";

if (!SUPABASE_URL || !SERVICE_KEY) {
  console.error("Missing SUPABASE_URL (or VITE_SUPABASE_URL) and SUPABASE_SERVICE_ROLE_KEY.");
  process.exit(1);
}

const args = process.argv.slice(2);
const assetsIdx = args.indexOf("--assets");
const assetsDir = assetsIdx >= 0 && args[assetsIdx + 1] ? path.resolve(args[assetsIdx + 1]) : null;
const skipData = args.includes("--skip-data");

const cachePath = path.join(ROOT, ".cache", "storage-sync-hashes.json");
const hashCache = fs.existsSync(cachePath) ? JSON.parse(fs.readFileSync(cachePath, "utf8")) : {};

function sha256(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex");
}

async function uploadFile(bucket, objectPath, filePath, contentType) {
  const buf = fs.readFileSync(filePath);
  const digest = sha256(buf);
  const cacheKey = `${bucket}/${objectPath}`;
  if (hashCache[cacheKey] === digest) {
    return false;
  }

  const endpoint = `${SUPABASE_URL}/storage/v1/object/${bucket}/${objectPath.split("/").map(encodeURIComponent).join("/")}`;
  const res = await fetch(endpoint, {
    method: "PUT",
    headers: {
      Authorization: `Bearer ${SERVICE_KEY}`,
      apikey: SERVICE_KEY,
      "Content-Type": contentType,
      "x-upsert": "true",
      "Cache-Control": bucket === "game-assets" ? "public, max-age=31536000, immutable" : "public, max-age=300",
    },
    body: buf,
  });

  if (!res.ok) {
    const errText = await res.text().catch(() => "");
    throw new Error(`Upload failed (${res.status}) for ${cacheKey}: ${errText}`);
  }
  hashCache[cacheKey] = digest;
  return true;
}

let uploadedCount = 0;

if (!skipData) {
  const dataDir = path.join(ROOT, "data");
  for (const name of ["operators.json", "items.json", "skins.json", "factions.json", "manifest.json"]) {
    const p = path.join(dataDir, name);
    if (!fs.existsSync(p)) continue;
    if (await uploadFile("game-data", name, p, "application/json; charset=utf-8")) {
      uploadedCount++;
      console.log(`Uploaded game-data/${name}`);
    }
  }
}

if (assetsDir && fs.existsSync(assetsDir)) {
  const files = [];
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (entry.isFile() && /\.(webp|png)$/i.test(entry.name)) files.push(full);
    }
  };
  walk(assetsDir);

  let idx = 0;
  const CONCURRENCY = 8;
  async function worker() {
    while (idx < files.length) {
      const file = files[idx++];
      const rel = path.relative(assetsDir, file).replace(/\\/g, "/");
      const objectPath = rel.startsWith("images/") ? rel : `images/${rel}`;
      const mime = file.endsWith(".png") ? "image/png" : "image/webp";
      if (await uploadFile("game-assets", objectPath, file, mime)) {
        uploadedCount++;
        if (uploadedCount % 50 === 0) {
          console.log(`  uploaded ${uploadedCount} files…`);
        }
      }
    }
  }
  await Promise.all(Array.from({ length: CONCURRENCY }, () => worker()));
}

fs.mkdirSync(path.dirname(cachePath), { recursive: true });
fs.writeFileSync(cachePath, JSON.stringify(hashCache, null, 2) + "\n");
console.log(`Storage sync complete (${uploadedCount} new/updated objects uploaded).`);
