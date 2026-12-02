# Engineering standards

Shared baseline for every repository of this owner. Source: the agent-config
`rules-manager` template; update it there and copy it unchanged. Project files
may tighten these rules and must state any exception with its reason.

## Code size and structure

- Keep authored source files at or under 400 lines. Split along cohesive
  boundaries (feature, layer, component), not arbitrarily. Generated files,
  vendored code, lockfiles, data/fixtures and engine-serialized assets are exempt.
- When you touch a file already above 400 lines, split the part you change or
  record it in `docs/agents/known-debt.md`.
- Functions stay small and focused (about 50 lines), with at most four levels of
  nesting. Prefer early returns and named helpers.
- Organize by feature or domain. Reuse existing code before writing new code.
  No speculative abstraction before a second real caller.
- Remove dead code, unused imports, unused files and unused dependencies that
  your change creates or exposes.
- No hardcoded configuration: use constants, typed config or environment.

## Tests

- Every behavior change, bug fix and new feature comes with automated tests in
  the project's existing runner. A bug fix starts with a failing regression test
  when practical.
- Test observable behavior and invariants: unit tests for rules and error paths,
  integration tests for contracts (API, database, protocol), end-to-end checks
  for critical user journeys.
- Tests are deterministic and independent: dummy data, injected time and
  randomness, no production URLs or credentials, disposable fixtures cleaned up.
- Run the relevant tests, lint, type-check and build before committing. Report
  failures and checks that could not run; never present a skipped check as green.

## Security (OWASP Top 10 and OWASP API Security Top 10)

- Authorization on the server for every request and object: check the actor owns
  or may access the object (BOLA/IDOR) and may perform the function (BFLA). Never
  trust client-side checks, hidden fields or obfuscation.
- Authentication: hashed passwords (bcrypt/Argon2), short-lived verified tokens,
  revocation, `HttpOnly` + `Secure` + `SameSite` cookies, no tokens in URLs or
  browser storage when a cookie works, CSRF protection for cookie-authenticated
  state changes.
- Validate every external input at the boundary with a schema (type, length,
  range, allowlist). Reject unknown fields that could mass-assign properties.
  Return only the fields the caller may see.
- Injection: parameterized SQL only; no shell, `eval` or template rendering with
  untrusted input; encode output for its context; sanitize untrusted HTML.
- Resource limits: rate limits, pagination caps, body/upload size limits,
  timeouts and bounded queues on every public or expensive operation.
- SSRF and redirects: restrict outbound destinations influenced by users;
  validate redirect targets against an allowlist.
- Secrets live in environment variables or a secret manager, never in source,
  logs, client bundles, examples or Git history. `.env` files stay ignored.
- Errors returned to clients carry no stack traces, SQL, paths or infrastructure
  details. Log context server-side without secrets or personal data.
- Pin dependencies and run the package manager's audit when they change. Treat
  third-party API responses as untrusted input.
- Configuration: CORS restricted to known origins (never `*` with credentials),
  security headers, debug modes off in production, unused endpoints removed.

## Errors, data and resources

- Handle errors explicitly; never swallow them silently. Clear messages for users,
  detailed context in server logs.
- Prefer immutable data; do not mutate arguments.
- Multi-step writes use transactions; value-changing operations are idempotent.
- Close connections, files, timers, listeners and workers you open.
- Measure before optimizing; bound memory, concurrency and retries.

## Git and delivery

- Work on `main` in the canonical checkout unless a branch is requested.
  Preserve unrelated local changes; stage only the files your task owns.
- Commit messages: `<type>(<scope>): <description>` with `feat`, `fix`,
  `refactor`, `docs`, `test`, `chore`, `perf`, `ci`.
- Review the staged diff for secrets, debug output and unrelated files before
  committing. Never force-push `main` or bypass hooks.
- Keep generated outputs, logs, caches, local settings and scratch files out of
  Git through `.gitignore`. Remove task-owned temporary files when done.
- Deployments, restarts, migrations on shared databases and production SQL need
  explicit authorization for that operation. A push is not runtime proof:
  report source checks, deployed artifact and live behavior separately.

## Documentation

- `AGENTS.md` is the short index; details live in `docs/agents/*.md` and are read
  only when relevant. Each fact has one owner; other files link to it.
- Update the matching topic file in the same change when commands, structure,
  boundaries or release steps change.
- `README.md` is for humans: what the project is, how to install, run and test it.
