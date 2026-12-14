-- The alert engine reads its policy from data rather than from code, so a venue
-- can change how loudly a rule fires without a rebuild (D-035).
CREATE TABLE alert_rules (
    kind              text PRIMARY KEY,
    severity          text NOT NULL CHECK (severity IN ('info', 'warning', 'critical')),
    verification_secs integer NOT NULL DEFAULT 0 CHECK (verification_secs BETWEEN 0 AND 3600),
    cooldown_secs     integer NOT NULL DEFAULT 0 CHECK (cooldown_secs BETWEEN 0 AND 86400),
    enabled           boolean NOT NULL DEFAULT true,
    updated_at        timestamptz NOT NULL DEFAULT now(),
    updated_by        uuid REFERENCES users (id) ON DELETE SET NULL
);

-- Seeded with the severities the engine shipped with, plus a verification window
-- for removals: a cable knocked out for a second must not page the owner, while a
-- device that stays gone is still reported. The window is a detection delay the
-- venue chooses (D-036).
INSERT INTO alert_rules (kind, severity, verification_secs, cooldown_secs) VALUES
    ('peripheral_removed', 'critical', 20, 300),
    ('repeated_removals',  'critical',  0, 600),
    ('unknown_device',     'warning',   0,   0),
    ('pc_offline',         'warning',   0,   0),
    ('peripheral_moved',   'warning',   0, 3600),
    ('tamper_suspected',   'critical',  0,   0);

-- Presence is observed, absence is observed later. `absent_since` records when
-- the server first saw the device missing. The sweeper raises the removal alert
-- once the rule's verification window has passed, and a reconnect clears the
-- column before that happens (D-036).
ALTER TABLE devices ADD COLUMN absent_since timestamptz;
CREATE INDEX devices_absent_idx ON devices (absent_since) WHERE absent_since IS NOT NULL;

-- The event that justified the alert, so the chain alert -> event -> payload is
-- reconstructable without guessing from timestamps.
ALTER TABLE alerts ADD COLUMN event_id uuid REFERENCES device_events (id) ON DELETE SET NULL;
CREATE INDEX alerts_device_idx ON alerts (device_id, created_at DESC);

-- Every state change with its actor and reason. The alerts row keeps the current
-- state; this table keeps the history that explains it, including the automatic
-- transitions the engine makes (actor 'system').
CREATE TABLE alert_transitions (
    id            uuid PRIMARY KEY,
    alert_id      uuid NOT NULL REFERENCES alerts (id) ON DELETE CASCADE,
    from_state    text NOT NULL CHECK (from_state IN ('open', 'acknowledged', 'resolved')),
    to_state      text NOT NULL CHECK (to_state IN ('open', 'acknowledged', 'resolved')),
    actor_kind    text NOT NULL CHECK (actor_kind IN ('user', 'agent', 'system')),
    actor_user_id uuid REFERENCES users (id) ON DELETE SET NULL,
    reason        text NOT NULL CHECK (length(btrim(reason)) BETWEEN 3 AND 500),
    created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX alert_transitions_alert_idx ON alert_transitions (alert_id, created_at ASC);

-- Event history pages by (occurred_at, id) so a cursor never repeats or skips a
-- row when several events share a timestamp. The existing single-column indexes
-- cannot serve the tiebreak.
CREATE INDEX device_events_cursor_idx ON device_events (occurred_at DESC, id DESC);
CREATE INDEX device_events_pc_cursor_idx ON device_events (pc_id, occurred_at DESC, id DESC);
