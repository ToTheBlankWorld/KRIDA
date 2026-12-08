# KRIDA — Development Guide

This document describes how to set up, build, test and contribute to KRIDA on the reference development environment.

---

## 1. Reference environment

Verified at Stage 00 on the machine used to establish the repository:

| Component | Version | Notes |
| --- | --- | --- |
| OS | Windows 11 (NT 10.0.26300) | Primary product target |
| `rustc` | 1.100.1 (stable, `x86_64-pc-windows-msvc`) | Pinned by `rust-toolchain.toml` |
| `cargo` | 1.100.1 | |
| `rustfmt` | 1.11.0-stable | |
| `clippy` | 0.1.100 | |
| MSVC linker | Visual Studio 2022 Build Tools, MSVC 14.44 | Required for the MSVC target |
| `git` | 2.56.0.windows.2 | HTTPS remotes only |
| `gh` | 2.103.3 | Authenticated for repository operations |
| Node.js | v26.13.0 | Frontend only (from Stage 07) |
| npm | 11.20.0 | |
| pnpm | 10.33.2 | Frontend package manager |
| PostgreSQL | 16 (via Docker) | See §4 |
| Docker | 29.9.3 (Desktop) | Local PostgreSQL only |

**Minimum supported Rust version (MSRV):** 1.85, which is the floor for edition 2024. CI builds on stable; the MSRV is revisited if a dependency requires a newer compiler.

### 1.1 Known environment quirks

- **PowerShell execution policy blocks `npm.ps1` / `pnpm.ps1`.** Invoke the wrappers through `cmd /c` (for example `cmd /c "pnpm install"`), or use `npm.cmd` / `pnpm.cmd` directly. This is a machine policy, not a project requirement.
- **`cargo` may not be on `PATH` in a shell opened before installation.** Restart the shell, or add `%USERPROFILE%\.cargo\bin` to `PATH`.
- **Git may default to CRLF on Windows.** `.gitattributes` normalises the repository to LF; `core.autocrlf` should be `false`.

---

## 2. First-time setup

```powershell
# 1. Toolchain (installs the pinned channel and components declared in rust-toolchain.toml)
rustup show

# 2. Repository
git clone https://github.com/ToTheBlankWorld/KRIDA.git
cd KRIDA

# 3. Sanity check
cargo build --workspace
cargo test --workspace
```

`rust-toolchain.toml` pins the channel and the components (`rustfmt`, `clippy`). Rustup installs them automatically on first use.

---

## 3. Common commands

| Task | Command |
| --- | --- |
| Build all crates | `cargo build --workspace` |
| Build for release | `cargo build --workspace --release` |
| Run all tests | `cargo test --workspace` |
| Run one crate's tests | `cargo test -p krida-core` |
| Check formatting | `cargo fmt --all -- --check` |
| Apply formatting | `cargo fmt --all` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Generate docs | `cargo doc --workspace --no-deps --document-private-items` |
| Dependency advisories | `cargo audit` |
| Licence and dependency policy | `cargo deny check` |
| Frontend install (from Stage 07) | `cmd /c "pnpm install"` inside `web/` |
| Frontend typecheck | `cmd /c "pnpm typecheck"` |
| Frontend lint | `cmd /c "pnpm lint"` |
| Frontend build | `cmd /c "pnpm build"` |

### 3.1 The pre-commit gate

Run this before every commit; CI enforces the same set:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

For frontend-affecting changes, additionally run the typecheck, lint and production build.

---

## 4. Local PostgreSQL

KRIDA requires PostgreSQL 16. Development uses a container so that the database version, encoding and extensions are identical for every developer and for CI.

```yaml
# deploy/dev/docker-compose.yml (introduced at Stage 04)
services:
  postgres:
    image: postgres:16-alpine
    environment:
      POSTGRES_DB: krida
      POSTGRES_USER: krida
      POSTGRES_PASSWORD: krida_dev_only
    ports:
      - "127.0.0.1:5432:5432"
    volumes:
      - krida_pgdata:/var/lib/postgresql/data
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U krida -d krida"]
      interval: 5s
      timeout: 3s
      retries: 20
```

```powershell
docker compose -f deploy/dev/docker-compose.yml up -d
$env:DATABASE_URL = "postgres://krida:krida_dev_only@127.0.0.1:5432/krida"
```

**Notes.**

- The credentials above are a local development convenience, bound to loopback, and are not a secret. They must never be reused for a deployment.
- If Docker is unavailable, a native PostgreSQL 16 installation works equally well; the connection string is the only difference.
- A leftover PostgreSQL 16 data directory exists on the reference machine without matching binaries. It is **not** used by this project; the container is authoritative.

---

## 5. Configuration

Configuration is layered, later sources winning:

1. Compiled-in defaults
2. Configuration file (`krida.toml`, location depends on component)
3. Environment variables prefixed `KRIDA_`
4. Command-line flags for one-off overrides

```powershell
$env:KRIDA_SERVER__LISTEN_ADDR = "0.0.0.0:8443"
$env:KRIDA_DATABASE__URL = "postgres://krida@127.0.0.1:5432/krida"
$env:RUST_LOG = "krida_server=debug,tower_http=info"
```

**Rules.**

- Secrets are supplied by environment or a permission-restricted file, never committed.
- A malformed configuration fails at startup with a precise message — never a partially configured server.
- `.env` files are ignored by Git. `.env.example` documents the variable names with non-secret placeholders.

---

## 6. Git workflow

### 6.1 Branching

Trunk-based. Stage work lands directly on `main` in a small number of coherent commits; risky or long-running work uses a short-lived branch that is merged back. History stays linear: no merge commits from local branches, no force-push.

### 6.2 Commit messages

Conventional Commits, imperative mood, scoped by component:

```text
<type>(<scope>): <summary>

<body: why, not what — the diff already says what>

<footer: references, breaking changes>
```

| Type | Use |
| --- | --- |
| `feat` | New capability |
| `fix` | Defect repair |
| `perf` | Performance change |
| `refactor` | Behaviour-preserving restructure |
| `test` | Test-only change |
| `docs` | Documentation |
| `build` | Build system, dependencies, CI |
| `chore` | Maintenance that fits nothing else |
| `security` | Security-specific hardening |

Scopes: `core`, `agent`, `server`, `web`, `alerts`, `sessions`, `security`, `docs`, `ci`, `packaging`.

Rejected: `update`, `changes`, `fixes`, `final`, `wip`. A commit message that would not explain itself six months later is not finished.

### 6.3 Before every commit

1. `git status` — confirm exactly the intended files.
2. `git diff` — read the whole diff; no debug output, no commented-out code, no `TODO` without an owner.
3. `git diff --check` — no whitespace errors.
4. Secret scan of the staged diff.
5. The full quality gate (§3.1) passes.

### 6.4 Push discipline

HTTPS remotes only. `git fetch` and compare before pushing. Never force-push, never rewrite shared history, never discard others' work. A failed authentication is reported to the user; credentials are never requested in chat.

---

## 7. Code conventions

### 7.1 Rust

- Edition 2024, stable toolchain, `unsafe` denied at the workspace level. `krida-agent`'s Windows platform module opts in deliberately, with a safety justification on every block.
- Modules stay focused; a file that grows past roughly 600 lines is usually doing too much.
- Errors: `thiserror` for typed library errors, `anyhow` only in binaries and tests. No `unwrap`/`expect` on paths reachable by external input.
- Public items are documented; internal items are documented when the reason is not obvious from the signature.
- Structured logging (`tracing`) with fields, never string concatenation of values.
- Bounded channels and queues. No unbounded buffering of externally driven data.
- Naming: `snake_case` functions, `CamelCase` types, `SCREAMING_SNAKE_CASE` constants, no abbreviations that require a glossary.

### 7.2 TypeScript / React

- `strict: true`; no `any` without an inline justification comment.
- Components are function components with explicit prop types.
- Server state through the query cache; local UI state through React state. No duplicated authority.
- All network responses are parsed through a schema before use.
- Accessible by default: labelled controls, focus management, keyboard operation, visible focus.

### 7.3 SQL

- Every schema change is a migration. No manual table edits.
- Foreign keys and `CHECK` constraints are required, not optional.
- Indexes exist because a query needs them; cite the query in the migration comment.
- Parameterised statements only.

---

## 8. Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `linker 'link.exe' not found` | MSVC build tools missing | Install Visual Studio 2022 Build Tools with the C++ workload |
| `npm.ps1 cannot be loaded` | Execution policy | Use `cmd /c "pnpm …"` |
| `unexpected argument 'clippy' found` from `rustup-init` | Components must be passed as repeated `-c` flags | `rustup component add clippy rustfmt` |
| `cargo` not found after install | `PATH` not refreshed | Restart the shell |
| `connection refused` on 5432 | Database container not running | `docker compose up -d` and wait for healthy |
| Clippy failure only in CI | Different toolchain version | Run `rustup show`; CI and local must match |

---

## 9. Documentation obligations

Every behavioural change updates the document that describes it, in the same commit:

| Change | Document |
| --- | --- |
| Architecture, data model, protocol | `docs/ARCHITECTURE.md` |
| Security control or credential handling | `docs/SECURITY.md` |
| Dependencies, tooling, commands | `docs/DEVELOPMENT.md` |
| Test approach, performance method | `docs/TESTING_STRATEGY.md` |
| Architectural choice with alternatives | `docs/DECISIONS.md` |
| Stage progress, results, limitations | `docs/PROJECT_STATUS.md` |
| Product-level behaviour | `README.md` |
