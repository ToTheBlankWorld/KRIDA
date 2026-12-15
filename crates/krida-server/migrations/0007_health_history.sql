-- Host health history (stage 09).
--
-- The heartbeat has always carried liveness: uptime, device count, outbox
-- depth. Those answer "is this machine alive now" and are overwritten on every
-- report. "Was this machine paging last Tuesday" needs the samples kept, which
-- is what this table is for.
--
-- One row per sample per PC, keyed by the moment the agent took it rather than
-- the moment the server received it, so a retried heartbeat is a no-op instead
-- of a duplicate point on the chart. `ON CONFLICT (pc_id, sampled_at)` in the
-- insert relies on that key.
CREATE TABLE host_samples (
    pc_id                uuid NOT NULL REFERENCES pcs (id) ON DELETE CASCADE,
    sampled_at           timestamptz NOT NULL,
    received_at          timestamptz NOT NULL DEFAULT now(),
    -- Percent, not a fraction; the agent reports `sysinfo`'s global usage and
    -- the range is enforced here so a broken agent cannot poison a chart.
    cpu_percent          real NOT NULL CHECK (cpu_percent >= 0 AND cpu_percent <= 100),
    memory_used_bytes    bigint NOT NULL CHECK (memory_used_bytes >= 0),
    memory_total_bytes   bigint NOT NULL CHECK (memory_total_bytes >= memory_used_bytes),
    disk_available_bytes bigint NOT NULL CHECK (disk_available_bytes >= 0),
    disk_total_bytes     bigint NOT NULL CHECK (disk_total_bytes >= disk_available_bytes),
    PRIMARY KEY (pc_id, sampled_at)
);

-- Retention purges by age across every PC: "delete samples older than 90 days".
CREATE INDEX host_samples_sampled_idx ON host_samples (sampled_at);

-- The primary key `(pc_id, sampled_at)` already serves the series query, which
-- is the only other access path: one PC, one time range. No second index on the
-- same columns is needed, and the migration that added one would have to name
-- the query it serves (D-045).
