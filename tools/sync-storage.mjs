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

function normalizeDestination(rawUrl) {
  try {
    const parsed = new URL(rawUrl);
    return `${parsed.origin.toLowerCase()}${parsed.pathname.replace(/\/+$/, "")}`;
  } catch {
    return rawUrl.trim().replace(/\/+$/, "").toLowerCase();
  }
}

function loadHashCache(filePath, expectedDestination) {
  if (!fs.existsSync(filePath)) return {};
  try {
    const parsed = JSON.parse(fs.readFileSync(filePath, "utf8"));
    if (
      parsed &&
      typeof parsed === "object" &&
      !Array.isArray(parsed) &&
      typeof parsed.destination === "string" &&
      normalizeDestination(parsed.destination) === expectedDestination &&
      parsed.hashes &&
      typeof parsed.hashes === "object" &&
      !Array.isArray(parsed.hashes)
    ) {
      return { ...parsed.hashes };
    }
    console.log("Discarding cached upload hashes (missing or mismatched destination URL).");
  } catch {
    console.warn("Discarding unreadable upload hash cache.");
  }
  return {};
}

const destinationId = normalizeDestination(SUPABASE_URL);
const cachePath = path.join(ROOT, ".cache", "storage-sync-hashes.json");
const hashCache = loadHashCache(cachePath, destinationId);

function sha256(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex");
}

const MAX_RETRIES = 5;

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function summarizeErrorBody(raw) {
  const titleMatch = raw.match(/<title>([^<]+)<\/title>/i);
  if (titleMatch) return titleMatch[1].trim();
  return raw.replace(/\s+/g, " ").trim().slice(0, 240);
}

async function uploadFile(bucket, objectPath, filePath, contentType) {
  const buf = fs.readFileSync(filePath);
  const digest = sha256(buf);
  const cacheKey = `${bucket}/${objectPath}`;
  if (hashCache[cacheKey] === digest) {
    return false;
  }

  const endpoint = `${SUPABASE_URL}/storage/v1/object/${bucket}/${objectPath.split("/").map(encodeURIComponent).join("/")}`;
  let lastError = null;
  for (let attempt = 1; attempt <= MAX_RETRIES; attempt++) {
    try {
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
        signal: AbortSignal.timeout(30_000),
      });

      if (res.ok) {
        hashCache[cacheKey] = digest;
        return true;
      }

      const errText = summarizeErrorBody(await res.text().catch(() => ""));
      const retryable = res.status === 429 || res.status >= 500;
      lastError = new Error(`Upload failed (${res.status}) for ${cacheKey}: ${errText}`);
      if (!retryable || attempt === MAX_RETRIES) {
        throw lastError;
      }
    } catch (err) {
      lastError = err;
      if (attempt === MAX_RETRIES || (err.message?.startsWith("Upload failed (") && !/Upload failed \((429|5\d\d)\)/.test(err.message))) {
        throw err;
      }
    }

    const delayMs = 1000 * 2 ** (attempt - 1) + Math.floor(Math.random() * 400);
    console.warn(`  retrying ${cacheKey} (${attempt}/${MAX_RETRIES}) in ${delayMs}ms: ${lastError.message}`);
    await sleep(delayMs);
  }
  throw lastError;
}

let uploadedCount = 0;

try {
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
    const CONCURRENCY = 4;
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
} finally {
  fs.mkdirSync(path.dirname(cachePath), { recursive: true });
  fs.writeFileSync(
    cachePath,
    JSON.stringify({ destination: destinationId, hashes: hashCache }, null, 2) + "\n",
  );
}
console.log(`Storage sync complete (${uploadedCount} new/updated objects uploaded).`);
