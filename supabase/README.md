# ZOOT Supabase Backend

This folder holds the database migrations and Edge Functions powering ZOOT's cloud features:

- `schema.sql` / `migrations/20261213_backend_v2.sql`
  - `public.saves`: cloud sync state per user (RLS-protected)
  - `public.save_history`: rolling backup snapshots
  - `public.public_profiles`: optional shareable read-only roster snapshots
  - `storage.buckets`: public `game-data` and `game-assets` buckets for hot-updating JSON & `.webp` assets without relying on external CDNs
- `functions/yostar-import`: stateless CORS-enabled Yostar EN/JP/KR account import proxy for the static Web app
- `functions/game-data`: serves `manifest.json` + live Yostar/Hypergryph `resVersion` metadata

## Deploy

```bash
# 1. Apply Postgres tables, RLS policies, and Storage buckets
supabase db push

# 2. Deploy stateless Edge Functions (accessible anonymously via project anon key)
supabase functions deploy yostar-import --no-verify-jwt
supabase functions deploy game-data --no-verify-jwt
```

## Automated Daily Game Data Sync

`.github/workflows/data-sync.yml` runs daily at `06:00 UTC` (or via manual dispatch). Add these GitHub Actions Secrets so new game updates automatically upload to your `game-data` bucket too:

- `SUPABASE_URL`
- `SUPABASE_SERVICE_ROLE_KEY`
