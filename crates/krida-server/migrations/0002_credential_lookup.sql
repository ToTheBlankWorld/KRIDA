-- Every agent request resolves its bearer credential to a PC by digest.
-- Without this index that lookup is a sequential scan, which turns each
-- heartbeat into a table scan and serialises the agent fleet behind it.
CREATE UNIQUE INDEX pcs_credential_hash_key ON pcs (credential_hash);

-- The sweep that flips silent PCs to offline only ever looks at online rows.
CREATE INDEX pcs_online_last_seen_idx ON pcs (last_seen_at) WHERE status = 'online';
