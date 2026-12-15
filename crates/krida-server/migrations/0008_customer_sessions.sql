-- Customer sessions and the disconnection policy (stage 10).
--
-- The `sessions` table from migration 0001 is the dashboard's login session: an
-- operator's browser. This table is the venue's rental: a customer sitting at a
-- named PC between two moments. They share a word and nothing else, which is why
-- this one is called `customer_sessions` throughout.
--
-- A customer is a label, not an account. The product deliberately has no
-- customer identity, no customer credential and no customer-facing interface:
-- there is nothing a customer could sign into and therefore no way for one to
-- end or extend their own session (D-050).
CREATE TABLE customer_sessions (
    id             uuid PRIMARY KEY,
    pc_id          uuid NOT NULL REFERENCES pcs (id) ON DELETE CASCADE,
    -- What the front desk typed. Bounded here as well as in the handler so a
    -- direct insert cannot put a paragraph in a table cell.
    customer       text NOT NULL CHECK (char_length(btrim(customer)) BETWEEN 1 AND 80),
    started_at     timestamptz NOT NULL DEFAULT now(),
    planned_end_at timestamptz,
    ended_at       timestamptz,
    end_reason     text CHECK (end_reason IN ('customer_left', 'operator_ended', 'pc_offline')),
    end_note       text CHECK (end_note IS NULL OR char_length(end_note) <= 500),
    -- The disconnection policy's two decisions, recorded on the session rather
    -- than re-derived, so the alert and the session cannot disagree about
    -- whether a warning was already given.
    warned_at      timestamptz,
    escalated_at   timestamptz,
    created_by     uuid REFERENCES users (id) ON DELETE SET NULL,
    ended_by       uuid REFERENCES users (id) ON DELETE SET NULL,
    -- An ended session always has a reason and a running one never does.
    CONSTRAINT customer_sessions_end_consistent CHECK (
        (ended_at IS NULL AND end_reason IS NULL)
        OR (ended_at IS NOT NULL AND end_reason IS NOT NULL)
    ),
    CONSTRAINT customer_sessions_planned_after_start CHECK (
        planned_end_at IS NULL OR planned_end_at > started_at
    )
);

-- One live session per PC. This is the conflict rule ("cannot start two
-- sessions on one PC") enforced by the database instead of a check-then-insert
-- the application could lose a race with.
CREATE UNIQUE INDEX customer_sessions_active_pc_key
    ON customer_sessions (pc_id) WHERE ended_at IS NULL;

-- History pages newest first; the tiebreak keeps paging stable when two
-- sessions start inside the same second.
CREATE INDEX customer_sessions_started_idx ON customer_sessions (started_at DESC, id DESC);

-- "What has happened on this PC": the session panel on PC detail.
CREATE INDEX customer_sessions_pc_idx ON customer_sessions (pc_id, started_at DESC);

-- What the register expected at each boundary of a session.
--
-- `label` is copied rather than joined so the row still reads correctly after
-- the asset is renamed or retired: this is evidence of what was checked, not a
-- live view of the register.
CREATE TABLE session_equipment (
    session_id uuid NOT NULL REFERENCES customer_sessions (id) ON DELETE CASCADE,
    asset_id   uuid NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    label      text NOT NULL,
    state      text NOT NULL CHECK (state IN ('verified', 'missing', 'unverified')),
    checked_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (session_id, asset_id)
);

-- The venue's own settings, one row.
--
-- A boolean primary key with a CHECK pins "there is exactly one row", so a
-- second insert is refused instead of silently creating a second policy.
CREATE TABLE venue_settings (
    id                   boolean PRIMARY KEY DEFAULT true CHECK (id),
    policy_enabled       boolean NOT NULL DEFAULT false,
    policy_warning_secs  integer NOT NULL DEFAULT 120
                             CHECK (policy_warning_secs BETWEEN 30 AND 3600),
    policy_grace_secs    integer NOT NULL DEFAULT 300
                             CHECK (policy_grace_secs BETWEEN 30 AND 3600),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    updated_by           uuid REFERENCES users (id) ON DELETE SET NULL
);

-- Disabled by default: a venue that never opens settings sees exactly the
-- behaviour it had before this migration (D-010).
INSERT INTO venue_settings (id) VALUES (true);

-- The session an alert happened during, so "this machine was rented by Alex
-- when the mouse went missing" survives in the alert rather than having to be
-- reconstructed from timestamps.
ALTER TABLE alerts ADD COLUMN session_id uuid
    REFERENCES customer_sessions (id) ON DELETE SET NULL;

-- The session detail screen lists the alerts raised during that session.
CREATE INDEX alerts_session_idx ON alerts (session_id) WHERE session_id IS NOT NULL;

-- The two rules the disconnection policy raises, plus the equipment check. All
-- three have a zero verification window: the policy's own thresholds are the
-- delay, and the equipment check happens at a boundary the operator caused
-- rather than on an event that needs to settle.
INSERT INTO alert_rules (kind, severity, verification_secs, cooldown_secs) VALUES
    ('session_interrupted',       'warning',  0, 0),
    ('session_disconnected',      'critical', 0, 0),
    ('session_equipment_missing', 'warning',  0, 0);
