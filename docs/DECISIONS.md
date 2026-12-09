
---

## D-014: A single JSON error contract, enforced by a custom extractor

**Status:** Accepted · **Stage:** 04

**Context.** Axum's built-in `Json` extractor answers a malformed body with a plain-text 422 that
names the Rust type it was trying to build (`Failed to deserialize the JSON body into the target
type: RegisterRequest`). That is a different content type and a different shape from every other
failure the API produces, and it discloses internal type names to an unauthenticated caller.

**Decision.** Every handler that reads a body takes `JsonBody<T>` (`src/extract.rs`) instead. It
maps each `JsonRejection` onto the standard `ApiError` envelope with a stable code —
`malformed_payload`, `missing_content_type` or `invalid_request` — and a message that describes
the problem without describing the implementation.

**Consequences.**

- *Positive*: one contract; clients can branch on `code`; no internal type names leave the server.
- *Negative*: one more wrapper to remember when adding a handler. The compiler enforces it as soon
  as the handler signature is written, and the smoke script asserts it.

---

## D-015: Agent credential lookup is indexed, and liveness is written once per accepted request

**Status:** Accepted · **Stage:** 04

**Context.** Two defects were found by load testing rather than by reading the code.

1. `pcs.credential_hash` had no index. Authentication runs on every agent request, so each
   heartbeat performed a sequential scan of the fleet table. The cost grows with the fleet, which
   is the worst possible shape for a query on the hot path.
2. The `AgentAuth` extractor refreshed `last_seen_at` before the handler validated the body. A
   malformed or rejected request therefore counted as proof of life. Disconnected PCs could be
   held online by a client that never sent anything valid, and every rejected request cost a
   database write — the cheapest kind of denial of service.

**Decision.**

- `0002_credential_lookup.sql` adds `pcs_credential_hash_key` (unique, because a digest identifies
  exactly one PC) and a partial index on `last_seen_at` for online rows, which is the only set the
  offline sweep examines.
- The extractor resolves the credential with `find_pc_id_by_credential`, which performs no writes.
  Liveness is written by the handler, after validation, once per accepted request.

**Consequences.**

- *Positive*: authentication is an index lookup; rejected traffic cannot extend liveness; the
  sweep index keeps the offline transition proportional to the fleet, not to history.
- *Negative*: liveness semantics now live in handlers rather than in one place. Each agent handler
  has a test that a rejected request does not refresh `last_seen_at`.

---

## D-016: Integration tests run against real PostgreSQL, one schema per test

**Status:** Accepted · **Stage:** 04

**Context.** SQL is checked at runtime (D-006), so a unit test cannot prove that a statement is
even syntactically valid against the schema, let alone that a constraint or trigger behaves as
designed. Mocks prove only that the mock agrees with itself.

**Decision.** Tests gated behind the `integration` feature connect using
`KRIDA_TEST_DATABASE_URL`, create a schema named after a fresh UUID, run the migrations into it via
`options=-c search_path=...`, and drop the schema on completion. Without the variable the tests
skip rather than fail, so a developer without Docker is not blocked, and CI sets the variable so the
tests always run where it matters.

**Consequences.**

- *Positive*: constraints, triggers and the append-only audit rule are exercised for real; tests
  run in parallel without interfering; nothing is left behind in the database.
- *Negative*: the suite needs a database to be meaningful. Skipping was originally silent, which
  made a run that proved nothing indistinguishable from one that proved everything; each affected
  binary now prints an explicit `skipped: ...` line.

---

## D-017: The login lockout has a growing, capped backoff

**Status:** Accepted · **Stage:** 04

**Context.** The throttle blocked an email for a fixed 15-minute window after five failures. A
fixed window is a fixed budget: an attacker who waits it out gets five more guesses, forever, and
the only cost of a wrong guess is patience. Meanwhile the honest operator who mistyped their
password five times waits the same 15 minutes and then gets five more.

**Decision.** The first lockout is one window. Each further refused attempt past the budget doubles
it — 15, 30, 60 minutes — and it is held at a one-hour cap. The check happens before the password
is verified, so holding a locked account down costs the attacker an attempt rather than extending
their own lock.

**Why a cap, when a cap is what an attacker exploits.** The counter lives in memory and a restart
clears it. That means the cap is not the attacker's limit — restarting the server already is. What
the cap protects is the operator: an uncapped backoff on an in-memory counter can lock a venue
owner out for a day with no recovery the software tells them about. Persisting the counter instead
would make a hostile LAN able to lock the owner out at will, which is a worse failure than a slow
guess rate.

**Consequences.**

- *Positive*: guessing becomes costlier than the value of a guess; the operator's worst case is
  measurable in one hour; unit tests pin the doubling, the cap and the interaction with pruning.
- *Negative*: a second consecutive lockout is long enough to disrupt a legitimate operator who is
  genuinely unsure of their password. This is a deliberate trade and is listed as a limitation.
