# Testing

| Layer                         | Location                                                           | Command                                                           |
| ----------------------------- | ------------------------------------------------------------------ | ----------------------------------------------------------------- |
| Frontend unit (Bun, coverage) | `tests/unit/*.test.ts`                                             | `bun run test:unit`                                               |
| Packaging scripts             | `tests/unit/packagingScripts.test.ts`                              | `bun run test:packaging` (skips the Windows audit without `pwsh`) |
| Browser UI (Playwright)       | `tests/*.spec.ts`, fixtures in `tests/fixtures/`                   | `bun run test:playwright`                                         |
| Rust unit/integration         | `#[cfg(test)]` modules and `tests.rs` files under `src-tauri/src/` | `bun run quality:rust`                                            |

## Gates

- Before committing: `bun run lint`, `bun run format:check`; translation
  changes need `bun run check:translations`; native changes need
  `bun run quality:rust` with the committed `Cargo.lock` and the BUILD.md
  prerequisites. A Git pre-commit hook (`scripts/pre-commit-check.ts`) runs
  checks on staged files.
- CI (`.github/workflows/`): `code-quality.yml` (translations, secrets, model
  languages, lint, tsc, unit tests, `bun audit`, format), `playwright.yml`,
  `test.yml` (cargo fmt, clippy, tests, audit), `nix-check.yml`, native builds
  (`build.yml`, `build-windows.yml`, `main-build.yml` on push to main,
  `pr-test-build.yml`).
- `bun run quality:check` reproduces the frontend gate locally.

## Evidence

Dispatcher and coordinator tests do not replace a real GUI check: several
dictations, a short shortcut press, the ready indicator and paste into a
target app must be confirmed by an operator on a real machine. Keep source
tests, CI, built artifacts and installed runtime as separate evidence.
