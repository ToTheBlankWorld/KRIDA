-- A PC's credential can be revoked by an operator, and an agent can replace its
-- own credential. Both are recorded so the fleet view can tell "never enrolled
-- again" apart from "revoked on purpose".
--
-- The credential lookup filters on `revoked_at IS NULL`; the column exists so
-- that revocation is a fact in the record rather than an inference from a
-- credential that no longer matches. `credential_rotated_at` is evidence for
-- the operator, not an input to any decision.
--
-- No index is added: `pcs_credential_hash_key` (migration 0002) already covers
-- the `credential_hash = $1` lookup, and a revocation changes the stored hash,
-- so the revoked row simply stops matching.
ALTER TABLE pcs ADD COLUMN revoked_at timestamptz;
ALTER TABLE pcs ADD COLUMN credential_rotated_at timestamptz;
