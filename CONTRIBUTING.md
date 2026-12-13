# Contributing to ZOOT

Thanks for contributing to **ZOOT (Zeroth Order Oil Tank)**!

## Workflow

1. Branch from `main` using `feature/...` (or `fix/...`, `chore/...`). Direct pushes to `main` are protected — all changes go through pull requests.
2. Follow **Conventional Commits** (`commitlint` checks every commit and PR on CI):
   - Format: `type(scope): subject` (e.g., `feat(planner): add module filter`)
   - Types: `feat`, `fix`, `chore`, `refactor`, `style`, `docs`, `test`, `perf`, `ci`
   - Optional scopes: `planner`, `roster`, `input`, `import`, `profile`, `ui`, `store`, `cloud`, `server`, `desktop`, `ci`, `deps`
3. Keep PR titles in the same Conventional Commit format.
4. Preserve existing attribution in [NOTICE.md](NOTICE.md) and [README.md](README.md).
5. Never commit credentials, emails, Yostar tokens, `.env.local`, or test artifacts.

## Local checks before opening a PR

Pre-commit hooks run Prettier via `lint-staged`. Before pushing, run the CI checks for the parts you touched:

```bash
# Web & formatting checks
npm run lint
npm run format:check
npm run typecheck
npm run build
npm test
npm run test:e2e

# Desktop (Rust) checks
cargo fmt --manifest-path apps/desktop/Cargo.toml --check
npm run desktop:test
npm run desktop:lint
```

## Notes

- **Planner math**: Any change to `apps/web/src/lib/planner.ts` or `apps/desktop/crates/zoot-core/src/planner.rs` should keep Web and Desktop totals in parity.
- **Game data**: Do not hand-edit compiled `data/*.json`; run `npm run update-data` when updating tables.
- **AI agents**: See [AGENTS.md](AGENTS.md) for detailed architecture and verification notes.
