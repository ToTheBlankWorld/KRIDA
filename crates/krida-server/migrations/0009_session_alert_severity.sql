-- Session-scoped alert severity (post-1.0.0).
--
-- A rule now has two severities: `severity` applies when its PC has no live
-- customer session, and `session_severity` applies while a customer is sitting
-- at that PC. The alert engine already records the session on the alert, so a
-- removal during a rental can page the owner as critical while the same
-- removal on an idle machine stays a warning without a second rule row.
--
-- Untouched seeded rows adopt the new built-in defaults (D-077). Rows an
-- operator has already changed through the API keep their calibrated severity
-- in both contexts; only the new in-session value is initialised from it.
ALTER TABLE alert_rules ADD COLUMN session_severity text;

-- The predicate also checks the old seeded severity, so a row whose updating
-- operator was later deleted (`updated_by` reset to NULL by the foreign key)
-- cannot have a custom severity overwritten.
UPDATE alert_rules
SET severity = CASE kind
        WHEN 'peripheral_removed' THEN 'warning'
        WHEN 'repeated_removals'  THEN 'warning'
        WHEN 'unknown_device'     THEN 'warning'
        WHEN 'pc_offline'         THEN 'warning'
        WHEN 'peripheral_moved'   THEN 'warning'
        ELSE severity
    END,
    session_severity = CASE kind
        WHEN 'peripheral_removed' THEN 'critical'
        WHEN 'repeated_removals'  THEN 'critical'
        WHEN 'unknown_device'     THEN 'critical'
        WHEN 'pc_offline'         THEN 'critical'
        WHEN 'peripheral_moved'   THEN 'critical'
        ELSE severity
    END
WHERE updated_by IS NULL
  AND severity = CASE kind
        WHEN 'peripheral_removed' THEN 'critical'
        WHEN 'repeated_removals'  THEN 'critical'
        WHEN 'unknown_device'     THEN 'warning'
        WHEN 'pc_offline'         THEN 'warning'
        WHEN 'peripheral_moved'   THEN 'warning'
        WHEN 'tamper_suspected'   THEN 'critical'
        WHEN 'session_interrupted' THEN 'warning'
        WHEN 'session_disconnected' THEN 'critical'
        WHEN 'session_equipment_missing' THEN 'warning'
        ELSE NULL
    END;

UPDATE alert_rules
SET session_severity = severity
WHERE session_severity IS NULL;

ALTER TABLE alert_rules ALTER COLUMN session_severity SET NOT NULL;
ALTER TABLE alert_rules ADD CONSTRAINT alert_rules_session_severity_check
    CHECK (session_severity IN ('info', 'warning', 'critical'));
