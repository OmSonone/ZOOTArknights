# ZOOT

**ZOOT — Zeroth Order Oil Tank** — a local-first **Arknights** roster, collection, and
material planner with a **React 19 + Vite** web app, a native **Rust (`egui`)** desktop
companion for **Windows & macOS**, and an optional **Supabase** backend for cloud sync,
CORS-free Yostar account import, and self-hosted game data/assets.

The name is a nod to Closure's replacement for PRTS.

Your save lives locally (`localStorage` on web, `zoot_save.json` with atomic backups on
desktop) and can be exported to JSON at any time. Optional cloud sync (Google/Discord login
via Supabase) keeps your save in sync across devices.

For AI agents working on this repo, read **[AGENTS.md](AGENTS.md)** first. For contribution
rules, see **[CONTRIBUTING.md](CONTRIBUTING.md)**.

## Features

| Route / Tab   | What it does                                                                                                                                |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `/`           | **Roster** — all 443 operators with your progress, class/rarity/ownership filters, favourites, `/` search shortcut, and Operator Peek.      |
| `/collection` | **Collection** — owned-only stats: coverage, rarity donut, class spread, mastery/module investment, missing 6★ list.                        |
| `/planner`    | **Planner** — target-state goals (E2 L90 + per-skill masteries + modules), aggregated materials, per-item crafting, depot stock, farm list. |
| `/input`      | **Input** — per-operator editor (promotion, level, skill level, each mastery, each module, potential, skins) plus JSON save export/import.  |
| `/import`     | **Import** — sync directly from a Yostar account (EN/JP/KR) and read depot counts from screenshots.                                         |
| `/profile`    | **Profile** — doctor card (name, UID, server, level, onboard date, assistant, three support slots), cloud sync, and desktop save tools.     |

Other niceties: light/dark themes, searchable dropdowns with keyboard navigation and a
mobile bottom sheet, reduced-motion support, image fallbacks with local disk caching on
desktop, and a responsive layout from 320 px up.

## Quick start

### Web app

```bash
npm install
npm run dev        # http://localhost:5173  (app + local import API)
npm run build      # production build in apps/web/dist/
npm run preview    # preview the build (app + import API)
npm start          # production local server on http://127.0.0.1:4173
```

### Desktop app (Windows & macOS)

Prebuilt Windows installers (`.exe` / portable `.zip`) and macOS Universal bundles
(`.dmg` / `.tar.gz`) are published on the
[Releases](https://github.com/OmSonone/ZOOTArknights/releases) page.

To run or build from source (requires Rust toolchain):

```bash
npm run desktop:run    # launch native zoot-gui desktop app
npm run desktop:test   # run zoot-core / zoot-gui workspace tests
npm run desktop:lint   # run cargo clippy with -D warnings
```

See [apps/desktop/README.md](apps/desktop/README.md) for packaging scripts
(`build-windows.ps1` and `build-macos.sh`) and save file locations.

## How planning works

A goal is a **target state**, not a single action:

```ts
{
  elite: 2,            // target promotion
  level: 90,           // target level in that promotion
  skillLevel: 7,
  masteries: { "0": 3, "1": 1 },   // per skill, independent
  modules: { uniequip_002_svrash: 3 }
}
```

The planner expands one goal into the rows you need to farm:

| Row                                   | Contents                                  |
| ------------------------------------- | ----------------------------------------- |
| Elite 1 / Elite 2                     | promotion materials + promotion LMD       |
| Level 1→50 (E0), 1→80 (E1), 1→90 (E2) | EXP + leveling LMD, one row per promotion |
| Skill Level 1→7                       | skill upgrade materials                   |
| S1 · … / S2 · …                       | each mastery is an independent row        |
| LOR-X · …                             | each module stage is an independent row   |

Level caps follow the target promotion and rarity, matching the game:

| Rarity | E0  | E1  | E2  |
| ------ | --- | --- | --- |
| 6★     | 50  | 80  | 90  |
| 5★     | 50  | 70  | 80  |
| 4★     | 45  | 60  | 70  |
| 3★     | 40  | 55  | 55  |
| 1–2★   | 30  | —   | —   |

Requirements enforced by the editor (and warned about for imported/legacy goals):

- Masteries need **E2 + Skill Level 7**.
- Modules need **E2** and level **40 / 50 / 60** for 4★ / 5★ / 6★.
- Skill level above 4 needs **E1**.
- 3★ operators have no mastery controls.

Material costs are aggregated across open goals, optionally expanded through workshop
recipes (per-item crafting toggles or global auto/all), then compared with your depot.
Chips are treated as farmable leaves because the chip recipe graph is cyclic. `totalLmd`
includes crafting fees; promotion LMD is counted once (in the Elite rows, not in level rows).

Reference numbers for a 6★ E0L1 → E2L90: **1,111,400 EXP**, **1,124,796 leveling LMD** +
**210,000 promotion LMD**.

## Optional cloud save & backend (Supabase)

Off by default. To keep your save across browsers/devices or host your own Edge Functions
and Storage buckets:

1. Create a Supabase project and apply `supabase/schema.sql` and
   `supabase/migrations/20261213_backend_v2.sql` (`supabase db push`).
2. Enable the **Discord** and/or **Google** providers (**Authentication → Providers**) and
   add your app URLs (e.g. `http://localhost:5173`, `http://localhost:*` for desktop RFC 8252
   OAuth loopback) under **Redirect URLs**.
3. Optionally deploy the `yostar-import` and `game-data` Edge Functions (see
   [supabase/README.md](supabase/README.md)).
4. Copy `.env.example` to `.env.local`, fill in `VITE_SUPABASE_URL` and
   `VITE_SUPABASE_ANON_KEY`, and restart `npm run dev` (or build the desktop app with those
   env vars set).
5. Sign in from **Profile → Cloud save**. The first sign-in uploads your local save; if both
   sides differ you choose which to keep.

## Deploy (Render, free tier)

`apps/web/render.yaml` runs `npm start` on one service that serves the site and the import
API (`HOST=0.0.0.0`, port from Render).

1. Render dashboard → **New → Blueprint** → pick this repo.
2. Set `VITE_SUPABASE_URL` and `VITE_SUPABASE_ANON_KEY` when prompted (optional).
3. Add `https://<service>.onrender.com/**` to Supabase **Redirect URLs** (and Site URL).

Notes: the free tier sleeps when idle (slow first load) and has limited RAM, so depot OCR
may be slow. The import API is public once deployed; it stores nothing and only talks to the
official Yostar hosts.

## Import from the game

Import is optional and unofficial. Credentials travel only between your device and the
official Yostar/game endpoints (via the local web proxy, the desktop client directly, or your
own Supabase `yostar-import` Edge Function when configured on static web builds).

**Yostar (EN / JP / KR)**

1. Enter the email bound to Arknights in game (User Center → Bind Email) and request a
   code. Google/Apple sign-ins are not bound emails.
2. Enter the code. ZOOT performs the game login chain:
   `yostar/send-code → yostar/get-auth → user/login → u8/user/v1/getToken → account/login → account/syncData`.
3. The response is mapped into the save: operators, promotions, levels, skills, per-skill
   masteries, modules, skins, potentials (optionally from tokens), profile, supports, depot,
   and LMD.

Logging in through Yostar **signs the game client out**. If "save credentials" is ticked,
the token is stored locally (`zoot.import-token.v1` on web); **Forget** removes it. Imports of
a level-1 account are rejected (that usually means the email was not bound to the main
account).

**Depot screenshots**

Full-screen depot screenshots are processed **locally** by
[Arkntools depot-recognition](https://github.com/arkntools/depot-recognition). The model
data (a few MB) is downloaded once and cached in `apps/web/server/.cache` (gitignored).
Recognized counts are shown for review before applying.

**Local Web API**

| Endpoint                 | Purpose                                  |
| ------------------------ | ---------------------------------------- |
| `POST /api/import/mail`  | ask Yostar to email a code               |
| `POST /api/import/data`  | email+code login, or reuse a saved token |
| `POST /api/import/depot` | OCR depot screenshots                    |
| `GET /api/import/health` | server/OCR availability                  |

`npm start` binds to `127.0.0.1` by default so these endpoints are not exposed to the LAN
(`HOST`/`PORT` can override).

## Data & assets

`data/{operators,items,skins,factions,manifest}.json` are compiled directly from unmodified
Arknights Excel tables by [tools/compile-data.mjs](tools/compile-data.mjs) plus live
Yostar/Hypergryph version checks (443 operators, 98 items).

Refresh manually or automatically via `.github/workflows/data-sync.yml` (daily at `06:00 UTC`):

```bash
npm run update-data   # compiles data/*.json and checks live Yostar/Hypergryph versions
```

Art (avatars, item/skill/module icons, rank badges) is extracted from official AssetBundles
by [tools/extract-sprites.py](tools/extract-sprites.py) and synced to Supabase Storage via
`.github/workflows/asset-sync.yml` (weekly) and `tools/sync-storage.mjs` (configurable via
`VITE_CDN_BASE` / `ZOOT_CDN_BASE`). Missing art falls back to a placeholder tile.

## Project layout

```text
data/                 compiled game data + manifest.json (shared by Web and Desktop)
tools/                compile-data.mjs, update-data.mjs, extract-sprites.py, sync-storage.mjs
supabase/             Postgres schema/migrations + yostar-import & game-data Edge Functions
apps/web/             React 19 + Vite web workspace (src/, e2e/, server/)
apps/desktop/         Native Rust Windows & macOS companion (zoot-core, zoot-gui, packaging)
.github/workflows/    CI checks, Windows/macOS releases, daily data sync, weekly asset sync
```

## Save file

On web, everything lives under `zoot.state.v1` (plus `zoot.theme`), with automatic migration
from legacy `arknights-adda.*` keys on first load. On desktop, the same schema is stored in
`zoot_save.json` alongside a rolling backup file.

```json
{
  "version": 1,
  "roster": {
    "char_172_svrash": {
      "op_id": "char_172_svrash",
      "favorite": true,
      "potential": 6,
      "elite": 2,
      "level": 90,
      "skill_level": 7,
      "masteries": [3, 3, 3],
      "modules": { "uniequip_002_svrash": 3 },
      "skin": null
    }
  },
  "goals": [
    {
      "id": "…",
      "opId": "char_172_svrash",
      "order": 1,
      "elite": 2,
      "level": 90,
      "skillLevel": 7,
      "masteries": { "0": 3 },
      "modules": { "uniequip_002_svrash": 3 }
    }
  ],
  "depot": { "30012": 42, "4001": 1200000 },
  "profile": {
    "name": "",
    "uid": "",
    "server": "EN",
    "level": 1,
    "onboard": "",
    "assistant": null,
    "supports": [null, null, null]
  },
  "plannerSettings": {
    "includeCrafting": true,
    "ignoreLmd": false,
    "showBattleRecords": true,
    "craftingItems": []
  }
}
```

**Input → Export** downloads `zoot-save-YYYY-MM-DD.json`; the Import dialog accepts the file
(or pasted JSON) and replaces the save. Legacy per-category goals are migrated automatically
on load.

## Verification

```bash
npm run lint
npm run format:check
npm run typecheck
npm run build
npm test
npm run test:e2e
npm run desktop:test
npm run desktop:lint
```

The planner maths were verified against a reference implementation for every skill-level
range (8,757), every mastery range (5,736), every module stage range (3,018) and a
combined "all masteries M3 + all modules stage 3" goal per operator (417); all matched.
Promotion/level totals were cross-checked per promotion and for full targets including
mid-promotion starts, e.g. 6★ E0L1→E2L90 = 1,111,400 EXP / 1,334,796 total LMD
(1,124,796 leveling + 210,000 promotion), 5★ E0L1→E2L80 = 734,400 / 819,325,
4★ E0L1→E2L70 = 484,000 / 482,003, 3★ E0L1→E1L55 = 115,400 / 104,040.
Sanity is not modelled — upgrades cost EXP/LMD/materials, and the bundled data has no
stage drop or sanity rates. Both the TypeScript web engine and Rust `zoot-core` engine are
covered by automated unit and E2E tests in `.github/workflows/ci.yml`.

## Contributing

Contributions are welcome! Please read **[CONTRIBUTING.md](CONTRIBUTING.md)** for branch
naming, Conventional Commits, and PR expectations.

## Limitations

- No groups, presets, events, recruitment or gacha tools.
- Import supports EN/JP/KR only; CN/Skland is not implemented.
- Art needs internet (desktop caches fetched images on disk); depot OCR requires Node locally.
- Unofficial project, not endorsed by Hypergryph/Yostar; use import at your own risk.

## Acknowledgments

- Inspired by [Krooster](https://krooster.com) ([ak-roster](https://github.com/neeia/ak-roster), 0BSD).
  Cost tables, planner algorithms, and Yostar auth details were originally inspired by ak-roster.
- Game data sourced from [ArknightsAssets](https://github.com/ArknightsAssets/ArknightsGamedata)
  and [Kengxxiao/ArknightsGameData](https://github.com/Kengxxiao/ArknightsGameData).
- Arknights and its assets belong to Hypergryph and Studio Montagne. This project is
  unaffiliated with and not endorsed by them.
- Licensed under the [MIT License](LICENSE). See **[NOTICE.md](NOTICE.md)** for full
  attribution details.
