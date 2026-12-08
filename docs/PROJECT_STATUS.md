# KRIDA — Project Status

| Field | Value |
| --- | --- |
| As of | 2026-12-08 |
| Current stage | **Stage 00 — complete**, awaiting review and authorisation for Stage 01 |
| Product readiness | Not production-ready. No component is functional yet. |
| Latest commit | `0a254b8` on `main` — verify with `git log -1 --format="%H %s"` |
| Repository | https://github.com/ToTheBlankWorld/KRIDA |

---

## 1. Stage progress

| Stage | Name | Status | Notes |
| --- | --- | --- | --- |
| 00 | Repository and Engineering Foundation | **Complete** | See §3 |
| 01 | Shared Foundation and Domain Contracts | Pending | Next recommended stage |
| 02 | Windows Device Detection Engine | Pending | Highest-risk stage |
| 03 | Windows Client Agent Service | Pending | |
| 04 | Central Server Foundation | Pending | |
| 05 | Secure Agent Transport and Provisioning | Pending | |
| 06 | Alert and Event Engine | Pending | |
| 07 | Owner Dashboard Foundation | Pending | |
| 08 | Fleet and Peripheral Monitoring UI | Pending | |
| 09 | PC Health, History and Audit UI | Pending | |
| 10 | Session Management and Disconnection Policy | Pending | |
| 11 | Security Hardening | Pending | |
| 12 | Performance and Reliability | Pending | |
| 13 | Installer and Deployment | Pending | |
| 14 | End-to-End Demonstration | Pending | |
| 15 | Commercial Readiness | Pending | |

---

## 2. What actually exists today

Only foundational material and a compilable workspace skeleton. There is **no device monitoring, no agent service, no server, no database schema and no dashboard**.

| Area | State |
| --- | --- |
| Git repository | Initialised on `main`, HTTPS remote configured |
| Rust workspace | `krida-core` crate with product metadata and protocol-version constants |
| Toolchain pin | Rust 1.100.1 (edition 2024) in `rust-toolchain.toml` |
| Formatting / lint baseline | rustfmt config, workspace clippy policy, CI enforcement |
| CI | Format, lint, test, release build, secret-pattern scan, `cargo audit`, `cargo deny` |
| Documentation | Architecture, security, roadmap, development, testing strategy, decisions, status, AGENTS.md |
| Dependency auditing | `cargo-audit` and `cargo-deny` configured |

---

## 3. Stage 00 verification results

Executed locally on the reference environment (Windows 11 build 10.0.26300, Rust 1.100.1 stable, `x86_64-pc-windows-msvc`, MSVC 14.44).

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | **Passed** (exit 0) |
| Linting | `cargo clippy --workspace --all-targets -- -D warnings` | **Passed** (exit 0) |
| Tests | `cargo test --workspace` | **Passed** — 4 unit tests + 1 doctest |
| Build (debug) | `cargo build --workspace` | **Passed** |
| Build (release) | `cargo build --workspace --release` | **Passed** |
| Documentation build | `cargo doc --workspace --no-deps` | **Passed** |
| Dependency advisories | `cargo audit` | **Passed** — 0 vulnerabilities |
| Dependency policy | `cargo deny check` | see §3.1 |
| Secret pattern scan | repository scan for private keys and provider tokens | **Passed** — no matches |
| CI workflow | GitHub Actions | **Blocked** — see §3.1 |

### 3.1 Known verification gaps in Stage 00

- **Continuous integration is not running.** The workflow definition is complete and committed locally, but it is not on `main`: the GitHub credential used for the push carries `repo`, `gist`, `read:org` and `delete_repo`, not `workflow`, and GitHub refuses to create a file under `.github/workflows/` without it. Resolve with `gh auth refresh -h github.com -s workflow` and push the pending commit. Until then the quality gate has run only locally — which it has, and it passed.
- **Windows device detection:** not started. No claim is made about Win32 behaviour anywhere in this repository.
- **Frontend:** not started; no `web/` package exists and CI has no frontend job yet.
- **Performance:** not measured — there is no runtime component to measure. No performance figure is reported in this document.

---

## 4. Known limitations

These are true of the current tree and must not be read as defects in a finished product:

1. There is no product functionality yet — only engineering foundations.
2. The agent does not exist, so no Windows-specific claim has been verified.
3. The dashboard does not exist.
4. No database schema has been created.
5. No installer or deployment artefacts exist.
6. End-to-end demonstration has not been attempted.

---

## 5. Outstanding security concerns

Tracked so they are not forgotten; each is scheduled in the roadmap:

| Concern | Status | Stage |
| --- | --- | --- |
| Agent credential design (bearer over TLS) implemented and tested | Not started | 05 |
| Venue CA and certificate pinning | Not started | 05 |
| RBAC enforced server-side with a test matrix | Not started | 04, 11 |
| Append-only audit trail enforced at the database privilege level | Not started | 04 |
| Rate limiting and request-size limits | Not started | 04, 05 |
| Signed update channel for agents | Not started | 13 |
| Full secret-scanning tooling in CI | Partially covered by a pattern scan | 11 |
| Threat-model review of implemented code (current model is design-level) | Design only | 11 |

No security control is claimed as implemented in this stage.

---

## 6. Next recommended task

**Stage 01 — Shared Foundation and Domain Contracts.** Produce `krida-core`: typed identifiers, peripheral and event taxonomies, wire DTOs, the error catalogue and the shared configuration/logging layer, with contract fixtures both binaries will test against.

Rationale: every later stage depends on this contract. Building it first prevents the agent and the server from drifting apart and makes the Stage 02–05 work testable without rework.

---

## 7. How this document is maintained

Updated at the end of every stage, before the stage report is written. A claim appears here only after the corresponding check has actually run. When a claim can no longer be reproduced, it is removed or downgraded rather than left standing.
