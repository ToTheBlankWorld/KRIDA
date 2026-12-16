# KRIDA Versioning, Compatibility and Upgrade Policy

This policy applies from **KRIDA v1.0.0** onward. It defines version numbers, compatibility guarantees,
the upgrade order, rollback expectations, and the release process that produces versioned artefacts and
checksums.

---

## 1. Version number

KRIDA uses Semantic Versioning `MAJOR.MINOR.PATCH`.

| Increment | When |
| --- | --- |
| **MAJOR** (`2.0.0`) | Incompatible change: a breaking wire-protocol change, a schema/API change that requires a different upgrade order or loses compatibility with 1.x agents/dashboards, or removal of a deprecated contract after its announced window |
| **MINOR** (`1.1.0`) | Backwards-compatible feature, new endpoint/field/rule type or operational capability; agents and server from the same MAJOR remain interoperable within the supported protocol version |
| **PATCH** (`1.0.1`) | Backwards-compatible fix, documentation correction, dependency/security update, packaging fix without contract change |

Pre-release suffixes (`-rc.1`) may be used for test builds but are not supported releases. A tagged
release `vX.Y.Z` must be built from a clean committed tree; annotated tags are never moved or rewritten
after publication.

### 1.1 Version sources

One release version is carried consistently across:

- `Cargo.toml` `[workspace.package] version` (used by `krida-core`, `krida-server`, `krida-agent`, and
  exposed as `krida_core::meta::VERSION` and `/healthz` `version`);
- `Cargo.lock` krida package entries (updated by Cargo);
- `web/package.json` `version`;
- `scripts/package/build-agent-msi.ps1` default `-Version`;
- `RELEASE-MANIFEST.json`, the release bundle/zip names and `SHA256SUMS.txt` sidecars.

`krida_core::meta::PROTOCOL_VERSION` is separate from the product version. Both server and agent build
their protocol expectations from that single constant. `scripts/release/build-release.ps1` fails if the
version sources disagree, and `verify-release.ps1` checks the manifest against the bundle checksums.

---

## 2. Compatibility model for 1.x

| Component | Compatibility rule |
| --- | --- |
| Agent wire protocol | v1.0.0 uses protocol version 1. The server accepts the protocol window declared in `krida-core::meta` (currently exactly version 1) and refuses a mismatched agent rather than misinterpreting its requests. Protocol 1 is the supported contract for all 1.x releases |
| Agent <-> Server | Within 1.x, a 1.x agent and 1.x server remain interoperable. Security fixes should be deployed on both; an agent update is a separate MSI step and is not automatic |
| Dashboard <-> Server | Served same-origin from the server release; the dashboard and server are always upgraded together. API/WebSocket message types are additive: unknown message types are ignored by clients, new optional fields do not break existing clients |
| PostgreSQL schema | Migrations are applied automatically at server start and are **forward-only** (no down migrations). A newer server may migrate the database beyond what an older server expects; rollback therefore requires restoring the matching pre-upgrade backup, not just swapping binaries |
| Configuration | Existing `server.env` keys and `agent.toml` keys keep their meaning within 1.x; new keys are additive and optional. Re-running `install-server.ps1` rewrites `server.env` from parameters, so keep a copy of custom values |
| Venue PKI | The venue CA and pinned trust model do not change within 1.x; leaf rotation via `rotate-server` keeps the CA fingerprint stable. CA replacement uses the two-step `rotate-ca` / `retire-ca` cross-signed overlap: old-root-pinned agents keep working while the new `venue-ca.pem` is distributed, and agents do not need to re-enrol, though distributing the file and restarting agents remains manual |
| Release artefact layout | `krida-v<version>-windows-x64.zip` with `RELEASE-MANIFEST.json` and `SHA256SUMS.txt` is the release format for 1.x. Content may add files in a minor/patch but the documented layout stays compatible |

### 2.1 Deprecation

- An API, configuration key or operational procedure intended for removal is announced in release notes
  and documentation at least one MINOR release before removal, and removed no earlier than the next
  MAJOR.
- Within 1.x, removing or renaming an existing endpoint, changing required permissions, changing the
  protocol version, or changing a migration in a way that breaks the previous schema requires a MAJOR
  review and a new protocol version - not a silent patch.
- The protocol window constants in `krida-core::meta` are the mechanism for a deliberate protocol break:
  bump `PROTOCOL_VERSION`, adjust `MIN_PROTOCOL_VERSION`/`MAX_PROTOCOL_VERSION`, and publish the
  coordinated upgrade instructions.

---

## 3. Upgrade strategy

### 3.1 Before any upgrade

1. Read the release notes in `docs/releases/` and this policy.
2. Verify the release zip against its `.sha256` sidecar and run `scripts/release/verify-release.ps1`
   against the extracted bundle.
3. Back up the PostgreSQL database (dump + SHA-256 sidecar) and take a separate offline backup of
   `C:\ProgramData\KRIDA-Server\pki` and any custom `server.env`.
4. Record current `/healthz` version, fleet online count and service status. Keep the previous release
   bundle available for rollback.
5. Test the upgrade on a staging/scratch database where practical, especially for MINOR upgrades that
   add migrations.

### 3.2 Upgrade order

1. **Server first** for MINOR/PATCH within protocol 1: run `install-server.ps1` from the new bundle with
   the same parameters. It stops/uninstalls the old service registration, replaces binaries and
   dashboard, reuses the existing PKI (CA fingerprint unchanged), rewrites `server.env`, reaffirms ACLs
   and firewall rules, registers/starts the service, and runs migrations at startup. Existing agents
   continue to authenticate with their credentials and pinned CA; no re-enrolment is needed.
2. **Verify server:** `/healthz` returns the new version and `protocol_version: 1`; service logs clean;
   sign-in works; fleet online; ports verifier passes; one alert/event path exercised.
3. **Agent second:** build/obtain `KridaAgent-<version>-x64.msi`, verify its SHA-256 sidecar, and install
   elevated on PCs (`msiexec /i`). `MajorUpgrade` replaces binary/service while preserving `agent.toml`
   and `credential.bin`. Roll out to one PC, confirm it remains online with the same credential, then
   the rest.

For a future MAJOR/protocol change, the release notes will specify a coordinated order; do not assume
the server-first rule from a protocol bump without reading that release's instructions.

### 3.3 Rollback

Because migrations are forward-only, rollback after a schema change means:

1. Stop the `KRIDAServer` service.
2. Reinstall the previous server release bundle with `install-server.ps1` (or restore previous binaries
   and dashboard by hand only if using documented ACLs).
3. Restore the pre-upgrade database backup using `restore-database.ps1` (stop the service first;
   `-RecreateDatabase` recommended for a clean restore).
4. Start the service and verify `/healthz`, logs, sign-in and fleet.
5. Agent rollback: reinstall the previous verified MSI; `agent.toml` and `credential.bin` are preserved
   unless the credential was revoked or the schema changed incompatibly.

Do not run an older server binary against a database migrated by a newer MINOR/MAJOR without restoring
the matching backup.

---

## 4. Support window and expectations

- Supported releases are the current released version and the immediately preceding MINOR line on a
  best-effort basis; PATCH fixes are delivered for the current MINOR line. Older lines may receive
  security guidance only. This is a one-person/small-team proprietary project; there is no contractual
  SLA unless agreed separately in writing. See [SUPPORT.md](SUPPORT.md).
- v1.0.0 is the first tagged release. Compatibility statements in this document apply to v1.0.0 builds
  and later 1.x releases.
- Known limitations are part of the supported baseline: unsigned packages, untested browsers/assistive
  technology/hardware, native PostgreSQL restore path, and other items in [PROJECT_STATUS.md](PROJECT_STATUS.md).
  Upgrading does not silently remove those limitations unless the release notes say so.

---

## 5. Release process

A release is produced only from a clean committed tree:

1. All quality gates pass: `cargo fmt --all -- --check`, clippy with `-D warnings`, workspace tests with
   integration feature, release build, `cargo deny check`, web typecheck/lint/test/build/bundle budget,
   and the Stage 14 acceptance harness where the change touches the product path. `cargo audit` passes
   with the reviewed `chrono` unmaintained warning and `cargo deny check` passes as documented in
   [SECURITY.md](SECURITY.md); a release note states any advisory change.
2. Update the version in all sources §1.1, update documentation/status/ADRs and release notes, commit.
3. Build inputs from the committed tree: `cargo build --workspace --release` and `pnpm build` in `web/`.
4. Build the release bundle:
   `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release\build-release.ps1`.
   It refuses a dirty tree, validates version/protocol consistency, rejects forbidden files, writes
   `RELEASE-MANIFEST.json` with the commit, produces deterministic zip output, and writes the zip
   SHA-256 sidecar.
5. Verify the bundle directory and zip with `scripts\release\verify-release.ps1`; verify from a fresh
   extraction too. Run the release script test suite (§6) to prove tamper detection and determinism.
6. Record the zip SHA-256 and file sizes in `docs/releases/v<version>.md`.
7. Create an annotated tag `v<version>` on the release commit and push `main` and the tag over HTTPS
   (`git push origin main`, `git push origin v<version>`), confirming local/remote sync. Publish the zip,
   its `.sha256` sidecar and any supporting artefacts (for example an unsigned MSI with sidecar built
   from the same commit) on the release page.
8. Report the release with passed/failed/blocked/not-tested status. Never claim a build from a dirty
   tree or an untagged artefact as the release.

Artefact signing (Authenticode for binaries/MSI, signed release manifests) is **not implemented**; the
integrity boundary is the SHA-256 sidecar and trusted distribution channel. Do not describe unsigned
artefacts as signed.

---

## 6. Release verification tests

`scripts/release/test-release-scripts.ps1` exercises the release tooling:

- valid build from the expected version produces a bundle and zip; `verify-release.ps1` passes;
- building twice produces the same zip SHA-256 (deterministic);
- a second build into a separate output root matches byte-for-byte hash;
- tampering with a listed file, adding an unlisted file, removing a required file, corrupting
  `RELEASE-MANIFEST.json`, planting a forbidden `.key` file or corrupting the zip sidecar makes
  verification fail with a non-zero exit;
- a wrong requested `-Version` makes the build fail before staging;
- PowerShell AST parsing and script syntax checks pass; no credential-shaped strings are introduced.

The test script never modifies `Cargo.toml` or source files; negative build tests use an explicit wrong
version and fail early.

---

## 7. Relationship to tags and artefacts

- Tag format: annotated `vMAJOR.MINOR.PATCH` on the commit that includes the release notes and manifest
  metadata. The tag commit is part of `main`.
- Artefact names: `krida-v<version>-windows-x64.zip`, `krida-v<version>-windows-x64.zip.sha256`, and
  the extracted `krida-v<version>-windows-x64/` directory. Agent MSI: `KridaAgent-<version>-x64.msi`
  with `.sha256` sidecar (built separately with WiX 3.14.1; unsigned).
- `RELEASE-MANIFEST.json` records the exact git commit, source date epoch, protocol version, target and
  whether the tree was dirty (a release build must record `false`).
