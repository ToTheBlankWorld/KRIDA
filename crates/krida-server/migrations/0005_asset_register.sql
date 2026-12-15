-- The venue's asset register (stage 08).
--
-- `devices` records what an agent *saw*; it is per-PC and disappears with the
-- machine. An asset is what the venue *owns*, and it outlives any one PC: a
-- keyboard registered as "KB-04" is still KB-04 after it is unplugged, moved to
-- another desk, or retired into a drawer. Keeping the two apart is what makes
-- "this keyboard is missing" a statement the product can make at all.
--
-- The link is the serial number. The agent's identity tier for a device with a
-- real serial is `serial:<SERIAL>` (D-021) and the register stores the same
-- normalised form, so a match is a plain text comparison rather than a guess
-- about ports or Windows instance identifiers.
CREATE TABLE assets (
    id          uuid PRIMARY KEY,
    label       text NOT NULL CHECK (char_length(label) BETWEEN 1 AND 80),
    -- The same twelve codes as `DeviceCategory`; the register is a classification
    -- the owner may correct, not one the product locks.
    category    text NOT NULL CHECK (category IN (
                    'mouse', 'keyboard', 'headset', 'controller', 'webcam',
                    'storage', 'printer', 'network_adapter', 'audio', 'hub',
                    'receiver', 'other')),
    serial      text CHECK (serial IS NULL OR char_length(serial) BETWEEN 1 AND 128),
    state       text NOT NULL DEFAULT 'in_stock'
                    CHECK (state IN ('in_stock', 'assigned', 'retired')),
    pc_id       uuid REFERENCES pcs (id) ON DELETE RESTRICT,
    assigned_at timestamptz,
    notes       text CHECK (notes IS NULL OR char_length(notes) <= 500),
    created_by  uuid REFERENCES users (id) ON DELETE SET NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    retired_at  timestamptz,
    -- An assigned asset always names its PC, and any other state never does.
    -- Without this, "assigned to nothing" would be a state the application has
    -- to remember not to write instead of one the database refuses.
    CONSTRAINT assets_assignment_consistent CHECK (
        (state = 'assigned' AND pc_id IS NOT NULL AND assigned_at IS NOT NULL)
        OR (state <> 'assigned' AND pc_id IS NULL)
    )
);

-- One live unit per serial. Retired rows are excluded so a replacement unit that
-- genuinely carries a recycled serial can be registered; two live assets with
-- one serial would make every observation ambiguous.
CREATE UNIQUE INDEX assets_serial_live_key ON assets (lower(serial))
    WHERE serial IS NOT NULL AND state <> 'retired';

-- "What is assigned to this PC": the PC detail panel, and the list filtered by pc_id.
CREATE INDEX assets_pc_idx ON assets (pc_id) WHERE pc_id IS NOT NULL;

-- The inventory list: filter by state, ordered by label.
CREATE INDEX assets_state_label_idx ON assets (state, label);
