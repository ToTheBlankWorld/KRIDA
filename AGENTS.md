# AGENTS.md — KRIDA Engineering Contract

This file is binding for every human or AI agent that works in this repository. It states how KRIDA is built, what is forbidden, and how to prove that work is actually complete. When this file and convenience disagree, this file wins.

---

## 1. What KRIDA is

KRIDA is a LAN-first monitoring and asset-protection platform for gaming centres. A Windows agent runs on every gaming PC, an Axum server aggregates events into alerts, and a React dashboard shows the venue owner what is happening.

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) before changing anything structural.

---

## 2. Start-of-session protocol

Never trust that a previous session finished what a plan says. Verify it.

1. `git status`, `git log --oneline -20`, `git remote -v` — confirm branch, remote and working tree.
2. Read `docs/PROJECT_STATUS.md` — the authoritative record of what is done, what is blocked and what is next.
3. Read the current stage in `docs/PROJECT_ROADMAP.md`.
4. Read `docs/ARCHITECTURE.md` and `docs/SECURITY.md` sections relevant to the stage.
5. Run the quality gate on a clean tree **before** changing code, so you know whether any failure is yours.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

6. If reality differs from the documentation, fix the documentation first and say so.

---

## 3. Non-negotiable rules

1. **Never fabricate a result.** If a test did not run, it is `not tested`. If hardware was unavailable, the claim is `blocked`. A metric is reported only with its hardware, build profile and method.
2. **One stage at a time.** Complete, verify, document, commit, push, report, stop. Do not begin the next stage without authorisation.
3. **Security is not deferred.** Every stage carries its security work; there is no "hardening later" bucket for a control that the stage's feature depends on.
4. **No hidden capability.** No keylogging, screen capture, clipboard capture, stealth installation, credential harvesting, or remote shell. Adding any of these is a product violation, not a feature request.
5. **No client-side authorisation.** The server decides. The UI may hide what a user cannot do; it may never be the reason they cannot do it.
6. **No secrets in the repository.** Not in source, tests, fixtures, logs, commit messages or example files. `.env.example` contains placeholders only.
7. **Never force-push, never rewrite shared history, never delete someone else's work.** HTTPS remotes only.
8. **Do not weaken a test to make the build green.** Fix the cause or record the failure honestly.

---

## 4. Stage workflow

Each stage executes the same twelve steps. They are not optional and not reordered.

| Step | Action | Output |
| --- | --- | --- |
| 1 | **Analyse** requirements, dependencies, security implications, regressions; define measurable acceptance criteria | Analysis notes |
| 2 | **Implement** only this stage's scope, following the architecture | Code |
| 3 | **Functional test** normal, invalid, boundary, failure and recovery cases | Test results |
| 4 | **Security test** the stage's attack surface | Test results |
| 5 | **Performance test** where relevant, or state why not | Measurements |
| 6 | **Regression test** the full suite | Test results |
| 7 | **Quality gate** fmt, clippy, test, build, audit, frontend checks | Clean run |
| 8 | **Fix failures** and re-run everything affected | Green suite |
| 9 | **Document** code, architecture, status, limitations | Updated docs |
| 10 | **Commit** after review of `git status`, `git diff`, `git diff --check` | Commit |
| 11 | **Push** to `main` over HTTPS, verifying synchronisation | Push confirmation |
| 12 | **Report** with passed/failed/blocked/not-tested breakdown | Stage report |

A stage that cannot be fully verified is reported as partially complete. It is never marked done and the next stage does not start.

---

## 5. Repository map

```text
crates/krida-core/     Domain model, protocol contracts, errors. No I/O, no async, no platform code.
crates/krida-agent/    Windows service. Native device monitoring, outbox, transport.
crates/krida-server/   Axum server. API, persistence, alert engine, RBAC, audit.
crates/krida-cli/      Operator CLI: bootstrap, provisioning, diagnostics.
web/                   React + TypeScript dashboard.
docs/                  Architecture, security, roadmap, decisions, testing, status.
deploy/                Packaging and deployment assets.
scripts/               Developer and release automation.
```

**Layer rules**

- `krida-core` must not depend on any other KRIDA crate and must not pull in `tokio`, `sqlx`, `windows` or filesystem access.
- Handlers translate HTTP only; services hold policy; repositories hold SQL. A business rule in a handler or SQL in a handler is a defect.
- Platform-specific code lives behind a trait so the rest of the agent compiles and tests without Windows.

---

## 6. Coding standards

### Rust

- Edition 2024, stable toolchain pinned in `rust-toolchain.toml`.
- `unsafe` is denied at workspace level. Only `krida-agent`'s Windows platform module and `crates/krida-server/src/service_host.rs` (the `windows-service` macro entry point, D-058) may opt in, and every block carries a `// SAFETY:` justification explaining the invariant being upheld (the macro's generated entry point is documented in its module header).
- `thiserror` for typed errors in libraries; `anyhow` only in binaries and tests.
- No `unwrap`/`expect`/`panic!` on paths reachable by external input. Return a typed error.
- `tracing` with structured fields — never string-interpolated values in log messages.
- Bounded channels and queues everywhere. An unbounded queue driven by a remote peer is a denial-of-service waiting to happen.
- Modules stay focused; split before a file becomes hard to review.
- Public API is documented; the *why* is documented wherever the signature does not explain it.

### TypeScript / React

- `strict: true`. No `any` without an inline justification.
- Server state through the query cache; no duplicated business logic on the client.
- All API responses validated against a schema before use.
- Accessible by construction: labels, focus order, keyboard operation, visible focus.
- Never `dangerouslySetInnerHTML`.

### SQL

- Every change is a migration. No manual schema edits.
- Foreign keys and `CHECK` constraints are mandatory.
- Parameterised statements only.
- An index exists because a query needs it, and the migration says which query.

---

## 7. Verification rules

A claim of "working" requires:

1. A test that exercises it, or a recorded manual procedure with evidence.
2. The test passing in the current tree.
3. The result present in the stage report.

Windows-specific behaviour is verified **on Windows**. Compiling on Linux is not evidence about Win32 behaviour. A mock device source proves the pipeline, never the driver-facing behaviour.

---

## 8. Git rules

- Conventional Commits: `type(scope): summary`, imperative mood, body explaining *why*.
- Types: `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `build`, `chore`, `security`.
- Before committing: review `git status`, read the entire `git diff`, run `git diff --check`, scan for secrets.
- Never commit: credentials, `.env` files, build artefacts, local databases, editor state, large binaries.
- Before pushing: `git fetch`, confirm the remote has not advanced; reconcile without force.
- Push is not claimed until Git confirms it, and local/remote synchronisation is verified.

---

## 9. Documentation obligations

| If you change… | Update… |
| --- | --- |
| Architecture, data model, protocol | `docs/ARCHITECTURE.md` |
| A security control | `docs/SECURITY.md` |
| Tools, commands, setup | `docs/DEVELOPMENT.md` |
| Test or performance method | `docs/TESTING_STRATEGY.md` |
| A decision with alternatives | `docs/DECISIONS.md` (new ADR) |
| Stage progress or results | `docs/PROJECT_STATUS.md` |
| User-visible behaviour | `README.md` |

---

## 10. Environment notes

- Windows 11, PowerShell 5.1 default. `npm.ps1`/`pnpm.ps1` are blocked by execution policy — use `cmd /c "pnpm …"`.
- `cargo` lives at `%USERPROFILE%\.cargo\bin`; a shell opened before installation will not see it.
- PostgreSQL runs in Docker on `127.0.0.1:5432` for development (`deploy/dev/docker-compose.yml`, from Stage 04).
- Developer credentials in `docker-compose.yml` are loopback-only local conveniences and must never be reused in a deployment.

---

## 11. Reporting format

Every stage ends with a completion report containing: stage number and name; objectives completed; features implemented; files and modules; architecture changes; functional, security, performance and regression results; known limitations; commit hash; push status; remaining work; next-stage recommendation.

Every test line carries an explicit status: **Passed**, **Failed**, **Blocked**, **Not tested**, **Partially implemented**. There is no sixth status and no implicit one.

---

## 12. Current state

See [docs/PROJECT_STATUS.md](docs/PROJECT_STATUS.md). Do not infer completion from this file — it describes rules, not progress.
