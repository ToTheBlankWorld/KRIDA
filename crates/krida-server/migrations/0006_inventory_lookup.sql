-- The serial lookup the inventory list depends on (stage 08).
--
-- Every row of the inventory page asks "which PC currently reports this
-- serial?". `devices` holds the answer per PC, and the register matches it with
-- `lower(d.stable_key) = 'serial:' || lower(a.serial)` — an equality on two
-- expressions, which no existing index can serve. The plan measured on the
-- 100-PC fixture was a sequential scan of `devices` once per registered asset,
-- so the page cost grew as assets x devices.
--
-- Partial on `present` because the lookup only ever wants devices an agent can
-- see right now; absent rows stay in the table for history and would only make
-- the index larger.
CREATE INDEX devices_stable_key_lower_idx ON devices (lower(stable_key))
    WHERE present;
