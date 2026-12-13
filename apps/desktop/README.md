# ZOOT (Native PC & macOS Desktop Companion)

Native Windows and macOS desktop companion for **ZOOT (Zeroth Order Oil Tank)** built with Rust + `egui`/`eframe`.

## Workspace layout

- `crates/zoot-core` — Pure Rust domain library:
  - `constants.rs` — EXP/LMD tables, promotion/skill/module caps
  - `types.rs` — Serde models matching `data/*.json` and `zoot.state.v1`
  - `data.rs` — Loads `operators.json`, `items.json`, `skins.json`, `factions.json` (including macOS `Contents/Resources/data`)
  - `operator.rs` — Operator clamping and progression rules
  - `storage.rs` — Save normalization (including legacy goal migration), atomic writes + rolling `.backup.json` recovery, and `DesktopPrefs` (`zoot_prefs.json`)
  - `planner.rs` — `leveling_cost`, `goal_view`, `build_material_plan`, crafting helpers, `battle_record_plan`, Penguin Stats export
  - `import.rs` — Direct Yostar EN/JP/KR login (`send-code` → `get-auth` → `user/login` → `u8` → `account/login` → `account/syncData`) and account mapping
  - `cloud.rs` — Supabase REST `public.saves` sync + Google/Discord OAuth PKCE (RFC 8252 loopback listener; optional `zoot://auth/callback` via `ZOOT_OAUTH_DEEPLINK=1`)
  - `ocr.rs` — Local Node bridge to `apps/web/server/depotOcr.mjs` (`@arkntools/depot-recognition`)
- `crates/zoot-gui` — Native desktop UI mirroring the ZOOT web app:
  - **Sidebar + Page Header** — ZootMark logo, page count badges, Light/Dark theme toggle
  - **Roster** — Stat strip, filters, responsive portrait card grid with rarity ribbons, Operator Peek modal
  - **Collection** — Coverage, rarity & class breakdowns, missing 6★ portraits
  - **Planner** — Target-state Goal Editor, task breakdown, Farm vs All materials, Depot Stock tab, crafting toggles + `+1 Craft`, Battle Records, Penguin JSON copy
  - **Input** — Portrait-equipped operator picker + full progression editor
  - **Import** — Direct Yostar EN/JP/KR account sync + saved credentials + local Depot OCR
  - **Profile** — Cloud Save card (Google/Discord sync), Doctor card, support slots, save location & backup recovery, `zoot.state.v1` JSON import/export

## Commands

Run from the repository root (`ZOOTArknights`) in a fresh terminal:

```powershell
# Run core unit tests
cargo test --manifest-path apps/desktop/Cargo.toml --workspace

# Launch the native desktop GUI
cargo run --manifest-path apps/desktop/Cargo.toml -p zoot-gui

# Release build (optimized)
cargo build --manifest-path apps/desktop/Cargo.toml -p zoot-gui --release

# Build Windows Setup installer + Portable zip into dist-release/
powershell -ExecutionPolicy Bypass -File apps/desktop/scripts/build-windows.ps1
```

On macOS:

```bash
# Build Universal ZOOT.app + .dmg + .tar.gz into dist-release/
chmod +x apps/desktop/scripts/build-macos.sh
./apps/desktop/scripts/build-macos.sh
```

## Release & Cloud Auth One-Time Setup

1. **Supabase Redirect URI**: Add `http://localhost:*` (or `http://localhost:5173`, `http://localhost:4173`, `http://localhost:54321`) under **Authentication → URL Configuration → Redirect URLs** in your Supabase project so OAuth returns cleanly to the local RFC 8252 loopback callback listener.
2. **GitHub Actions Secrets** (for tag-triggered releases via `.github/workflows/release.yml`): Add `VITE_SUPABASE_URL` and `VITE_SUPABASE_ANON_KEY` in **Settings → Secrets and variables → Actions** so GitHub-built binaries bake in the public Supabase config.
3. **Publish a release**: Push a tag such as `v0.1.0` (or trigger **Desktop Release** manually) to attach `ZOOT-Setup-<version>-x64.exe` and `ZOOT-Portable-<version>-x64.zip` to a GitHub Release.

Operator portraits and item icons are cached on disk in the local app cache directory after first fetch.
