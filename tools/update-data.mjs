#!/usr/bin/env node
/**
 * Refreshes data/{operators,items,skins,factions,manifest}.json using ZOOT's own
 * Arknights table compiler + official Yostar/Hypergryph live version metadata.
 *
 * Usage:
 *   npm run update-data                 # sparse-clones unmodified raw Excel tables
 *   node tools/update-data.mjs --raw ./path/to/raw-gamedata
 */
import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { compileGameData } from "./compile-data.mjs";

const RAW_TABLES_REPO = "https://github.com/ArknightsAssets/ArknightsGamedata.git";
const USER_AGENT = "Dalvik/2.1.0 (Linux; U; Android 11; KB2000 Build/RP1A.201005.001)";

const ENDPOINTS = {
  en: "https://ak-conf.arknights.global/config/prod/official/network_config",
  jp: "https://ak-conf.arknights.jp/config/prod/official/network_config",
  kr: "https://ak-conf.arknights.kr/config/prod/official/network_config",
  cn: "https://ak-conf.hypergryph.com/config/prod/official/network_config",
};

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const outDir = path.join(root, "data");
const overridesPath = path.join(root, "tools", "metadata-overrides.json");

async function fetchLiveVersion(region, configUrl) {
  try {
    const res = await fetch(configUrl, {
      headers: { "User-Agent": USER_AGENT },
      signal: AbortSignal.timeout(12_000),
    });
    if (!res.ok) return null;
    const body = await res.json();
    const content = typeof body?.content === "string" ? JSON.parse(body.content) : null;
    const hv = content?.configs?.[content.funcVer]?.network?.hv;
    if (!hv) return null;
    const verUrl = String(hv).replace("{0}", "Android");
    const verRes = await fetch(verUrl, {
      headers: { "User-Agent": USER_AGENT },
      signal: AbortSignal.timeout(12_000),
    });
    if (!verRes.ok) return null;
    const ver = await verRes.json();
    return {
      resVersion: String(ver?.resVersion ?? ""),
      clientVersion: String(ver?.clientVersion ?? ""),
    };
  } catch (err) {
    console.warn(`Could not query live ${region.toUpperCase()} version: ${err.message}`);
    return null;
  }
}

function sha256File(filePath) {
  const buf = fs.readFileSync(filePath);
  return crypto.createHash("sha256").update(buf).digest("hex");
}

function readDataVersionTxt(rawDir, region) {
  const p = path.join(rawDir, region, "gamedata", "excel", "data_version.txt");
  if (!fs.existsSync(p)) return null;
  return fs.readFileSync(p, "utf8").trim() || null;
}

const args = process.argv.slice(2);
const rawFlagIdx = args.indexOf("--raw");
const explicitRawDir = rawFlagIdx >= 0 && args[rawFlagIdx + 1] ? path.resolve(args[rawFlagIdx + 1]) : null;

let tempDir = null;
const rawDir =
  explicitRawDir ??
  (() => {
    tempDir = fs.mkdtempSync(path.join(os.tmpdir(), "zoot-raw-data-"));
    console.log("Fetching unmodified official game tables (cn + en)…");
    execFileSync(
      "git",
      ["clone", "--depth", "1", "--filter=blob:none", "--sparse", RAW_TABLES_REPO, tempDir],
      { stdio: "inherit" },
    );
    execFileSync("git", ["-C", tempDir, "sparse-checkout", "set", "cn/gamedata/excel", "en/gamedata/excel"], {
      stdio: "inherit",
    });
    return tempDir;
  })();

try {
  const overrides = fs.existsSync(overridesPath)
    ? JSON.parse(fs.readFileSync(overridesPath, "utf8"))
    : {};

  console.log("Compiling operators, items, skins, and factions…");
  const compiled = compileGameData(rawDir, overrides);
  fs.mkdirSync(outDir, { recursive: true });

  const hashes = {};
  for (const [key, obj] of Object.entries(compiled)) {
    const dest = path.join(outDir, `${key}.json`);
    const content = JSON.stringify(obj, null, 2) + "\n";
    fs.writeFileSync(dest, content);
    hashes[key] = sha256File(dest);
    const kb = (fs.statSync(dest).size / 1024).toFixed(0);
    console.log(`  wrote ${key}.json (${kb} kB)`);
  }

  const [enLive, jpLive, krLive, cnLive] = await Promise.all([
    fetchLiveVersion("en", ENDPOINTS.en),
    fetchLiveVersion("jp", ENDPOINTS.jp),
    fetchLiveVersion("kr", ENDPOINTS.kr),
    fetchLiveVersion("cn", ENDPOINTS.cn),
  ]);

  const manifest = {
    schemaVersion: 1,
    updatedAt: new Date().toISOString(),
    liveVersions: {
      en: enLive,
      jp: jpLive,
      kr: krLive,
      cn: cnLive,
    },
    tableVersions: {
      en: readDataVersionTxt(rawDir, "en"),
      cn: readDataVersionTxt(rawDir, "cn"),
    },
    counts: {
      operators: Object.keys(compiled.operators).length,
      items: Object.keys(compiled.items).length,
      skinOperators: Object.keys(compiled.skins).length,
      factions: Object.keys(compiled.factions).length,
    },
    hashes,
  };

  fs.writeFileSync(path.join(outDir, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");
  console.log(
    `Updated manifest.json (${manifest.counts.operators} operators, EN res=${enLive?.resVersion ?? "n/a"}, CN res=${cnLive?.resVersion ?? "n/a"})`,
  );
} finally {
  if (tempDir) {
    fs.rmSync(tempDir, { recursive: true, force: true });
  }
}
