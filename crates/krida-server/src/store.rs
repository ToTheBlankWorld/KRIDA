//! Persistence layer.
//!
//! Every SQL statement in KRIDA lives here. Handlers translate HTTP; services
//! hold policy; this module owns the schema's semantics. Keeping the split rigid
//! means a query can be changed in one place and audited in one place.
//!
//! Statements are parameterised, runtime-checked and exercised against a real
//! PostgreSQL in the integration suite. Compile-time SQL checking was rejected
//! because it verifies against a cached schema snapshot rather than the database
//! the query will actually run on.
//!
//! A few statements assemble their text from fragments (select lists, shared
//! predicates and an `ORDER BY` tail chosen by a closed enum). Every such
//! fragment is a `&'static str` that never carries caller text, and every caller
//! value is a bind parameter. Those assembled statements are wrapped in
//! [`sqlx::AssertSqlSafe`] at each call site; the assertion is the audit that
//! replaced sqlx 0.9's compile-time refusal of dynamic SQL strings.

use krida_core::alert::AlertState;
use krida_core::device::{DeviceSnapshot, IdentityTier};
use krida_core::event::DeviceEvent;
use krida_core::ids::{
    AlertId, AssetId, CustomerSessionId, DeviceId, EventId, PcId, SessionId, UserId,
};
use krida_core::protocol::HealthSample;
use krida_core::rbac::Role;
use krida_core::session::DisconnectionPolicy;
use sqlx::PgPool;
use sqlx::Row;
use sqlx::postgres::PgRow;
use std::collections::{BTreeMap, HashMap, HashSet};
use time::OffsetDateTime;
use uuid::Uuid;

/// A dashboard operator as stored.
#[derive(Debug, Clone)]
pub struct UserRecord {
    /// Identifier.
    pub id: UserId,
    /// Email address.
    pub email: String,
    /// Display name.
    pub display_name: String,
    /// Argon2id hash.
    pub password_hash: String,
    /// Role code.
    pub role: Role,
    /// Whether the account may authenticate.
    pub is_active: bool,
}

/// A resolved session, joined with its operator.
#[derive(Debug, Clone)]
pub struct SessionRecord {
    /// Session identifier.
    pub session_id: SessionId,
    /// Operator identifier.
    pub user_id: UserId,
    /// Operator email.
    pub email: String,
    /// Operator display name.
    pub display_name: String,
    /// Operator role.
    pub role: Role,
    /// Whether the operator account is active.
    pub is_active: bool,
}

/// A monitored PC.
#[derive(Debug, Clone)]
pub struct PcRecord {
    /// Identifier.
    pub id: PcId,
    /// Machine name.
    pub name: String,
    /// Operating system description.
    pub os_version: String,
    /// Last reported agent build.
    pub agent_version: Option<String>,
    /// Operator-assigned location label.
    pub location: Option<String>,
    /// `online` or `offline`.
    pub status: String,
    /// Last successful heartbeat.
    pub last_seen_at: Option<OffsetDateTime>,
    /// When the agent enrolled.
    pub enrolled_at: OffsetDateTime,
    /// When an operator revoked this PC's credential, if they did.
    ///
    /// A revoked PC keeps its history and devices; it simply cannot authenticate
    /// as an agent again until an operator enrols it afresh.
    pub revoked_at: Option<OffsetDateTime>,
}

/// A peripheral recorded against a PC.
#[derive(Debug, Clone)]
pub struct DeviceRecord {
    /// Identifier.
    pub id: DeviceId,
    /// Stable identity key.
    pub stable_key: String,
    /// Evidence tier code.
    pub tier: String,
    /// Category code.
    pub category: String,
    /// Display name.
    pub name: String,
    /// Vendor identifier.
    pub vendor_id: i32,
    /// Product identifier.
    pub product_id: i32,
    /// Port description.
    pub port: Option<String>,
    /// Whether the device is currently attached.
    pub present: bool,
    /// First observation.
    pub first_seen: OffsetDateTime,
    /// Most recent observation.
    pub last_seen: OffsetDateTime,
}

/// A raised alert joined with PC context.
#[derive(Debug, Clone)]
pub struct AlertRecord {
    /// Identifier.
    pub id: AlertId,
    /// The PC concerned.
    pub pc_id: PcId,
    /// The PC's name.
    pub pc_name: String,
    /// The device concerned, if any.
    pub device_id: Option<DeviceId>,
    /// Alert kind code.
    pub kind: String,
    /// Severity code.
    pub severity: String,
    /// State code.
    pub state: String,
    /// Explanation.
    pub detail: String,
    /// The event that justified the alert, when one exists.
    pub event_id: Option<EventId>,
    /// When raised.
    pub created_at: OffsetDateTime,
    /// When last changed.
    pub updated_at: OffsetDateTime,
}

/// An audit entry.
#[derive(Debug, Clone)]
pub struct AuditRecord {
    /// Identifier.
    pub id: Uuid,
    /// `user`, `agent` or `system`.
    pub actor_kind: String,
    /// Acting operator's email, when the actor was a user.
    pub actor_email: Option<String>,
    /// Action code.
    pub action: String,
    /// Target object type.
    pub target_type: Option<String>,
    /// Target object identifier.
    pub target_id: Option<String>,
    /// Structured detail.
    pub metadata: serde_json::Value,
    /// When it happened.
    pub created_at: OffsetDateTime,
}

/// Maps a stored role code to a [`Role`].
///
/// Unknown codes resolve to [`Role::Viewer`], the least privileged role: a
/// corrupt row must not become an escalation.
fn role_from_code(code: &str) -> Role {
    match code {
        "owner" => Role::Owner,
        "manager" => Role::Manager,
        "technician" => Role::Technician,
        _ => Role::Viewer,
    }
}

/// Maps a stored tier code to an [`IdentityTier`].
fn tier_from_code(code: &str) -> IdentityTier {
    match code {
        "serial" => IdentityTier::Serial,
        "topology" => IdentityTier::Topology,
        "instance_id" => IdentityTier::InstanceId,
        _ => IdentityTier::Hardware,
    }
}

/// Inserts an operator.
///
/// # Errors
///
/// Fails when the email already exists (unique index) or the database is
/// unreachable.
pub async fn create_user(
    pool: &PgPool,
    email: &str,
    display_name: &str,
    password_hash: &str,
    role: Role,
) -> anyhow::Result<UserId> {
    let id = UserId::new();
    sqlx::query(
        "INSERT INTO users (id, email, display_name, password_hash, role) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id.as_uuid())
    .bind(email.trim().to_lowercase())
    .bind(display_name)
    .bind(password_hash)
    .bind(role.code())
    .execute(pool)
    .await?;
    Ok(id)
}

/// Looks an operator up by email, case-insensitively.
pub async fn find_user_by_email(pool: &PgPool, email: &str) -> anyhow::Result<Option<UserRecord>> {
    let row = sqlx::query(
        "SELECT id, email, display_name, password_hash, role, is_active \
         FROM users WHERE lower(email) = lower($1)",
    )
    .bind(email.trim())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| UserRecord {
        id: UserId::from_uuid(row.get("id")),
        email: row.get("email"),
        display_name: row.get("display_name"),
        password_hash: row.get("password_hash"),
        role: role_from_code(row.get::<String, _>("role").as_str()),
        is_active: row.get("is_active"),
    }))
}

/// Counts operators, used to decide whether bootstrap is still possible.
pub async fn count_users(pool: &PgPool) -> anyhow::Result<i64> {
    let row = sqlx::query("SELECT count(*) AS n FROM users")
        .fetch_one(pool)
        .await?;
    Ok(row.get::<i64, _>("n"))
}

/// Records a successful login time.
pub async fn record_login(pool: &PgPool, user_id: UserId) -> anyhow::Result<()> {
    sqlx::query("UPDATE users SET last_login_at = now() WHERE id = $1")
        .bind(user_id.as_uuid())
        .execute(pool)
        .await?;
    Ok(())
}

/// Creates a dashboard session.
pub async fn create_session(
    pool: &PgPool,
    user_id: UserId,
    token_hash: &[u8],
    expires_at: OffsetDateTime,
    ip: Option<&str>,
    user_agent: Option<&str>,
) -> anyhow::Result<SessionId> {
    let id = SessionId::new();
    sqlx::query(
        "INSERT INTO sessions (id, user_id, token_hash, expires_at, ip, user_agent) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id.as_uuid())
    .bind(user_id.as_uuid())
    .bind(token_hash)
    .bind(expires_at)
    .bind(ip)
    .bind(user_agent)
    .execute(pool)
    .await?;
    Ok(id)
}

/// Resolves a session token digest to its operator.
///
/// Expired sessions are excluded here rather than only by the reaper, so a
/// session cannot outlive its expiry by even one request.
pub async fn find_session(
    pool: &PgPool,
    token_hash: &[u8],
) -> anyhow::Result<Option<SessionRecord>> {
    let row = sqlx::query(
        "SELECT s.id AS session_id, u.id AS user_id, u.email, u.display_name, u.role, u.is_active \
         FROM sessions s JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = $1 AND s.expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|row| SessionRecord {
        session_id: SessionId::from_uuid(row.get("session_id")),
        user_id: UserId::from_uuid(row.get("user_id")),
        email: row.get("email"),
        display_name: row.get("display_name"),
        role: role_from_code(row.get::<String, _>("role").as_str()),
        is_active: row.get("is_active"),
    }))
}

/// Deletes one session.
pub async fn delete_session(pool: &PgPool, session_id: SessionId) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM sessions WHERE id = $1")
        .bind(session_id.as_uuid())
        .execute(pool)
        .await?;
    Ok(())
}

/// Deletes every session belonging to an operator.
pub async fn delete_sessions_for_user(pool: &PgPool, user_id: UserId) -> anyhow::Result<u64> {
    let result = sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user_id.as_uuid())
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

/// Removes expired sessions and returns how many were deleted.
pub async fn purge_expired_sessions(pool: &PgPool) -> anyhow::Result<u64> {
    let result = sqlx::query("DELETE FROM sessions WHERE expires_at <= now()")
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

/// Registers a PC during enrolment.
pub async fn insert_pc(
    pool: &PgPool,
    id: PcId,
    name: &str,
    os_version: &str,
    agent_version: &str,
    credential_hash: &[u8],
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO pcs (id, name, os_version, agent_version, credential_hash, status, last_seen_at) \
         VALUES ($1, $2, $3, $4, $5, 'online', now())",
    )
    .bind(id.as_uuid())
    .bind(name)
    .bind(os_version)
    .bind(agent_version)
    .bind(credential_hash)
    .execute(pool)
    .await?;
    Ok(())
}

/// An authenticated agent credential and when it was issued.
#[derive(Clone, Copy, Debug)]
pub struct AgentCredentialRecord {
    /// The PC this credential belongs to.
    pub pc_id: PcId,
    /// When the current credential was issued: the last rotation, or the
    /// original enrolment when the credential has never been rotated.
    pub issued_at: OffsetDateTime,
}

/// Resolves an agent credential digest to its PC and credential age basis.
///
/// The query performs no writes: extraction runs before the handler validates
/// its body, so a request that is about to be rejected must not extend the
/// PC's online window (D-015). `COALESCE` is deliberate: a credential that has
/// never been rotated was issued at enrolment, and one that has been rotated
/// was issued at the rotation. Both columns are server timestamps, never
/// agent-supplied, and a revoked PC is excluded before expiry is considered.
pub async fn find_agent_credential(
    pool: &PgPool,
    digest: &[u8],
) -> anyhow::Result<Option<AgentCredentialRecord>> {
    let row = sqlx::query(
        "SELECT id, COALESCE(credential_rotated_at, enrolled_at) AS credential_issued_at \
         FROM pcs WHERE credential_hash = $1 AND revoked_at IS NULL",
    )
    .bind(digest)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| AgentCredentialRecord {
        pc_id: PcId::from_uuid(row.get("id")),
        issued_at: row.get("credential_issued_at"),
    }))
}

/// Replaces a PC's credential digest.
///
/// The old credential stops working in the same statement that installs the new
/// one, so there is no window in which both are valid. A revoked PC is not
/// rotated: `false` means the caller authenticated with a credential that has
/// since been revoked, and the answer is `401`, not a new secret.
pub async fn rotate_credential(
    pool: &PgPool,
    id: PcId,
    credential_hash: &[u8],
) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "UPDATE pcs SET credential_hash = $2, credential_rotated_at = now() \
         WHERE id = $1 AND revoked_at IS NULL",
    )
    .bind(id.as_uuid())
    .bind(credential_hash)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Revokes a PC's credential and marks the PC offline.
///
/// The stored digest is replaced with one derived from a secret nobody holds,
/// so the old credential cannot match even if a future query forgets the
/// `revoked_at` filter. Revocation is therefore two independent facts, and
/// neither one alone is a bypass.
pub async fn revoke_pc(pool: &PgPool, id: PcId, replacement_hash: &[u8]) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "UPDATE pcs SET revoked_at = now(), status = 'offline', credential_hash = $2 \
         WHERE id = $1 AND revoked_at IS NULL",
    )
    .bind(id.as_uuid())
    .bind(replacement_hash)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Lists the fleet, most recently seen first.
pub async fn list_pcs(pool: &PgPool) -> anyhow::Result<Vec<PcRecord>> {
    let rows = sqlx::query(
        "SELECT id, name, os_version, agent_version, location, status, last_seen_at, enrolled_at, \
                revoked_at \
         FROM pcs ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(pc_from_row).collect())
}

/// Fetches one PC.
pub async fn get_pc(pool: &PgPool, id: PcId) -> anyhow::Result<Option<PcRecord>> {
    let row = sqlx::query(
        "SELECT id, name, os_version, agent_version, location, status, last_seen_at, enrolled_at, \
                revoked_at \
         FROM pcs WHERE id = $1",
    )
    .bind(id.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(pc_from_row))
}

fn pc_from_row(row: PgRow) -> PcRecord {
    PcRecord {
        id: PcId::from_uuid(row.get("id")),
        name: row.get("name"),
        os_version: row.get("os_version"),
        agent_version: row.get("agent_version"),
        location: row.get("location"),
        status: row.get("status"),
        last_seen_at: row.get("last_seen_at"),
        enrolled_at: row.get("enrolled_at"),
        revoked_at: row.get("revoked_at"),
    }
}

/// Marks a PC online and updates its liveness timestamp and agent build.
pub async fn touch_pc(pool: &PgPool, id: PcId, agent_version: &str) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE pcs SET last_seen_at = now(), status = 'online', agent_version = $2 WHERE id = $1",
    )
    .bind(id.as_uuid())
    .bind(agent_version)
    .execute(pool)
    .await?;
    Ok(())
}

/// Flips PCs that have gone silent to offline and returns them.
///
/// Returns only the rows that actually changed, so the caller raises exactly one
/// alert per transition instead of one per sweep.
pub async fn mark_pcs_offline(
    pool: &PgPool,
    threshold_secs: i64,
) -> anyhow::Result<Vec<(PcId, String)>> {
    let rows = sqlx::query(
        "UPDATE pcs SET status = 'offline' \
         WHERE status = 'online' \
           AND last_seen_at IS NOT NULL \
           AND last_seen_at < now() - make_interval(secs => $1) \
         RETURNING id, name",
    )
    .bind(threshold_secs as f64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (PcId::from_uuid(row.get("id")), row.get("name")))
        .collect())
}

/// Creates an enrolment token digest.
pub async fn create_enrollment_token(
    pool: &PgPool,
    label: &str,
    token_hash: &[u8],
    created_by: Option<UserId>,
    expires_at: OffsetDateTime,
) -> anyhow::Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO enrollment_tokens (id, label, token_hash, created_by, expires_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(label)
    .bind(token_hash)
    .bind(created_by.map(UserId::as_uuid))
    .bind(expires_at)
    .execute(pool)
    .await?;
    Ok(id)
}

/// Atomically consumes an enrolment token.
///
/// The `used_at IS NULL` predicate is part of the statement, not a preceding
/// read: two agents racing with the same token must not both succeed.
pub async fn consume_enrollment_token(
    pool: &PgPool,
    token_hash: &[u8],
    pc_id: PcId,
) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "UPDATE enrollment_tokens SET used_at = now(), used_by_pc = $2 \
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now()",
    )
    .bind(token_hash)
    .bind(pc_id.as_uuid())
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Lists enrolment tokens, newest first.
pub async fn list_enrollment_tokens(
    pool: &PgPool,
) -> anyhow::Result<
    Vec<(
        Uuid,
        String,
        OffsetDateTime,
        Option<OffsetDateTime>,
        OffsetDateTime,
    )>,
> {
    let rows = sqlx::query(
        "SELECT id, label, expires_at, used_at, created_at FROM enrollment_tokens \
         ORDER BY created_at DESC LIMIT 200",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row.get("id"),
                row.get("label"),
                row.get("expires_at"),
                row.get("used_at"),
                row.get("created_at"),
            )
        })
        .collect())
}

/// Inserts or refreshes a device and returns its identifier.
///
/// The upsert keeps `first_seen` from the earliest observation: rewriting it on
/// every reconnect would destroy the evidence of when the peripheral arrived.
pub async fn upsert_device(
    pool: &PgPool,
    pc_id: PcId,
    snapshot: &DeviceSnapshot,
) -> anyhow::Result<DeviceId> {
    let row = sqlx::query(
        "INSERT INTO devices (id, pc_id, stable_key, tier, category, name, vendor_id, product_id, port, present) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, true) \
         ON CONFLICT (pc_id, stable_key) DO UPDATE SET \
             name = EXCLUDED.name, \
             category = EXCLUDED.category, \
             port = EXCLUDED.port, \
             tier = EXCLUDED.tier, \
             present = true, \
             last_seen = now() \
         RETURNING id",
    )
    .bind(DeviceId::new().as_uuid())
    .bind(pc_id.as_uuid())
    .bind(&snapshot.key)
    .bind(snapshot.tier.prefix())
    .bind(format!("{:?}", snapshot.category).to_lowercase())
    .bind(&snapshot.name)
    .bind(i32::from(snapshot.vendor_id))
    .bind(i32::from(snapshot.product_id))
    .bind(snapshot.port.as_deref())
    .fetch_one(pool)
    .await?;
    Ok(DeviceId::from_uuid(row.get("id")))
}

/// Lists the devices recorded against a PC.
pub async fn list_devices(pool: &PgPool, pc_id: PcId) -> anyhow::Result<Vec<DeviceRecord>> {
    let rows = sqlx::query(
        "SELECT id, stable_key, tier, category, name, vendor_id, product_id, port, present, first_seen, last_seen \
         FROM devices WHERE pc_id = $1 ORDER BY category ASC, name ASC",
    )
    .bind(pc_id.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| DeviceRecord {
            id: DeviceId::from_uuid(row.get("id")),
            stable_key: row.get("stable_key"),
            tier: row.get("tier"),
            category: row.get("category"),
            name: row.get("name"),
            vendor_id: row.get("vendor_id"),
            product_id: row.get("product_id"),
            port: row.get("port"),
            present: row.get("present"),
            first_seen: row.get("first_seen"),
            last_seen: row.get("last_seen"),
        })
        .collect())
}

/// Reads one peripheral by identifier, with the PC it belongs to.
///
/// Registration from a seen device needs the owning PC, which the list query
/// does not carry, so the identifier is returned beside the record rather than
/// bolted onto [`DeviceRecord`] where every other caller would ignore it.
pub async fn get_device(
    pool: &PgPool,
    device_id: DeviceId,
) -> anyhow::Result<Option<(PcId, DeviceRecord)>> {
    let row = sqlx::query(
        "SELECT pc_id, id, stable_key, tier, category, name, vendor_id, product_id, port, present, first_seen, last_seen \
         FROM devices WHERE id = $1",
    )
    .bind(device_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| {
        (
            PcId::from_uuid(row.get("pc_id")),
            DeviceRecord {
                id: DeviceId::from_uuid(row.get("id")),
                stable_key: row.get("stable_key"),
                tier: row.get("tier"),
                category: row.get("category"),
                name: row.get("name"),
                vendor_id: row.get("vendor_id"),
                product_id: row.get("product_id"),
                port: row.get("port"),
                present: row.get("present"),
                first_seen: row.get("first_seen"),
                last_seen: row.get("last_seen"),
            },
        )
    }))
}

/// Sets whether a device is currently attached, and records when it went away.
///
/// `absent_since` is the input to the verification window: the removal alert is
/// raised only after the device has stayed gone for the rule's delay, and the
/// sweep can only enforce that if the server remembers when it first noticed the
/// device missing. Marking present clears it, which is what makes a cable
/// knocked out and pushed back in raise nothing at all (D-036).
pub async fn set_device_presence(
    pool: &PgPool,
    device_id: DeviceId,
    present: bool,
) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE devices SET \
             present = $2, \
             last_seen = now(), \
             absent_since = CASE \
                 WHEN $2 THEN NULL \
                 ELSE COALESCE(absent_since, now()) \
             END \
         WHERE id = $1",
    )
    .bind(device_id.as_uuid())
    .bind(present)
    .execute(pool)
    .await?;
    Ok(())
}

/// One event actually stored by [`ingest_event_batch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredBatchEvent {
    /// Index of the event in the request batch.
    pub index: usize,
    /// Device row the event was linked to, when the event concerned one.
    pub device_id: Option<DeviceId>,
}

/// What persisting a validated ingestion batch wrote.
#[derive(Debug, Clone)]
pub struct BatchIngestOutcome {
    /// Events stored by this batch.
    pub accepted: usize,
    /// Events already present, including repeats of an identifier inside the same batch.
    pub duplicates: usize,
    /// Stored events in request order, for post-commit alert evaluation.
    pub stored: Vec<StoredBatchEvent>,
}

/// State accumulated for one device across all events in a batch.
struct DeviceAccumulator {
    /// Snapshot from the last event in the batch that named this device.
    snapshot: DeviceSnapshot,
    /// Whether the last event left the device present.
    present: bool,
    /// Whether any event in the batch reported the device present. A present
    /// event clears `absent_since`, so a later disconnect starts a new absence
    /// window even if the device was already absent before the batch.
    saw_present: bool,
}

/// Persists one validated event batch in a single transaction.
///
/// The previous shape issued an upsert, a presence update and an event insert
/// for every event; a 200-event batch meant hundreds of sequential round trips
/// and a database failure part-way through left a prefix of the batch behind.
/// Here the device states are collapsed to one row per stable key (last snapshot
/// wins, with `saw_present` preserving the clear-then-absent transition) and
/// written with one set-based upsert; unique event identifiers are inserted with
/// one set-based statement; liveness is updated once; and all of it commits or
/// rolls back together. Event order is preserved in `stored` so alert rules can
/// run afterwards for exactly the events that were inserted.
///
/// Duplicate event identifiers inside the same batch still count as duplicates
/// and only the first occurrence is stored, while device state still reflects
/// every occurrence, matching the old sequential path.
pub async fn ingest_event_batch(
    pool: &PgPool,
    pc_id: PcId,
    events: &[DeviceEvent],
) -> anyhow::Result<BatchIngestOutcome> {
    // Serialising the payloads first keeps a (theoretical) serialisation failure
    // before the first write, like validation in the handler.
    let payloads: Vec<serde_json::Value> = events
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<_, _>>()?;

    let mut devices: BTreeMap<String, DeviceAccumulator> = BTreeMap::new();
    for event in events {
        if let Some(snapshot) = &event.device {
            let present = event.kind != krida_core::event::EventKind::DeviceDisconnected;
            let entry = devices
                .entry(snapshot.key.clone())
                .or_insert_with(|| DeviceAccumulator {
                    snapshot: snapshot.clone(),
                    present,
                    saw_present: present,
                });
            entry.snapshot = snapshot.clone();
            entry.present = present;
            entry.saw_present |= present;
        }
    }

    // One identifier maps to one event row. Keep the first occurrence in request
    // order so the stored payload is the one the old sequential path kept.
    let mut seen_ids = HashSet::new();
    let first_occurrences: Vec<usize> = events
        .iter()
        .enumerate()
        .filter_map(|(index, event)| seen_ids.insert(event.event_id).then_some(index))
        .collect();

    let mut tx = pool.begin().await?;

    // Liveness is part of the same unit of work: a failed batch must not prove
    // the machine reported anything.
    sqlx::query("UPDATE pcs SET last_seen_at = now(), status = 'online' WHERE id = $1")
        .bind(pc_id.as_uuid())
        .execute(&mut *tx)
        .await?;

    let mut device_ids: HashMap<String, DeviceId> = HashMap::new();
    if !devices.is_empty() {
        let device_rows: Vec<serde_json::Value> = devices
            .iter()
            .map(|(key, acc)| {
                let snapshot = &acc.snapshot;
                serde_json::json!({
                    "id": DeviceId::new().as_uuid(),
                    "stable_key": key,
                    "tier": snapshot.tier.prefix(),
                    // Preserves the exact value the previous upsert stored. The
                    // column's historical spelling is lowercase Debug output.
                    "category": format!("{:?}", snapshot.category).to_lowercase(),
                    "name": snapshot.name.clone(),
                    "vendor_id": i32::from(snapshot.vendor_id),
                    "product_id": i32::from(snapshot.product_id),
                    "port": snapshot.port.clone(),
                    "present": acc.present,
                    "saw_present": acc.saw_present,
                })
            })
            .collect();

        let rows = sqlx::query(
            "WITH incoming AS ( \
                 SELECT * FROM jsonb_to_recordset($2::jsonb) AS r( \
                     id uuid, stable_key text, tier text, category text, name text, \
                     vendor_id integer, product_id integer, port text, \
                     present boolean, saw_present boolean) \
             ), merged AS ( \
                 SELECT i.id, i.stable_key, i.tier, i.category, i.name, i.vendor_id, \
                        i.product_id, i.port, i.present, \
                        CASE \
                            WHEN i.present THEN NULL \
                            WHEN i.saw_present OR d.absent_since IS NULL THEN now() \
                            ELSE d.absent_since \
                        END AS absent_since \
                 FROM incoming i \
                 LEFT JOIN devices d ON d.pc_id = $1 AND d.stable_key = i.stable_key \
             ) \
             INSERT INTO devices \
                 (id, pc_id, stable_key, tier, category, name, vendor_id, product_id, port, \
                  present, absent_since) \
             SELECT id, $1, stable_key, tier, category, name, vendor_id, product_id, port, \
                    present, absent_since \
             FROM merged \
             ORDER BY stable_key \
             ON CONFLICT (pc_id, stable_key) DO UPDATE SET \
                 name = EXCLUDED.name, \
                 category = EXCLUDED.category, \
                 port = EXCLUDED.port, \
                 tier = EXCLUDED.tier, \
                 present = EXCLUDED.present, \
                 last_seen = now(), \
                 absent_since = EXCLUDED.absent_since \
             RETURNING id, stable_key",
        )
        .bind(pc_id.as_uuid())
        .bind(serde_json::Value::Array(device_rows))
        .fetch_all(&mut *tx)
        .await?;

        for row in rows {
            device_ids.insert(row.get("stable_key"), DeviceId::from_uuid(row.get("id")));
        }
    }

    let event_device_ids: Vec<Option<DeviceId>> = events
        .iter()
        .map(|event| match &event.device {
            Some(snapshot) => device_ids
                .get(&snapshot.key)
                .copied()
                .map(Some)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "device {} was not returned by the batch upsert",
                        snapshot.key
                    )
                }),
            None => Ok(None),
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    let mut event_rows: Vec<serde_json::Value> = Vec::with_capacity(first_occurrences.len());
    for &index in &first_occurrences {
        let event = &events[index];
        event_rows.push(serde_json::json!({
            "id": event.event_id.as_uuid(),
            "pc_id": event.pc_id.as_uuid(),
            "device_id": event_device_ids[index].map(DeviceId::as_uuid),
            "kind": event.kind.code(),
            "occurred_at": krida_core::timestamp::format(event.occurred_at),
            "payload": &payloads[index],
        }));
    }

    let mut inserted_ids: HashSet<Uuid> = HashSet::new();
    if !event_rows.is_empty() {
        let rows = sqlx::query(
            "INSERT INTO device_events (id, pc_id, device_id, kind, occurred_at, payload) \
             SELECT id, pc_id, device_id, kind, occurred_at, payload \
             FROM jsonb_to_recordset($1::jsonb) AS r( \
                 id uuid, pc_id uuid, device_id uuid, kind text, \
                 occurred_at timestamptz, payload jsonb) \
             ORDER BY id \
             ON CONFLICT (id) DO NOTHING \
             RETURNING id",
        )
        .bind(serde_json::Value::Array(event_rows))
        .fetch_all(&mut *tx)
        .await?;
        for row in rows {
            inserted_ids.insert(row.get("id"));
        }
    }

    tx.commit().await?;

    let mut stored = Vec::with_capacity(inserted_ids.len());
    for &index in &first_occurrences {
        let event = &events[index];
        if inserted_ids.contains(&event.event_id.as_uuid()) {
            stored.push(StoredBatchEvent {
                index,
                device_id: event_device_ids[index],
            });
        }
    }
    let accepted = stored.len();
    let duplicates = events.len() - accepted;
    Ok(BatchIngestOutcome {
        accepted,
        duplicates,
        stored,
    })
}

// --- Asset register (stage 08) --------------------------------------------
//
// An asset is what the venue owns; a device is what an agent saw. The link is
// the serial number: the agent's `serial:` identity tier and the register's
// serial are normalised by the same function in `krida_core::device`, so a match
// is a text comparison rather than a guess about ports.

/// One registered peripheral, with where the fleet currently reports it.
#[derive(Debug, Clone)]
pub struct AssetRecord {
    /// Identifier.
    pub id: AssetId,
    /// Operator-facing name, for example `KB-04`.
    pub label: String,
    /// Category code.
    pub category: String,
    /// Normalised serial, when the unit exposes one.
    pub serial: Option<String>,
    /// Free-form operator note.
    pub notes: Option<String>,
    /// `in_stock`, `assigned` or `retired`.
    pub state: String,
    /// The PC it is assigned to, if any.
    pub pc_id: Option<PcId>,
    /// That PC's name, joined for display.
    pub pc_name: Option<String>,
    /// When it was assigned.
    pub assigned_at: Option<OffsetDateTime>,
    /// When it was registered.
    pub created_at: OffsetDateTime,
    /// Last change.
    pub updated_at: OffsetDateTime,
    /// When it was retired.
    pub retired_at: Option<OffsetDateTime>,
    /// The PC whose agent currently reports the serial as present.
    pub seen_pc_id: Option<PcId>,
    /// That PC's name.
    pub seen_pc_name: Option<String>,
    /// How many PCs report the same serial as present.
    ///
    /// Normally 1 or 0. A larger number means a cloned serial, which the
    /// dashboard shows rather than silently picking one of them.
    pub seen_pc_count: i64,
}

/// Which column the inventory list is ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AssetSort {
    /// Label, case-insensitive (default).
    #[default]
    Label,
    /// Category code.
    Category,
    /// Lifecycle state.
    State,
    /// Assignment time.
    Assigned,
    /// Registration time.
    Registered,
}

impl AssetSort {
    /// Parses a wire code.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "label" => Some(Self::Label),
            "category" => Some(Self::Category),
            "state" => Some(Self::State),
            "assigned" => Some(Self::Assigned),
            "registered" => Some(Self::Registered),
            _ => None,
        }
    }

    /// The canonical wire code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Category => "category",
            Self::State => "state",
            Self::Assigned => "assigned",
            Self::Registered => "registered",
        }
    }

    /// The `ORDER BY` tail for this column and direction.
    const fn order_by(self, descending: bool) -> &'static str {
        match self {
            Self::Label if descending => "lower(a.label) DESC, a.id ASC",
            Self::Label => "lower(a.label) ASC, a.id ASC",
            Self::Category if descending => "a.category DESC, lower(a.label) ASC, a.id ASC",
            Self::Category => "a.category ASC, lower(a.label) ASC, a.id ASC",
            Self::State if descending => "a.state DESC, lower(a.label) ASC, a.id ASC",
            Self::State => "a.state ASC, lower(a.label) ASC, a.id ASC",
            Self::Assigned if descending => "a.assigned_at DESC NULLS LAST, a.id ASC",
            Self::Assigned => "a.assigned_at ASC NULLS LAST, a.id ASC",
            Self::Registered if descending => "a.created_at DESC, a.id ASC",
            Self::Registered => "a.created_at ASC, a.id ASC",
        }
    }
}

/// Filters and paging for the inventory list.
#[derive(Debug, Clone)]
pub struct AssetFilter {
    /// Case-insensitive substring matched against label and serial.
    pub search: Option<String>,
    /// Category code.
    pub category: Option<String>,
    /// State code.
    pub state: Option<String>,
    /// Restrict to the assets assigned to one PC.
    pub pc_id: Option<PcId>,
    /// Restrict to the rows the register and the fleet disagree about.
    ///
    /// The predicate states the same rule as [`krida_core::asset::observe`] in
    /// SQL so paging and the derived badge agree; the integration suite checks
    /// that they do, because two statements of one rule is exactly how a
    /// "needs attention" list ends up disagreeing with its own rows.
    pub attention: bool,
    /// Column to order by.
    pub sort: AssetSort,
    /// Descending when true.
    pub descending: bool,
    /// Rows per page.
    pub limit: i64,
    /// Rows to skip.
    pub offset: i64,
}

impl Default for AssetFilter {
    fn default() -> Self {
        Self {
            search: None,
            category: None,
            state: None,
            pc_id: None,
            attention: false,
            sort: AssetSort::Label,
            descending: false,
            limit: 50,
            offset: 0,
        }
    }
}

/// The lateral join that answers "where is this serial right now".
///
/// A per-row query would make a 200-asset inventory cost 200 round trips, and a
/// join to `devices` alone would multiply the asset row by every machine that
/// reports the same serial. `count(*) OVER ()` before `LIMIT 1` keeps one row
/// while still carrying how many machines claim the serial, which is what makes a
/// cloned serial visible instead of silently choosing one machine.
const ASSET_SEEN_JOIN: &str = "LEFT JOIN LATERAL ( \
         SELECT d.pc_id, sp.name AS pc_name, count(*) OVER () AS n \
         FROM devices d JOIN pcs sp ON sp.id = d.pc_id \
         WHERE a.serial IS NOT NULL AND d.present \
           AND lower(d.stable_key) = 'serial:' || lower(a.serial) \
         ORDER BY lower(sp.name) ASC, sp.id ASC \
         LIMIT 1 \
     ) seen ON true";

/// The select every asset query starts from, including the lateral join.
///
/// A function rather than a `const` so the join text exists once: the count needs
/// the same join and the same predicate, and a `concat!` cannot take a constant.
fn asset_select() -> String {
    format!(
        "SELECT a.id, a.label, a.category, a.serial, a.notes, a.state, \
         a.pc_id, p.name AS pc_name, a.assigned_at, a.created_at, a.updated_at, a.retired_at, \
         seen.pc_id AS seen_pc_id, seen.pc_name AS seen_pc_name, coalesce(seen.n, 0) AS seen_pc_count \
         FROM assets a LEFT JOIN pcs p ON p.id = a.pc_id {ASSET_SEEN_JOIN}"
    )
}

/// The `WHERE` clause shared by the inventory page and its count.
///
/// `$5` is the "needs attention" switch. The expression is deliberately the same
/// rule as [`krida_core::asset::observe`]: retired and serial-less rows never
/// need attention, an assigned unit is in trouble when no PC reports it or a
/// different one does, and stock equipment that is plugged in was never
/// assigned. The integration suite asserts the list and the badge agree.
fn asset_filter_predicate() -> &'static str {
    "WHERE ($1::text IS NULL \
            OR a.label ILIKE $1 ESCAPE '\\' \
            OR coalesce(a.serial, '') ILIKE $1 ESCAPE '\\') \
       AND ($2::text IS NULL OR a.category = $2) \
       AND ($3::text IS NULL OR a.state = $3) \
       AND ($4::uuid IS NULL OR a.pc_id = $4) \
       AND (NOT $5::boolean OR ( \
            a.state <> 'retired' AND a.serial IS NOT NULL AND ( \
                (a.pc_id IS NOT NULL AND (seen.pc_id IS NULL OR seen.pc_id <> a.pc_id)) \
                OR (a.pc_id IS NULL AND seen.pc_id IS NOT NULL) \
            ) \
       ))"
}

fn asset_from_row(row: &PgRow) -> AssetRecord {
    AssetRecord {
        id: AssetId::from_uuid(row.get("id")),
        label: row.get("label"),
        category: row.get("category"),
        serial: row.get("serial"),
        notes: row.get("notes"),
        state: row.get("state"),
        pc_id: row.get::<Option<Uuid>, _>("pc_id").map(PcId::from_uuid),
        pc_name: row.get("pc_name"),
        assigned_at: row.get("assigned_at"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        retired_at: row.get("retired_at"),
        seen_pc_id: row
            .get::<Option<Uuid>, _>("seen_pc_id")
            .map(PcId::from_uuid),
        seen_pc_name: row.get("seen_pc_name"),
        seen_pc_count: row.get("seen_pc_count"),
    }
}

fn search_pattern(search: Option<&str>) -> Option<String> {
    search
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| format!("%{}%", escape_like(text)))
}

/// Counts the assets matching a filter.
pub async fn count_assets(pool: &PgPool, filter: &AssetFilter) -> anyhow::Result<i64> {
    // The count needs the same lateral join as the page, because the
    // "needs attention" predicate reads `seen`. Counting with a cheaper query
    // would make the pager disagree with the rows it pages.
    let sql = format!(
        "SELECT count(*) AS n FROM assets a {} {}",
        ASSET_SEEN_JOIN,
        asset_filter_predicate()
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(search_pattern(filter.search.as_deref()).as_deref())
        .bind(filter.category.as_deref())
        .bind(filter.state.as_deref())
        .bind(filter.pc_id.map(PcId::as_uuid))
        .bind(filter.attention)
        .fetch_one(pool)
        .await?;
    Ok(row.get::<i64, _>("n"))
}

/// Lists one page of the inventory.
pub async fn list_assets(pool: &PgPool, filter: &AssetFilter) -> anyhow::Result<Vec<AssetRecord>> {
    let sql = format!(
        "{} {} ORDER BY {} LIMIT $6 OFFSET $7",
        asset_select(),
        asset_filter_predicate(),
        filter.sort.order_by(filter.descending)
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(search_pattern(filter.search.as_deref()).as_deref())
        .bind(filter.category.as_deref())
        .bind(filter.state.as_deref())
        .bind(filter.pc_id.map(PcId::as_uuid))
        .bind(filter.attention)
        .bind(filter.limit)
        .bind(filter.offset)
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(asset_from_row).collect())
}

/// Lists every asset assigned to one PC.
pub async fn list_assets_for_pc(pool: &PgPool, pc_id: PcId) -> anyhow::Result<Vec<AssetRecord>> {
    let sql = format!(
        "{} WHERE a.pc_id = $1 ORDER BY lower(a.label) ASC, a.id ASC",
        asset_select()
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(pc_id.as_uuid())
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(asset_from_row).collect())
}

/// Reads one asset.
pub async fn get_asset(pool: &PgPool, id: AssetId) -> anyhow::Result<Option<AssetRecord>> {
    let sql = format!("{} WHERE a.id = $1", asset_select());
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id.as_uuid())
        .fetch_optional(pool)
        .await?;
    Ok(row.as_ref().map(asset_from_row))
}

/// Fields needed to register a peripheral.
#[derive(Debug, Clone, Copy)]
pub struct NewAsset<'a> {
    /// Operator-facing name.
    pub label: &'a str,
    /// Category code.
    pub category: &'a str,
    /// Normalised serial, when there is one.
    pub serial: Option<&'a str>,
    /// Operator note.
    pub notes: Option<&'a str>,
    /// PC to assign it to immediately.
    pub pc_id: Option<PcId>,
    /// Who registered it.
    pub created_by: Option<UserId>,
}

const INSERT_ASSET_SQL: &str = "INSERT INTO assets (id, label, category, serial, state, pc_id, assigned_at, notes, created_by) \
     VALUES ($1, $2, $3, $4, $5, $6, \
             CASE WHEN $6::uuid IS NULL THEN NULL ELSE now() END, $7, $8)";

/// Registers an asset, optionally assigning it to a PC in the same statement.
///
/// Registration and initial assignment must not be two statements: a failure
/// between them would leave an asset the operator did not ask for, and no way to
/// roll it back that does not lose the registration.
///
/// # Errors
///
/// Fails when the serial is already registered to a live asset, which the partial
/// unique index makes impossible rather than merely unlikely. The caller turns
/// that into `serial_taken` by checking first; the index is the guarantee.
pub async fn insert_asset(pool: &PgPool, new: &NewAsset<'_>) -> anyhow::Result<AssetId> {
    let id = AssetId::new();
    let state = if new.pc_id.is_some() {
        "assigned"
    } else {
        "in_stock"
    };
    sqlx::query(INSERT_ASSET_SQL)
        .bind(id.as_uuid())
        .bind(new.label)
        .bind(new.category)
        .bind(new.serial)
        .bind(state)
        .bind(new.pc_id.map(PcId::as_uuid))
        .bind(new.notes)
        .bind(new.created_by.map(UserId::as_uuid))
        .execute(pool)
        .await?;
    Ok(id)
}

/// Registers an asset inside the caller's transaction.
///
/// Used by the bulk importer so a failure on a later row rolls back every row
/// inserted before it. The statement is the same as [`insert_asset`].
pub async fn insert_asset_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    new: &NewAsset<'_>,
) -> anyhow::Result<AssetId> {
    let id = AssetId::new();
    let state = if new.pc_id.is_some() {
        "assigned"
    } else {
        "in_stock"
    };
    sqlx::query(INSERT_ASSET_SQL)
        .bind(id.as_uuid())
        .bind(new.label)
        .bind(new.category)
        .bind(new.serial)
        .bind(state)
        .bind(new.pc_id.map(PcId::as_uuid))
        .bind(new.notes)
        .bind(new.created_by.map(UserId::as_uuid))
        .execute(&mut **tx)
        .await?;
    Ok(id)
}

const SERIAL_IN_USE_SQL: &str = "SELECT 1 AS present FROM assets \
     WHERE serial IS NOT NULL AND state <> 'retired' AND lower(serial) = lower($1) \
       AND ($2::uuid IS NULL OR id <> $2) \
     LIMIT 1";

/// Whether a live asset already carries this serial.
pub async fn serial_in_use(
    pool: &PgPool,
    serial: &str,
    except: Option<AssetId>,
) -> anyhow::Result<bool> {
    let row = sqlx::query(SERIAL_IN_USE_SQL)
        .bind(serial)
        .bind(except.map(AssetId::as_uuid))
        .fetch_optional(pool)
        .await?;
    Ok(row.is_some())
}

/// Whether a live asset already carries this serial, inside a transaction.
pub async fn serial_in_use_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    serial: &str,
    except: Option<AssetId>,
) -> anyhow::Result<bool> {
    let row = sqlx::query(SERIAL_IN_USE_SQL)
        .bind(serial)
        .bind(except.map(AssetId::as_uuid))
        .fetch_optional(&mut **tx)
        .await?;
    Ok(row.is_some())
}

/// Updates the operator-editable fields of an asset.
///
/// Returns `false` when no such asset exists.
pub async fn update_asset(
    pool: &PgPool,
    id: AssetId,
    label: &str,
    category: &str,
    serial: Option<&str>,
    notes: Option<&str>,
) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "UPDATE assets SET label = $2, category = $3, serial = $4, notes = $5, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id.as_uuid())
    .bind(label)
    .bind(category)
    .bind(serial)
    .bind(notes)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// The result of an assignment attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOutcome {
    /// Assigned; carries the previous assignment for the audit trail.
    Assigned {
        /// The PC it was assigned to before this change, if any.
        previous: Option<PcId>,
    },
    /// No such asset.
    Missing,
    /// The asset is retired and cannot be reassigned without a restore.
    Retired,
}

/// Assigns an asset to a PC.
///
/// The read and the write happen in one transaction with the row locked, so two
/// operators assigning at once cannot both be told they moved it from the same
/// place, and a retire that lands first cannot be undone by an assignment written
/// from a stale screen.
pub async fn assign_asset(
    pool: &PgPool,
    id: AssetId,
    pc_id: PcId,
) -> anyhow::Result<AssignOutcome> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query("SELECT state, pc_id FROM assets WHERE id = $1 FOR UPDATE")
        .bind(id.as_uuid())
        .fetch_optional(&mut *tx)
        .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Ok(AssignOutcome::Missing);
    };
    let state: String = row.get("state");
    if state == "retired" {
        tx.rollback().await?;
        return Ok(AssignOutcome::Retired);
    }
    let previous = row.get::<Option<Uuid>, _>("pc_id").map(PcId::from_uuid);

    sqlx::query(
        "UPDATE assets SET state = 'assigned', pc_id = $2, assigned_at = now(), updated_at = now() \
         WHERE id = $1",
    )
    .bind(id.as_uuid())
    .bind(pc_id.as_uuid())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(AssignOutcome::Assigned { previous })
}

/// Returns an asset to stock. Returns `false` when it was not assigned.
pub async fn unassign_asset(pool: &PgPool, id: AssetId) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "UPDATE assets SET state = 'in_stock', pc_id = NULL, assigned_at = NULL, updated_at = now() \
         WHERE id = $1 AND state = 'assigned'",
    )
    .bind(id.as_uuid())
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Retires an asset. Only stock equipment can be retired: retiring an assigned
/// peripheral would leave a PC expecting something that will never come back.
pub async fn retire_asset(pool: &PgPool, id: AssetId) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "UPDATE assets SET state = 'retired', retired_at = now(), updated_at = now() \
         WHERE id = $1 AND state = 'in_stock'",
    )
    .bind(id.as_uuid())
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Brings a retired asset back into stock.
pub async fn restore_asset(pool: &PgPool, id: AssetId) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "UPDATE assets SET state = 'in_stock', retired_at = NULL, updated_at = now() \
         WHERE id = $1 AND state = 'retired'",
    )
    .bind(id.as_uuid())
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Records an event exactly once.
///
/// Returns `true` when stored, `false` when the identifier was already present,
/// which is what makes agent retries safe.
pub async fn insert_event(
    pool: &PgPool,
    event: &DeviceEvent,
    device_id: Option<DeviceId>,
    payload: &serde_json::Value,
) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "INSERT INTO device_events (id, pc_id, device_id, kind, occurred_at, payload) \
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (id) DO NOTHING",
    )
    .bind(event.event_id.as_uuid())
    .bind(event.pc_id.as_uuid())
    .bind(device_id.map(DeviceId::as_uuid))
    .bind(event.kind.code())
    .bind(event.occurred_at)
    .bind(payload)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Filters and paging for the alert queue.
#[derive(Debug, Clone, Copy)]
pub struct AlertFilter<'a> {
    /// Lifecycle state code.
    pub state: Option<&'a str>,
    /// Severity code.
    pub severity: Option<&'a str>,
    /// Alert kind code.
    pub kind: Option<&'a str>,
    /// Restrict to one PC.
    pub pc_id: Option<PcId>,
    /// Rows per page.
    pub limit: i64,
    /// Rows to skip.
    pub offset: i64,
}

impl Default for AlertFilter<'_> {
    fn default() -> Self {
        Self {
            state: None,
            severity: None,
            kind: None,
            pc_id: None,
            limit: 50,
            offset: 0,
        }
    }
}

/// The `WHERE` clause shared by the alert page and its count.
fn alert_filter_predicate() -> &'static str {
    "WHERE ($1::text IS NULL OR a.state = $1) \
       AND ($2::text IS NULL OR a.severity = $2) \
       AND ($3::text IS NULL OR a.kind = $3) \
       AND ($4::uuid IS NULL OR a.pc_id = $4)"
}

/// Counts the alerts matching a filter.
pub async fn count_alerts(pool: &PgPool, filter: &AlertFilter<'_>) -> anyhow::Result<i64> {
    let sql = format!(
        "SELECT count(*) AS n FROM alerts a {}",
        alert_filter_predicate()
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(filter.state)
        .bind(filter.severity)
        .bind(filter.kind)
        .bind(filter.pc_id.map(PcId::as_uuid))
        .fetch_one(pool)
        .await?;
    Ok(row.get::<i64, _>("n"))
}

/// Lists alerts, newest first, filtered by any combination of state, severity,
/// kind and PC.
///
/// The order ends in `a.id DESC` because two alerts raised by one sweep share a
/// timestamp; without the tiebreak a row could appear on two pages or none.
pub async fn list_alerts(
    pool: &PgPool,
    filter: &AlertFilter<'_>,
) -> anyhow::Result<Vec<AlertRecord>> {
    let sql = format!(
        "SELECT a.id, a.pc_id, p.name AS pc_name, a.device_id, a.kind, a.severity, a.state, \
                a.detail, a.event_id, a.created_at, a.updated_at \
         FROM alerts a JOIN pcs p ON p.id = a.pc_id \
         {} \
         ORDER BY a.created_at DESC, a.id DESC LIMIT $5 OFFSET $6",
        alert_filter_predicate()
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(filter.state)
        .bind(filter.severity)
        .bind(filter.kind)
        .bind(filter.pc_id.map(PcId::as_uuid))
        .bind(filter.limit)
        .bind(filter.offset)
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(alert_record_from_row).collect())
}

/// Reads one alert with its PC context.
pub async fn get_alert(pool: &PgPool, alert_id: AlertId) -> anyhow::Result<Option<AlertRecord>> {
    let row = sqlx::query(
        "SELECT a.id, a.pc_id, p.name AS pc_name, a.device_id, a.kind, a.severity, a.state, \
                a.detail, a.event_id, a.created_at, a.updated_at \
         FROM alerts a JOIN pcs p ON p.id = a.pc_id \
         WHERE a.id = $1",
    )
    .bind(alert_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(alert_record_from_row))
}

/// Parses an alert row, which both list and detail share so the two cannot
/// disagree about a column.
fn alert_record_from_row(row: &PgRow) -> AlertRecord {
    AlertRecord {
        id: AlertId::from_uuid(row.get("id")),
        pc_id: PcId::from_uuid(row.get("pc_id")),
        pc_name: row.get("pc_name"),
        device_id: row
            .get::<Option<Uuid>, _>("device_id")
            .map(DeviceId::from_uuid),
        kind: row.get("kind"),
        severity: row.get("severity"),
        state: row.get("state"),
        detail: row.get("detail"),
        event_id: row
            .get::<Option<Uuid>, _>("event_id")
            .map(EventId::from_uuid),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

/// Counts unresolved alerts.
pub async fn count_open_alerts(pool: &PgPool) -> anyhow::Result<i64> {
    let row = sqlx::query("SELECT count(*) AS n FROM alerts WHERE state <> 'resolved'")
        .fetch_one(pool)
        .await?;
    Ok(row.get::<i64, _>("n"))
}

/// Who performed an audited action.
#[derive(Debug, Clone, Copy)]
pub enum Actor {
    /// A signed-in operator.
    User(UserId),
    /// An enrolled PC acting for itself, for example rotating its credential.
    ///
    /// Recorded as `agent` so the trail distinguishes "the PC did this" from
    /// "the server did this", which is the question asked after an incident.
    Agent(PcId),
    /// The enrolment endpoint, which runs before a PC has an identity.
    Anonymous,
    /// The server itself: the alert engine raising or closing an alert.
    ///
    /// Distinct from [`Actor::Anonymous`] even though both are recorded as
    /// `system`: this one documents that no request was involved at all.
    System,
}

/// What an audited action was performed on.
#[derive(Debug, Clone, Copy)]
pub struct AuditTarget<'a> {
    /// Target kind, for example `pc`.
    pub kind: &'a str,
    /// Target identifier.
    pub id: &'a str,
}

const INSERT_AUDIT_SQL: &str = "INSERT INTO audit_log (id, actor_user_id, actor_kind, action, target_type, target_id, metadata, ip) \
     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";

fn audit_bindings(actor: Actor) -> (&'static str, Option<Uuid>) {
    match actor {
        Actor::User(id) => ("user", Some(id.as_uuid())),
        Actor::Agent(_) => ("agent", None),
        Actor::Anonymous | Actor::System => ("system", None),
    }
}

/// Appends an audit record.
///
/// The log is append-only at the database level; this is the only function that
/// writes to it.
pub async fn record_audit(
    pool: &PgPool,
    actor: Actor,
    action: &str,
    target: Option<AuditTarget<'_>>,
    metadata: &serde_json::Value,
    ip: Option<&str>,
) -> anyhow::Result<()> {
    let (actor_kind, actor_user_id) = audit_bindings(actor);
    let (target_type, target_id) = match target {
        Some(spec) => (Some(spec.kind), Some(spec.id)),
        None => (None, None),
    };
    sqlx::query(INSERT_AUDIT_SQL)
        .bind(Uuid::now_v7())
        .bind(actor_user_id)
        .bind(actor_kind)
        .bind(action)
        .bind(target_type)
        .bind(target_id)
        .bind(metadata)
        .bind(ip)
        .execute(pool)
        .await?;
    Ok(())
}

/// Appends an audit record inside the caller's transaction.
///
/// Used where the audited change and its record must land together, such as a
/// bulk import that either writes every row and one audit entry or writes
/// neither.
pub async fn record_audit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: Actor,
    action: &str,
    target: Option<AuditTarget<'_>>,
    metadata: &serde_json::Value,
    ip: Option<&str>,
) -> anyhow::Result<()> {
    let (actor_kind, actor_user_id) = audit_bindings(actor);
    let (target_type, target_id) = match target {
        Some(spec) => (Some(spec.kind), Some(spec.id)),
        None => (None, None),
    };
    sqlx::query(INSERT_AUDIT_SQL)
        .bind(Uuid::now_v7())
        .bind(actor_user_id)
        .bind(actor_kind)
        .bind(action)
        .bind(target_type)
        .bind(target_id)
        .bind(metadata)
        .bind(ip)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Filters for the audit trail.
#[derive(Debug, Clone, Copy, Default)]
pub struct AuditFilter<'a> {
    /// Exact action code (`asset.register`, `session.login`).
    pub action: Option<&'a str>,
    /// Substring matched against the acting operator's email.
    pub actor: Option<&'a str>,
    /// Target identifier or target type.
    pub target: Option<&'a str>,
    /// Free text matched against the action and the structured detail.
    pub q: Option<&'a str>,
    /// Inclusive lower bound on `created_at`.
    pub since: Option<OffsetDateTime>,
    /// Exclusive upper bound on `created_at`.
    pub until: Option<OffsetDateTime>,
    /// Maximum rows.
    pub limit: i64,
    /// Rows to skip.
    pub offset: i64,
}

/// The `WHERE` clause shared by the audit page and its count.
///
/// One definition for both, for the reason D-044 records: a pager that counts
/// with a different predicate lies about how many pages there are.
const AUDIT_FILTER_PREDICATE: &str = "WHERE ($1::text IS NULL OR a.action = $1) \
       AND ($2::text IS NULL OR u.email ILIKE $2 ESCAPE '\\') \
       AND ($3::text IS NULL OR a.target_id = $3 OR a.target_type = $3) \
       AND ($4::timestamptz IS NULL OR a.created_at >= $4) \
       AND ($5::timestamptz IS NULL OR a.created_at < $5) \
       AND ($6::text IS NULL OR a.action ILIKE $6 ESCAPE '\\' \
            OR a.metadata::text ILIKE $6 ESCAPE '\\')";

/// Lists audit records, newest first.
pub async fn list_audit(
    pool: &PgPool,
    filter: AuditFilter<'_>,
) -> anyhow::Result<Vec<AuditRecord>> {
    let sql = format!(
        "SELECT a.id, a.actor_kind, u.email AS actor_email, a.action, a.target_type, \
                a.target_id, a.metadata, a.created_at \
         FROM audit_log a LEFT JOIN users u ON u.id = a.actor_user_id \
         {AUDIT_FILTER_PREDICATE} \
         ORDER BY a.created_at DESC, a.id DESC LIMIT $7 OFFSET $8"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(filter.action)
        .bind(search_pattern(filter.actor))
        .bind(filter.target)
        .bind(filter.since)
        .bind(filter.until)
        .bind(search_pattern(filter.q))
        .bind(filter.limit)
        .bind(filter.offset)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| AuditRecord {
            id: row.get("id"),
            actor_kind: row.get("actor_kind"),
            actor_email: row.get("actor_email"),
            action: row.get("action"),
            target_type: row.get("target_type"),
            target_id: row.get("target_id"),
            metadata: row.get("metadata"),
            created_at: row.get("created_at"),
        })
        .collect())
}

/// Counts audit records matching a filter.
pub async fn count_audit(pool: &PgPool, filter: AuditFilter<'_>) -> anyhow::Result<i64> {
    let sql = format!(
        "SELECT count(*) FROM audit_log a LEFT JOIN users u ON u.id = a.actor_user_id \
         {AUDIT_FILTER_PREDICATE}"
    );
    let count = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(filter.action)
        .bind(search_pattern(filter.actor))
        .bind(filter.target)
        .bind(filter.since)
        .bind(filter.until)
        .bind(search_pattern(filter.q))
        .fetch_one(pool)
        .await?;
    Ok(count)
}

/// Oldest and newest audit entry, for the retention indicator.
pub async fn audit_range(
    pool: &PgPool,
) -> anyhow::Result<(Option<OffsetDateTime>, Option<OffsetDateTime>)> {
    let row =
        sqlx::query("SELECT min(created_at) AS oldest, max(created_at) AS newest FROM audit_log")
            .fetch_one(pool)
            .await?;
    Ok((row.get("oldest"), row.get("newest")))
}

/// Which column the fleet list is ordered by.
///
/// The wire supplies a code and the code selects a fixed `ORDER BY` fragment.
/// No caller text ever reaches the statement, so sorting cannot become a second
/// injection surface beside the search box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PcSort {
    /// Machine name, case-insensitive (default).
    #[default]
    Name,
    /// `online` before `offline`.
    Status,
    /// Last heartbeat, most recent first for a descending sort.
    LastSeen,
    /// Number of peripherals currently attached.
    Devices,
    /// Number of unresolved alerts.
    Alerts,
    /// When the agent enrolled.
    Enrolled,
}

impl PcSort {
    /// Parses a wire code.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "name" => Some(Self::Name),
            "status" => Some(Self::Status),
            "last_seen" => Some(Self::LastSeen),
            "devices" => Some(Self::Devices),
            "alerts" => Some(Self::Alerts),
            "enrolled" => Some(Self::Enrolled),
            _ => None,
        }
    }

    /// The `ORDER BY` tail for this column and direction.
    ///
    /// Every variant ends with `p.id ASC` so the order is total: two PCs with the
    /// same name and the same heartbeat must not swap places between pages.
    const fn order_by(self, descending: bool) -> &'static str {
        match self {
            // `lower()` because PostgreSQL's default collation puts "Z" before
            // "a", which looks broken in a list of machine names.
            Self::Name if descending => "lower(p.name) DESC, p.id ASC",
            Self::Name => "lower(p.name) ASC, p.id ASC",
            Self::Status if descending => "p.status DESC, lower(p.name) ASC, p.id ASC",
            Self::Status => "p.status ASC, lower(p.name) ASC, p.id ASC",
            // Never-seen PCs sort last in both directions: "least recently seen"
            // is a useful question, "never seen" is not an answer to it.
            Self::LastSeen if descending => "p.last_seen_at DESC NULLS LAST, p.id ASC",
            Self::LastSeen => "p.last_seen_at ASC NULLS LAST, p.id ASC",
            Self::Devices if descending => "devices_present DESC, lower(p.name) ASC, p.id ASC",
            Self::Devices => "devices_present ASC, lower(p.name) ASC, p.id ASC",
            Self::Alerts if descending => "open_alerts DESC, lower(p.name) ASC, p.id ASC",
            Self::Alerts => "open_alerts ASC, lower(p.name) ASC, p.id ASC",
            Self::Enrolled if descending => "p.enrolled_at DESC, p.id ASC",
            Self::Enrolled => "p.enrolled_at ASC, p.id ASC",
        }
    }
}

/// Filters and paging for the fleet list.
#[derive(Debug, Clone)]
pub struct PcFilter {
    /// Case-insensitive substring matched against name and location.
    pub search: Option<String>,
    /// `online`, `offline` or `revoked`; `None` for everything.
    ///
    /// A revoked PC is neither online nor offline: its agent cannot report at
    /// all. Folding it into "offline" would hide the fact that the venue retired
    /// the machine on purpose.
    pub status: Option<String>,
    /// Column to order by.
    pub sort: PcSort,
    /// Descending when true.
    pub descending: bool,
    /// Rows per page.
    pub limit: i64,
    /// Rows to skip.
    pub offset: i64,
}

impl Default for PcFilter {
    fn default() -> Self {
        Self {
            search: None,
            status: None,
            sort: PcSort::Name,
            descending: false,
            limit: 50,
            offset: 0,
        }
    }
}

/// Escapes the characters that make an `ILIKE` pattern mean something else.
///
/// Without this, an operator searching for `50%` matches every PC and searching
/// for `_` matches all of them. The escape character is declared in the query
/// with `ESCAPE '\'`.
#[must_use]
pub fn escape_like(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len() + 8);
    for character in raw.chars() {
        if matches!(character, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Receives the `WHERE` clause shared by the page and count queries.
///
/// The two statements must filter identically or the dashboard would report a
/// total that disagrees with the pages it can actually load, so the predicate is
/// written once.
fn pc_filter_predicate() -> &'static str {
    "WHERE ($1::text IS NULL OR p.name ILIKE $1 ESCAPE '\\' OR coalesce(p.location, '') ILIKE $1 ESCAPE '\\') \
       AND ($2::text IS NULL \
            OR ($2 = 'revoked' AND p.revoked_at IS NOT NULL) \
            OR ($2 = 'online' AND p.revoked_at IS NULL AND p.status = 'online') \
            OR ($2 = 'offline' AND p.revoked_at IS NULL AND p.status <> 'online'))"
}

/// Counts the PCs matching a filter.
pub async fn count_pcs(pool: &PgPool, filter: &PcFilter) -> anyhow::Result<i64> {
    let pattern = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| format!("%{}%", escape_like(text)));
    let sql = format!("SELECT count(*) AS n FROM pcs p {}", pc_filter_predicate());
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(pattern.as_deref())
        .bind(filter.status.as_deref())
        .fetch_one(pool)
        .await?;
    Ok(row.get::<i64, _>("n"))
}

/// Lists one page of the fleet with per-PC device and alert counts.
///
/// The counts are computed in one statement with lateral subqueries. A per-row
/// follow-up query would make the fleet view cost O(n) round trips, which is
/// exactly the symptom that appears once a venue has a few hundred machines.
/// Paging is `LIMIT`/`OFFSET` rather than a keyset cursor: the order is total and
/// deterministic, and an operator looking at page three of a fleet list should
/// get page three, not the rows that happened to follow their cursor.
pub async fn list_pcs_page(pool: &PgPool, filter: &PcFilter) -> anyhow::Result<Vec<PcSummary>> {
    let pattern = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| format!("%{}%", escape_like(text)));
    let sql = format!(
        "SELECT p.id, p.name, p.os_version, p.agent_version, p.location, p.status, \
                p.last_seen_at, p.enrolled_at, p.revoked_at, \
                coalesce(d.n, 0) AS devices_present, \
                coalesce(a.n, 0) AS open_alerts \
         FROM pcs p \
         LEFT JOIN LATERAL (SELECT count(*) AS n FROM devices WHERE pc_id = p.id AND present) d ON true \
         LEFT JOIN LATERAL (SELECT count(*) AS n FROM alerts WHERE pc_id = p.id AND state <> 'resolved') a ON true \
         {} \
         ORDER BY {} LIMIT $3 OFFSET $4",
        pc_filter_predicate(),
        filter.sort.order_by(filter.descending)
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(pattern.as_deref())
        .bind(filter.status.as_deref())
        .bind(filter.limit)
        .bind(filter.offset)
        .fetch_all(pool)
        .await?;

    Ok(rows
        .into_iter()
        .map(|row| PcSummary {
            devices_present: row.get("devices_present"),
            open_alerts: row.get("open_alerts"),
            pc: pc_from_row(row),
        })
        .collect())
}

/// Summary row for the fleet list.

#[derive(Debug, Clone)]
pub struct PcSummary {
    /// Base record.
    pub pc: PcRecord,
    /// Count of peripherals currently attached.
    pub devices_present: i64,
    /// Count of unresolved alerts.
    pub open_alerts: i64,
}

/// A recent event joined with its device name.
#[derive(Debug, Clone)]
pub struct EventRecord {
    /// Identifier.
    pub id: Uuid,
    /// Kind code.
    pub kind: String,
    /// Device name, when the event concerns one.
    pub device_name: Option<String>,
    /// When it occurred.
    pub occurred_at: OffsetDateTime,
}

/// Lists recent events for one PC.
pub async fn recent_events(
    pool: &PgPool,
    pc_id: PcId,
    limit: i64,
) -> anyhow::Result<Vec<EventRecord>> {
    let rows = sqlx::query(
        "SELECT e.id, e.kind, d.name AS device_name, e.occurred_at \
         FROM device_events e LEFT JOIN devices d ON d.id = e.device_id \
         WHERE e.pc_id = $1 ORDER BY e.occurred_at DESC LIMIT $2",
    )
    .bind(pc_id.as_uuid())
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| EventRecord {
            id: row.get("id"),
            kind: row.get("kind"),
            device_name: row.get("device_name"),
            occurred_at: row.get("occurred_at"),
        })
        .collect())
}

/// Fleet-wide counters for the overview panel.
#[derive(Debug, Clone, Copy)]
pub struct Overview {
    /// PCs currently online.
    pub online: i64,
    /// PCs currently offline or never seen.
    pub offline: i64,
    /// Peripherals currently attached.
    pub devices_present: i64,
    /// Unresolved alerts.
    pub open_alerts: i64,
    /// Unresolved alerts of critical severity.
    pub critical_alerts: i64,
    /// Events received in the last 24 hours.
    pub events_24h: i64,
}

/// Computes the overview counters in a single round trip.
pub async fn overview(pool: &PgPool) -> anyhow::Result<Overview> {
    let row = sqlx::query(
        "SELECT \
            (SELECT count(*) FROM pcs WHERE status = 'online') AS online, \
            (SELECT count(*) FROM pcs WHERE status <> 'online') AS offline, \
            (SELECT count(*) FROM devices WHERE present) AS devices_present, \
            (SELECT count(*) FROM alerts WHERE state <> 'resolved') AS open_alerts, \
            (SELECT count(*) FROM alerts WHERE state <> 'resolved' AND severity = 'critical') AS critical_alerts, \
            (SELECT count(*) FROM device_events WHERE received_at > now() - interval '24 hours') AS events_24h",
    )
    .fetch_one(pool)
    .await?;
    Ok(Overview {
        online: row.get("online"),
        offline: row.get("offline"),
        devices_present: row.get("devices_present"),
        open_alerts: row.get("open_alerts"),
        critical_alerts: row.get("critical_alerts"),
        events_24h: row.get("events_24h"),
    })
}

/// Enrols a PC in one atomic step.
///
/// Consuming the token and inserting the PC must either both happen or neither.
/// Without the transaction, a crash between the two loses the token while
/// leaving no PC record, and the operator has to mint a new one with no
/// explanation of why.
///
/// # Errors
///
/// Returns `Ok(None)` when the token is unknown, expired or already used.
pub async fn enroll_pc(
    pool: &PgPool,
    token_hash: &[u8],
    name: &str,
    os_version: &str,
    agent_version: &str,
    credential_hash: &[u8],
) -> anyhow::Result<Option<PcId>> {
    let mut tx = pool.begin().await?;
    let pc_id = PcId::new();

    // Claim the token first, then point it at the PC once that row exists.
    // Setting used_by_pc here would violate its foreign key, because the PC
    // it references is inserted two statements later.
    let consumed = sqlx::query(
        "UPDATE enrollment_tokens SET used_at = now() \
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now() \
         RETURNING id",
    )
    .bind(token_hash)
    .fetch_optional(&mut *tx)
    .await?;

    if consumed.is_none() {
        tx.rollback().await?;
        return Ok(None);
    }

    sqlx::query(
        "INSERT INTO pcs (id, name, os_version, agent_version, credential_hash, status, last_seen_at) \
         VALUES ($1, $2, $3, $4, $5, 'online', now())",
    )
    .bind(pc_id.as_uuid())
    .bind(name)
    .bind(os_version)
    .bind(agent_version)
    .bind(credential_hash)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE enrollment_tokens SET used_by_pc = $2 WHERE token_hash = $1")
        .bind(token_hash)
        .bind(pc_id.as_uuid())
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(Some(pc_id))
}

/// An operator row for the administration screen.
#[derive(Debug, Clone)]
pub struct UserSummary {
    /// Identifier.
    pub id: UserId,
    /// Email address.
    pub email: String,
    /// Display name.
    pub display_name: String,
    /// Role.
    pub role: Role,
    /// Whether the account may authenticate.
    pub is_active: bool,
    /// When created.
    pub created_at: OffsetDateTime,
    /// Last successful login.
    pub last_login_at: Option<OffsetDateTime>,
}

/// Lists operators.
pub async fn list_users(pool: &PgPool) -> anyhow::Result<Vec<UserSummary>> {
    let rows = sqlx::query(
        "SELECT id, email, display_name, role, is_active, created_at, last_login_at \
         FROM users ORDER BY created_at ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| UserSummary {
            id: UserId::from_uuid(row.get("id")),
            email: row.get("email"),
            display_name: row.get("display_name"),
            role: role_from_code(row.get::<String, _>("role").as_str()),
            is_active: row.get("is_active"),
            created_at: row.get("created_at"),
            last_login_at: row.get("last_login_at"),
        })
        .collect())
}

/// Replaces an operator's password hash and revokes every other session.
///
/// The password update and session deletion share one transaction: a password
/// change must not leave a stolen session alive if the second statement fails,
/// and a failed update must not sign the operator out of their other tabs for
/// nothing. The session that made the change is kept so the operator is not
/// immediately thrown back to the login screen.
///
/// Returns how many other sessions were removed.
pub async fn update_password_and_revoke_other_sessions(
    pool: &PgPool,
    user_id: UserId,
    password_hash: &str,
    keep_session: SessionId,
) -> anyhow::Result<u64> {
    let mut transaction = pool.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = now() WHERE id = $1")
        .bind(user_id.as_uuid())
        .bind(password_hash)
        .execute(&mut *transaction)
        .await?;
    let revoked = sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id <> $2")
        .bind(user_id.as_uuid())
        .bind(keep_session.as_uuid())
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(revoked.rows_affected())
}

/// Activates or deactivates an operator.
///
/// Deactivation also revokes every live session, so an operator who is disabled
/// stops acting immediately rather than when their cookie happens to expire.
pub async fn set_user_active(pool: &PgPool, user_id: UserId, active: bool) -> anyhow::Result<bool> {
    let result = sqlx::query("UPDATE users SET is_active = $2, updated_at = now() WHERE id = $1")
        .bind(user_id.as_uuid())
        .bind(active)
        .execute(pool)
        .await?;
    if result.rows_affected() == 1 && !active {
        delete_sessions_for_user(pool, user_id).await?;
    }
    Ok(result.rows_affected() == 1)
}

/// Refreshes liveness for a PC without touching its version data.
///
/// Kept separate from `touch_pc` because the credential check does not know the
/// agent's reported version, and overwriting it with a placeholder would
/// silently corrupt the fleet inventory.
///
/// # Errors
///
/// Propagates database failures.
pub async fn mark_seen(pool: &PgPool, pc_id: PcId) -> anyhow::Result<()> {
    sqlx::query("UPDATE pcs SET last_seen_at = now(), status = 'online' WHERE id = $1")
        .bind(pc_id.as_uuid())
        .execute(pool)
        .await?;
    Ok(())
}

/// Counts disconnections of one device within a window.
pub async fn count_recent_disconnects(
    pool: &PgPool,
    device_id: DeviceId,
    within_minutes: i32,
) -> anyhow::Result<i64> {
    // make_interval resolves its named arguments by type, so the count must be
    // bound as an integer; a float binding makes PostgreSQL pick a signature
    // that does not exist and fail at execution time.
    let row = sqlx::query(
        "SELECT count(*) AS n FROM device_events \
         WHERE device_id = $1 AND kind = 'device_disconnected' \
           AND occurred_at > now() - make_interval(mins => $2::int)",
    )
    .bind(device_id.as_uuid())
    .bind(within_minutes)
    .fetch_one(pool)
    .await?;
    Ok(row.get::<i64, _>("n"))
}

/// Returns the stored evidence tier for a device row.
#[must_use]
pub fn evidence_tier(code: &str) -> IdentityTier {
    tier_from_code(code)
}

// ---------------------------------------------------------------------------
// Alert engine (Stage 06)
// ---------------------------------------------------------------------------

/// A rule's stored policy.
///
/// The engine reads these rows instead of holding severities in code, so a venue
/// can make a rule quieter or louder without a rebuild (D-035).
#[derive(Debug, Clone)]
pub struct AlertRuleRecord {
    /// Rule kind, matching [`krida_core::alert::AlertKind::code`].
    pub kind: String,
    /// Severity code applied when the rule fires outside a customer session.
    pub severity: String,
    /// Severity code applied when the rule fires during a live customer session.
    pub session_severity: String,
    /// Seconds a removal must persist before its alert is raised.
    pub verification_secs: i32,
    /// Seconds after the previous alert in which the same cause is not re-raised.
    pub cooldown_secs: i32,
    /// Whether the rule may fire at all.
    pub enabled: bool,
    /// When the policy last changed.
    pub updated_at: OffsetDateTime,
}

impl AlertRuleRecord {
    /// The severity this rule applies in the given session context.
    ///
    /// Every alert creation path goes through this choice so the severity and
    /// the `session_id` linked to the alert can never disagree about context.
    #[must_use]
    pub fn severity_for(&self, in_session: bool) -> &str {
        if in_session {
            &self.session_severity
        } else {
            &self.severity
        }
    }
}

/// Parses a rule row.
fn alert_rule_from_row(row: &PgRow) -> AlertRuleRecord {
    AlertRuleRecord {
        kind: row.get("kind"),
        severity: row.get("severity"),
        session_severity: row.get("session_severity"),
        verification_secs: row.get("verification_secs"),
        cooldown_secs: row.get("cooldown_secs"),
        enabled: row.get("enabled"),
        updated_at: row.get("updated_at"),
    }
}

/// Lists every rule, in a stable order.
pub async fn list_alert_rules(pool: &PgPool) -> anyhow::Result<Vec<AlertRuleRecord>> {
    let rows = sqlx::query(
        "SELECT kind, severity, session_severity, verification_secs, cooldown_secs, enabled, \
                updated_at FROM alert_rules ORDER BY kind ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(alert_rule_from_row).collect())
}

/// Fetches one rule.
pub async fn alert_rule(pool: &PgPool, kind: &str) -> anyhow::Result<Option<AlertRuleRecord>> {
    let row = sqlx::query(
        "SELECT kind, severity, session_severity, verification_secs, cooldown_secs, enabled, \
                updated_at FROM alert_rules WHERE kind = $1",
    )
    .bind(kind)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(alert_rule_from_row))
}

/// A partial change to a rule. `None` leaves the stored value alone.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlertRuleUpdate<'a> {
    /// New severity code outside a customer session.
    pub severity: Option<&'a str>,
    /// New severity code during a live customer session.
    pub session_severity: Option<&'a str>,
    /// New verification window.
    pub verification_secs: Option<i32>,
    /// New cooldown.
    pub cooldown_secs: Option<i32>,
    /// New enabled flag.
    pub enabled: Option<bool>,
    /// Operator making the change.
    pub actor: Option<UserId>,
}

/// Applies a partial rule change.
pub async fn update_alert_rule(
    pool: &PgPool,
    kind: &str,
    update: AlertRuleUpdate<'_>,
) -> anyhow::Result<Option<AlertRuleRecord>> {
    let row = sqlx::query(
        "UPDATE alert_rules SET \
             severity = COALESCE($2::text, severity), \
             session_severity = COALESCE($3::text, session_severity), \
             verification_secs = COALESCE($4::int, verification_secs), \
             cooldown_secs = COALESCE($5::int, cooldown_secs), \
             enabled = COALESCE($6::boolean, enabled), \
             updated_at = now(), \
             updated_by = $7 \
         WHERE kind = $1 \
         RETURNING kind, severity, session_severity, verification_secs, cooldown_secs, enabled, \
                   updated_at",
    )
    .bind(kind)
    .bind(update.severity)
    .bind(update.session_severity)
    .bind(update.verification_secs)
    .bind(update.cooldown_secs)
    .bind(update.enabled)
    .bind(update.actor.map(UserId::as_uuid))
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(alert_rule_from_row))
}

/// A device the server has seen disappear and has not seen return.
#[derive(Debug, Clone)]
pub struct AbsentDevice {
    /// The PC that lost the device.
    pub pc_id: PcId,
    /// The device.
    pub device_id: DeviceId,
    /// Display name.
    pub name: String,
    /// Category code.
    pub category: String,
    /// When the absence was first observed.
    pub absent_since: OffsetDateTime,
    /// Whether a hub on the same PC disappeared at the same moment.
    ///
    /// True means the absence is explained by the hub and must not raise its own
    /// alert, which is what turns ten rows into one when a powered hub is
    /// unplugged.
    pub hub_correlated: bool,
}

/// Lists devices whose absence is older than `secs`.
///
/// The correlation window is deliberately narrow: a hub and its children are
/// reported by the operating system within the same notification burst, and a
/// ten-second allowance accommodates a batch boundary without swallowing an
/// unrelated removal that happened to follow.
pub async fn devices_absent_for(pool: &PgPool, secs: i32) -> anyhow::Result<Vec<AbsentDevice>> {
    let rows = sqlx::query(
        "SELECT d.id, d.pc_id, d.name, d.category, d.absent_since, \
                EXISTS ( \
                    SELECT 1 FROM devices h \
                    WHERE h.pc_id = d.pc_id \
                      AND h.id <> d.id \
                      AND h.category = 'hub' \
                      AND h.present = false \
                      AND h.absent_since BETWEEN d.absent_since - interval '10 seconds' \
                                             AND d.absent_since + interval '10 seconds' \
                ) AS hub_correlated \
         FROM devices d \
         WHERE d.present = false \
           AND d.absent_since IS NOT NULL \
           AND d.absent_since <= now() - make_interval(secs => $1::int) \
         ORDER BY d.absent_since ASC \
         LIMIT 500",
    )
    .bind(secs)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| AbsentDevice {
            pc_id: PcId::from_uuid(row.get("pc_id")),
            device_id: DeviceId::from_uuid(row.get("id")),
            name: row.get("name"),
            category: row.get("category"),
            absent_since: row.get("absent_since"),
            hub_correlated: row.get("hub_correlated"),
        })
        .collect())
}

/// The most recent disconnect event for a device, if one was recorded.
pub async fn latest_disconnect_event(
    pool: &PgPool,
    device_id: DeviceId,
) -> anyhow::Result<Option<EventId>> {
    let row = sqlx::query(
        "SELECT id FROM device_events \
         WHERE device_id = $1 AND kind = 'device_disconnected' \
         ORDER BY occurred_at DESC, id DESC LIMIT 1",
    )
    .bind(device_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| EventId::from_uuid(row.get("id"))))
}

/// Raises an alert linked to the event that justified it.
///
/// Returns `None` when an unresolved alert with the same dedupe key exists, which
/// is the per-cause deduplication the partial unique index enforces.
#[allow(clippy::too_many_arguments)]
pub async fn create_alert_with_evidence(
    pool: &PgPool,
    pc_id: PcId,
    device_id: Option<DeviceId>,
    session_id: Option<CustomerSessionId>,
    kind: &str,
    severity: &str,
    detail: &str,
    dedupe_key: Option<&str>,
    event_id: Option<EventId>,
) -> anyhow::Result<Option<AlertId>> {
    let row = sqlx::query(
        "INSERT INTO alerts \
             (id, pc_id, device_id, session_id, kind, severity, state, detail, dedupe_key, event_id) \
         VALUES ($1, $2, $3, $4, $5, $6, 'open', $7, $8, $9) \
         ON CONFLICT (dedupe_key) WHERE state <> 'resolved' AND dedupe_key IS NOT NULL DO NOTHING \
         RETURNING id",
    )
    .bind(AlertId::new().as_uuid())
    .bind(pc_id.as_uuid())
    .bind(device_id.map(DeviceId::as_uuid))
    .bind(session_id.map(CustomerSessionId::as_uuid))
    .bind(kind)
    .bind(severity)
    .bind(detail)
    .bind(dedupe_key)
    .bind(event_id.map(EventId::as_uuid))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| AlertId::from_uuid(row.get("id"))))
}

/// Raises an alert that records the customer session it happened during.
///
/// Unlike [`create_alert_with_evidence`], this path links no device event: the
/// session layer's alerts are justified by the desk check or the policy sweep,
/// not by a single stored event. The caller chooses the session-scoped severity
/// before calling so the rule read and the alert row agree.
#[allow(clippy::too_many_arguments)]
pub async fn create_session_alert(
    pool: &PgPool,
    pc_id: PcId,
    session_id: CustomerSessionId,
    kind: &str,
    severity: &str,
    detail: &str,
    dedupe_key: &str,
) -> anyhow::Result<Option<AlertId>> {
    let row = sqlx::query(
        "INSERT INTO alerts \
             (id, pc_id, session_id, kind, severity, state, detail, dedupe_key) \
         VALUES ($1, $2, $3, $4, $5, 'open', $6, $7) \
         ON CONFLICT (dedupe_key) WHERE state <> 'resolved' AND dedupe_key IS NOT NULL DO NOTHING \
         RETURNING id",
    )
    .bind(AlertId::new().as_uuid())
    .bind(pc_id.as_uuid())
    .bind(session_id.as_uuid())
    .bind(kind)
    .bind(severity)
    .bind(detail)
    .bind(dedupe_key)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| AlertId::from_uuid(row.get("id"))))
}

/// Alerts raised while one session was running, newest first.
pub async fn alerts_for_session(
    pool: &PgPool,
    session_id: CustomerSessionId,
    limit: i64,
) -> anyhow::Result<Vec<AlertRecord>> {
    let rows = sqlx::query(
        "SELECT a.id, a.pc_id, p.name AS pc_name, a.device_id, a.kind, a.severity, a.state, \
                a.detail, a.event_id, a.created_at, a.updated_at \
         FROM alerts a JOIN pcs p ON p.id = a.pc_id \
         WHERE a.session_id = $1 \
         ORDER BY a.created_at DESC, a.id DESC LIMIT $2",
    )
    .bind(session_id.as_uuid())
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(alert_record_from_row).collect())
}

/// Whether an alert with this dedupe key was raised recently.
///
/// Cooldown is measured from the alert's creation, not its resolution: a device
/// that is unplugged, reattached and unplugged again within the window is still
/// one incident as far as the operator's night is concerned (D-037).
pub async fn alert_raised_within(
    pool: &PgPool,
    dedupe_key: &str,
    cooldown_secs: i32,
) -> anyhow::Result<bool> {
    let row = sqlx::query(
        "SELECT EXISTS ( \
             SELECT 1 FROM alerts \
             WHERE dedupe_key = $1 \
               AND created_at > now() - make_interval(secs => $2::int) \
         ) AS recent",
    )
    .bind(dedupe_key)
    .bind(cooldown_secs)
    .fetch_one(pool)
    .await?;
    Ok(row.get("recent"))
}

/// The previous PC that held a device with this stable key.
///
/// Returns the PC and its display name when another machine saw the same key
/// recently, which is what makes "this mouse came from PC-07" a fact rather than
/// a guess.
pub async fn previous_holder(
    pool: &PgPool,
    pc_id: PcId,
    stable_key: &str,
    within_hours: i32,
) -> anyhow::Result<Option<(PcId, String)>> {
    let row = sqlx::query(
        "SELECT d.pc_id, p.name \
         FROM devices d JOIN pcs p ON p.id = d.pc_id \
         WHERE d.stable_key = $1 \
           AND d.pc_id <> $2 \
           AND d.last_seen > now() - make_interval(hours => $3::int) \
         ORDER BY d.last_seen DESC LIMIT 1",
    )
    .bind(stable_key)
    .bind(pc_id.as_uuid())
    .bind(within_hours)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| (PcId::from_uuid(row.get("pc_id")), row.get("name"))))
}

/// One entry in an alert's state history.
#[derive(Debug, Clone)]
pub struct AlertTransitionRecord {
    /// Previous state code.
    pub from_state: String,
    /// New state code.
    pub to_state: String,
    /// `user`, `agent` or `system`.
    pub actor_kind: String,
    /// Operator identifier when a person made the change.
    pub actor_user_id: Option<UserId>,
    /// Operator display name, when known.
    pub actor_name: Option<String>,
    /// Why the change was made.
    pub reason: String,
    /// When it happened.
    pub created_at: OffsetDateTime,
}

/// Reads an alert's state history, oldest first.
pub async fn alert_transitions(
    pool: &PgPool,
    alert_id: AlertId,
) -> anyhow::Result<Vec<AlertTransitionRecord>> {
    let rows = sqlx::query(
        "SELECT t.from_state, t.to_state, t.actor_kind, t.actor_user_id, u.display_name AS actor_name, \
                t.reason, t.created_at \
         FROM alert_transitions t LEFT JOIN users u ON u.id = t.actor_user_id \
         WHERE t.alert_id = $1 ORDER BY t.created_at ASC, t.id ASC",
    )
    .bind(alert_id.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| AlertTransitionRecord {
            from_state: row.get("from_state"),
            to_state: row.get("to_state"),
            actor_kind: row.get("actor_kind"),
            actor_user_id: row
                .get::<Option<Uuid>, _>("actor_user_id")
                .map(UserId::from_uuid),
            actor_name: row.get("actor_name"),
            reason: row.get("reason"),
            created_at: row.get("created_at"),
        })
        .collect())
}

/// What happened when a transition was attempted.
///
/// The three cases are reported separately because they are three different
/// answers: a missing alert is a `404`, an alert that cannot move that way is a
/// `409`, and a move that happened is a `200`. Collapsing them into a boolean
/// would force the handler to guess, and guessing produces a conflict message
/// for an identifier that does not exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionOutcome {
    /// The alert moved; the previous state is reported so the response can show
    /// where it came from.
    Applied {
        /// State the alert was in before the move.
        from: AlertState,
    },
    /// No alert has that identifier.
    Missing,
    /// The alert exists but the move is not permitted from its current state.
    Illegal {
        /// State that refused the move.
        from: AlertState,
    },
}

/// Moves an alert to `next`, recording the actor and the reason.
///
/// The check reads the current state inside the same transaction that writes, so
/// two operators acting at once cannot both claim a legal move.
pub async fn transition_alert_with_reason(
    pool: &PgPool,
    alert_id: AlertId,
    next: AlertState,
    actor_kind: &str,
    actor: Option<UserId>,
    reason: &str,
) -> anyhow::Result<TransitionOutcome> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query("SELECT state FROM alerts WHERE id = $1 FOR UPDATE")
        .bind(alert_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Ok(TransitionOutcome::Missing);
    };
    let current_code: String = row.get("state");
    let Some(current) = AlertState::from_code(&current_code) else {
        tx.rollback().await?;
        anyhow::bail!("alert {alert_id} has unknown state {current_code:?}");
    };
    if !current.can_transition_to(next) {
        tx.rollback().await?;
        return Ok(TransitionOutcome::Illegal { from: current });
    }

    sqlx::query(
        "UPDATE alerts SET state = $2, updated_at = now(), \
             acknowledged_by = CASE WHEN $2 = 'acknowledged' THEN $3 ELSE acknowledged_by END, \
             resolved_by = CASE WHEN $2 = 'resolved' THEN $3 ELSE resolved_by END \
         WHERE id = $1",
    )
    .bind(alert_id.as_uuid())
    .bind(next.code())
    .bind(actor.map(UserId::as_uuid))
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO alert_transitions (id, alert_id, from_state, to_state, actor_kind, actor_user_id, reason) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(alert_id.as_uuid())
    .bind(current.code())
    .bind(next.code())
    .bind(actor_kind)
    .bind(actor.map(UserId::as_uuid))
    .bind(reason.trim())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(TransitionOutcome::Applied { from: current })
}

/// Resolves every open alert with this dedupe key, as the engine does when a
/// device returns or a PC starts reporting again.
///
/// The transition is recorded with actor `system` and the engine's reason, so the
/// history shows that nobody acknowledged it and why it closed. The identifiers
/// are returned so the caller can audit each resolution: a transition row is the
/// alert's own history, and the audit trail is the venue's.
pub async fn auto_resolve_by_dedupe(
    pool: &PgPool,
    dedupe_key: &str,
    reason: &str,
) -> anyhow::Result<Vec<AlertId>> {
    let rows = sqlx::query(
        "WITH target AS ( \
             SELECT id, state FROM alerts \
             WHERE dedupe_key = $1 AND state <> 'resolved' \
             FOR UPDATE \
         ), updated AS ( \
             UPDATE alerts SET state = 'resolved', updated_at = now() \
             FROM target WHERE alerts.id = target.id \
             RETURNING alerts.id, target.state AS from_state \
         ), logged AS ( \
             INSERT INTO alert_transitions (id, alert_id, from_state, to_state, actor_kind, reason) \
             SELECT gen_random_uuid(), id, from_state, 'resolved', 'system', $2 FROM updated \
         ) \
         SELECT id FROM updated",
    )
    .bind(dedupe_key)
    .bind(reason)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| AlertId::from_uuid(row.get("id")))
        .collect())
}

/// Resolves open `pc_offline` alerts for PCs that are reporting again.
///
/// Driven by the sweep rather than by the heartbeat handler so there is one code
/// path for "the PC came back", whether it came back through a heartbeat or an
/// event batch.
pub async fn resolve_offline_alerts(pool: &PgPool) -> anyhow::Result<Vec<AlertId>> {
    let rows = sqlx::query(
        "WITH target AS ( \
             SELECT a.id, a.state FROM alerts a \
             WHERE a.kind = 'pc_offline' AND a.state <> 'resolved' \
               AND EXISTS (SELECT 1 FROM pcs p WHERE p.id = a.pc_id AND p.status = 'online') \
             FOR UPDATE \
         ), updated AS ( \
             UPDATE alerts SET state = 'resolved', updated_at = now() \
             FROM target WHERE alerts.id = target.id \
             RETURNING alerts.id, target.state AS from_state \
         ), logged AS ( \
             INSERT INTO alert_transitions (id, alert_id, from_state, to_state, actor_kind, reason) \
             SELECT gen_random_uuid(), id, from_state, 'resolved', 'system', 'the PC reported again' \
             FROM updated \
         ) \
         SELECT id FROM updated",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| AlertId::from_uuid(row.get("id")))
        .collect())
}

/// Lists live alerts of one kind with their device, for the sweep's settle check.
pub async fn live_alerts_of_kind(
    pool: &PgPool,
    kind: &str,
) -> anyhow::Result<Vec<(AlertId, Option<DeviceId>)>> {
    let rows = sqlx::query(
        "SELECT id, device_id FROM alerts WHERE kind = $1 AND state <> 'resolved' \
         ORDER BY created_at ASC",
    )
    .bind(kind)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| {
            (
                AlertId::from_uuid(row.get("id")),
                row.get::<Option<Uuid>, _>("device_id")
                    .map(DeviceId::from_uuid),
            )
        })
        .collect())
}

/// Filters for the event history.
#[derive(Debug, Clone, Copy, Default)]
pub struct EventFilter<'a> {
    /// Restrict to one PC.
    pub pc_id: Option<PcId>,
    /// Restrict to one event kind code.
    pub kind: Option<&'a str>,
    /// Inclusive lower bound on `occurred_at`.
    pub since: Option<OffsetDateTime>,
    /// Inclusive upper bound on `occurred_at`.
    pub until: Option<OffsetDateTime>,
    /// Free text matched against the PC name, the event kind and the payload.
    pub q: Option<&'a str>,
    /// Keyset cursor: return events strictly older than this pair.
    pub before: Option<(OffsetDateTime, EventId)>,
    /// Maximum rows.
    pub limit: i64,
}

/// One event as the history endpoint returns it.
///
/// Named `HistoryEvent` rather than `EventRecord` because the per-PC panel has an
/// older, narrower row of the same shape; two types with one name invites the
/// wrong one being imported.
#[derive(Debug, Clone)]
pub struct HistoryEvent {
    /// Event identifier.
    pub id: EventId,
    /// PC the event happened on.
    pub pc_id: PcId,
    /// PC display name.
    pub pc_name: String,
    /// Device concerned, if any.
    pub device_id: Option<DeviceId>,
    /// Event kind code.
    pub kind: String,
    /// When the agent says it happened.
    pub occurred_at: OffsetDateTime,
    /// When the server stored it.
    pub received_at: OffsetDateTime,
    /// The agent's full report, retained as evidence.
    pub payload: serde_json::Value,
}

/// Lists events newest first, paging by `(occurred_at, id)`.
///
/// The pair rather than the timestamp alone, because a batch routinely carries
/// several events in the same millisecond and a cursor on time alone would skip
/// or repeat them.
pub async fn list_events(
    pool: &PgPool,
    filter: EventFilter<'_>,
) -> anyhow::Result<Vec<HistoryEvent>> {
    let (before_at, before_id) = match filter.before {
        Some((at, id)) => (Some(at), Some(id.as_uuid())),
        None => (None, None),
    };
    let rows = sqlx::query(
        "SELECT e.id, e.pc_id, p.name AS pc_name, e.device_id, e.kind, e.occurred_at, \
                e.received_at, e.payload \
         FROM device_events e JOIN pcs p ON p.id = e.pc_id \
         WHERE ($1::uuid IS NULL OR e.pc_id = $1) \
           AND ($2::text IS NULL OR e.kind = $2) \
           AND ($3::timestamptz IS NULL OR e.occurred_at >= $3) \
           AND ($4::timestamptz IS NULL OR e.occurred_at <= $4) \
           AND ($7::text IS NULL OR p.name ILIKE $7 ESCAPE '\\' \
                OR e.kind ILIKE $7 ESCAPE '\\' OR e.payload::text ILIKE $7 ESCAPE '\\') \
           AND ($5::timestamptz IS NULL OR (e.occurred_at, e.id) < ($5, $6)) \
         ORDER BY e.occurred_at DESC, e.id DESC \
         LIMIT $8",
    )
    .bind(filter.pc_id.map(PcId::as_uuid))
    .bind(filter.kind)
    .bind(filter.since)
    .bind(filter.until)
    .bind(before_at)
    .bind(before_id)
    .bind(search_pattern(filter.q))
    .bind(filter.limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(event_record_from_row).collect())
}

/// Oldest and newest event, for the retention indicator.
pub async fn event_range(
    pool: &PgPool,
) -> anyhow::Result<(Option<OffsetDateTime>, Option<OffsetDateTime>)> {
    let row = sqlx::query(
        "SELECT min(occurred_at) AS oldest, max(occurred_at) AS newest FROM device_events",
    )
    .fetch_one(pool)
    .await?;
    Ok((row.get("oldest"), row.get("newest")))
}

/// Reads one event by identifier, for the alert detail's evidence chain.
pub async fn event_by_id(pool: &PgPool, event_id: EventId) -> anyhow::Result<Option<HistoryEvent>> {
    let row = sqlx::query(
        "SELECT e.id, e.pc_id, p.name AS pc_name, e.device_id, e.kind, e.occurred_at, \
                e.received_at, e.payload \
         FROM device_events e JOIN pcs p ON p.id = e.pc_id \
         WHERE e.id = $1",
    )
    .bind(event_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(event_record_from_row))
}

/// Parses an event row; one definition for list and detail.
fn event_record_from_row(row: &PgRow) -> HistoryEvent {
    HistoryEvent {
        id: EventId::from_uuid(row.get("id")),
        pc_id: PcId::from_uuid(row.get("pc_id")),
        pc_name: row.get("pc_name"),
        device_id: row
            .get::<Option<Uuid>, _>("device_id")
            .map(DeviceId::from_uuid),
        kind: row.get("kind"),
        occurred_at: row.get("occurred_at"),
        received_at: row.get("received_at"),
        payload: row.get("payload"),
    }
}

/// Stores one host sample, ignoring a duplicate of a sample already held.
///
/// The agent sends its most recent sample on every heartbeat, so the same
/// `(pc, sampled_at)` arrives several times before the sampler takes the next
/// one. Returning `false` rather than raising means the heartbeat is still a
/// success; the point was simply already recorded.
///
/// # Errors
///
/// Propagates database failures.
pub async fn insert_host_sample(
    pool: &PgPool,
    pc_id: PcId,
    sample: &HealthSample,
) -> anyhow::Result<bool> {
    // Every value was validated against its physical domain by
    // `HealthSample::validate` before this call; the fallback only keeps a
    // hypothetical out-of-range value from wrapping into a negative bigint.
    let bytes = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
    let result = sqlx::query(
        "INSERT INTO host_samples (pc_id, sampled_at, cpu_percent, memory_used_bytes, \
                memory_total_bytes, disk_available_bytes, disk_total_bytes) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (pc_id, sampled_at) DO NOTHING",
    )
    .bind(pc_id.as_uuid())
    .bind(sample.sampled_at)
    .bind(sample.cpu_percent)
    .bind(bytes(sample.memory_used_bytes))
    .bind(bytes(sample.memory_total_bytes))
    .bind(bytes(sample.disk_available_bytes))
    .bind(bytes(sample.disk_total_bytes))
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// One bucket of the health series.
#[derive(Debug, Clone)]
pub struct HealthPoint {
    /// Start of the bucket.
    pub at: OffsetDateTime,
    /// Samples in the bucket; zero means no agent reported and the chart must
    /// draw a gap rather than a line through it.
    pub samples: i64,
    /// Mean CPU utilisation, or `None` when the bucket is empty.
    pub cpu_percent: Option<f64>,
    /// Mean memory in use as a percentage of installed memory.
    pub memory_used_percent: Option<f64>,
    /// Mean free disk space as a percentage of total capacity.
    pub disk_free_percent: Option<f64>,
}

/// Reads a PC's health series, one row per bucket in `from..to`.
///
/// The server does the bucketing (`D-047`): the browser receives at most ~170
/// points regardless of how many raw samples the range covers, and an empty
/// bucket is returned as a row with `samples = 0` so the chart can leave a gap
/// instead of interpolating across an outage.
///
/// # Errors
///
/// Propagates database failures.
pub async fn host_series(
    pool: &PgPool,
    pc_id: PcId,
    from: OffsetDateTime,
    to: OffsetDateTime,
    step_secs: i64,
) -> anyhow::Result<Vec<HealthPoint>> {
    let rows = sqlx::query(
        "WITH buckets AS ( \
             SELECT generate_series($2::timestamptz, \
                    $3::timestamptz - ($4::bigint * interval '1 second'), \
                    $4::bigint * interval '1 second') AS bucket \
         ) \
         SELECT b.bucket AS at, count(s.pc_id)::bigint AS samples, \
                avg(s.cpu_percent)::float8 AS cpu_percent, \
                CASE WHEN coalesce(sum(s.memory_total_bytes), 0) > 0 \
                     THEN sum(s.memory_used_bytes)::float8 \
                          / sum(s.memory_total_bytes)::float8 * 100.0 END AS memory_used_percent, \
                CASE WHEN coalesce(sum(s.disk_total_bytes), 0) > 0 \
                     THEN sum(s.disk_available_bytes)::float8 \
                          / sum(s.disk_total_bytes)::float8 * 100.0 END AS disk_free_percent \
         FROM buckets b \
         LEFT JOIN host_samples s \
                ON s.pc_id = $1 \
               AND s.sampled_at >= b.bucket \
               AND s.sampled_at < b.bucket + ($4::bigint * interval '1 second') \
         GROUP BY b.bucket \
         ORDER BY b.bucket ASC",
    )
    .bind(pc_id.as_uuid())
    .bind(from)
    .bind(to)
    .bind(step_secs)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| HealthPoint {
            at: row.get("at"),
            samples: row.get("samples"),
            cpu_percent: row.get("cpu_percent"),
            memory_used_percent: row.get("memory_used_percent"),
            disk_free_percent: row.get("disk_free_percent"),
        })
        .collect())
}

/// Oldest and newest sample held for a PC, for the retention indicator.
///
/// # Errors
///
/// Propagates database failures.
pub async fn host_sample_range(
    pool: &PgPool,
    pc_id: PcId,
) -> anyhow::Result<(Option<OffsetDateTime>, Option<OffsetDateTime>)> {
    let row = sqlx::query(
        "SELECT min(sampled_at) AS oldest, max(sampled_at) AS newest \
         FROM host_samples WHERE pc_id = $1",
    )
    .bind(pc_id.as_uuid())
    .fetch_one(pool)
    .await?;
    Ok((row.get("oldest"), row.get("newest")))
}

/// Deletes event history older than the retention window.
///
/// # Errors
///
/// Propagates database failures.
pub async fn purge_events(pool: &PgPool, before: OffsetDateTime) -> anyhow::Result<u64> {
    let result = sqlx::query("DELETE FROM device_events WHERE occurred_at < $1")
        .bind(before)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

/// Deletes host samples older than the retention window.
///
/// # Errors
///
/// Propagates database failures.
pub async fn purge_host_samples(pool: &PgPool, before: OffsetDateTime) -> anyhow::Result<u64> {
    let result = sqlx::query("DELETE FROM host_samples WHERE sampled_at < $1")
        .bind(before)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

// --- Customer sessions (stage 10) -----------------------------------------
//
// A session is a rental, not a login: a customer label, one PC and two moments.
// The queries here are the only place that reads or writes those rows.

/// One customer session with the context the dashboard shows.
#[derive(Debug, Clone)]
pub struct CustomerSessionRecord {
    /// Identifier.
    pub id: CustomerSessionId,
    /// The rented PC.
    pub pc_id: PcId,
    /// That PC's name.
    pub pc_name: String,
    /// The front desk's label for the customer.
    pub customer: String,
    /// When it started.
    pub started_at: OffsetDateTime,
    /// When it was booked to end.
    pub planned_end_at: Option<OffsetDateTime>,
    /// When it ended.
    pub ended_at: Option<OffsetDateTime>,
    /// Why it ended.
    pub end_reason: Option<String>,
    /// The operator's note on why it ended.
    pub end_note: Option<String>,
    /// When the policy warned.
    pub warned_at: Option<OffsetDateTime>,
    /// When the policy escalated.
    pub escalated_at: Option<OffsetDateTime>,
}

/// Filters and paging for the session list.
#[derive(Debug, Clone, Copy)]
pub struct SessionFilter<'a> {
    /// `active` or `ended`.
    pub state: Option<&'a str>,
    /// Restrict to one PC.
    pub pc_id: Option<PcId>,
    /// Case-insensitive substring of the customer label.
    pub customer: Option<&'a str>,
    /// Rows per page.
    pub limit: i64,
    /// Rows to skip.
    pub offset: i64,
}

impl Default for SessionFilter<'_> {
    fn default() -> Self {
        Self {
            state: None,
            pc_id: None,
            customer: None,
            limit: 50,
            offset: 0,
        }
    }
}

/// One registered asset as it stood at a session boundary.
#[derive(Debug, Clone)]
pub struct SessionEquipmentRecord {
    /// The asset.
    pub asset_id: AssetId,
    /// The label at the moment of the check.
    pub label: String,
    /// `verified` or `missing`.
    pub state: String,
    /// When the check ran.
    pub checked_at: OffsetDateTime,
}

/// Totals for the session list header.
#[derive(Debug, Clone, Copy, Default)]
pub struct SessionSummary {
    /// Every session matching the filter.
    pub total: i64,
    /// How many of those are still running.
    pub active: i64,
    /// Mean duration of the finished ones, in seconds.
    pub average_secs: i64,
}

/// The `WHERE` clause shared by the session page, its count and its summary.
fn session_filter_predicate() -> &'static str {
    "WHERE ($1::text IS NULL OR ($1 = 'active' AND s.ended_at IS NULL) \
                          OR ($1 = 'ended' AND s.ended_at IS NOT NULL)) \
       AND ($2::uuid IS NULL OR s.pc_id = $2) \
       AND ($3::text IS NULL OR s.customer ILIKE $3 ESCAPE '\\')"
}

fn session_from_row(row: &PgRow) -> CustomerSessionRecord {
    CustomerSessionRecord {
        id: CustomerSessionId::from_uuid(row.get("id")),
        pc_id: PcId::from_uuid(row.get("pc_id")),
        pc_name: row.get("pc_name"),
        customer: row.get("customer"),
        started_at: row.get("started_at"),
        planned_end_at: row.get("planned_end_at"),
        ended_at: row.get("ended_at"),
        end_reason: row.get("end_reason"),
        end_note: row.get("end_note"),
        warned_at: row.get("warned_at"),
        escalated_at: row.get("escalated_at"),
    }
}

fn session_select() -> &'static str {
    "SELECT s.id, s.pc_id, p.name AS pc_name, s.customer, s.started_at, s.planned_end_at, \
            s.ended_at, s.end_reason, s.end_note, s.warned_at, s.escalated_at \
     FROM customer_sessions s JOIN pcs p ON p.id = s.pc_id"
}

/// Opens a session and records what the register expected at that moment.
///
/// Returns `None` when the PC already has a live session: the partial unique
/// index refuses the second one, so this is the conflict, not an error.
///
/// The session and its equipment snapshot are written in one transaction: a
/// session whose start-state was never recorded could not be checked against at
/// the end, so a half-written session is worse than a refused one.
///
/// # Errors
///
/// Propagates database failures other than the live-session conflict.
pub async fn create_customer_session(
    pool: &PgPool,
    pc_id: PcId,
    customer: &str,
    planned_end_at: Option<OffsetDateTime>,
    created_by: Option<UserId>,
    equipment: &[(AssetId, String, &str)],
) -> anyhow::Result<Option<CustomerSessionRecord>> {
    let mut tx = pool.begin().await?;
    let id = CustomerSessionId::new();

    let row = sqlx::query(
        "INSERT INTO customer_sessions (id, pc_id, customer, planned_end_at, created_by) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (pc_id) WHERE ended_at IS NULL DO NOTHING \
         RETURNING id",
    )
    .bind(id.as_uuid())
    .bind(pc_id.as_uuid())
    .bind(customer)
    .bind(planned_end_at)
    .bind(created_by.map(UserId::as_uuid))
    .fetch_optional(&mut *tx)
    .await?;

    if row.is_none() {
        return Ok(None);
    }

    for (asset_id, label, state) in equipment {
        sqlx::query(
            "INSERT INTO session_equipment (session_id, asset_id, label, state) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(id.as_uuid())
        .bind(asset_id.as_uuid())
        .bind(label)
        .bind(state)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    customer_session(pool, id).await
}

/// Reads one session with its PC name.
pub async fn customer_session(
    pool: &PgPool,
    id: CustomerSessionId,
) -> anyhow::Result<Option<CustomerSessionRecord>> {
    let sql = format!("{} WHERE s.id = $1", session_select());
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id.as_uuid())
        .fetch_optional(pool)
        .await?;
    Ok(row.as_ref().map(session_from_row))
}

/// The live session on a PC, if the machine is rented.
pub async fn active_session_for_pc(
    pool: &PgPool,
    pc_id: PcId,
) -> anyhow::Result<Option<CustomerSessionRecord>> {
    let sql = format!(
        "{} WHERE s.pc_id = $1 AND s.ended_at IS NULL",
        session_select()
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(pc_id.as_uuid())
        .fetch_optional(pool)
        .await?;
    Ok(row.as_ref().map(session_from_row))
}

/// Every live session together with when its PC last reported.
///
/// One query rather than a session query and a PC query per row: the sweep runs
/// this every fifteen seconds and the venue may have a hundred machines out.
pub async fn active_sessions_with_last_seen(
    pool: &PgPool,
) -> anyhow::Result<Vec<(CustomerSessionRecord, Option<OffsetDateTime>)>> {
    let sql = "SELECT s.id, s.pc_id, p.name AS pc_name, s.customer, s.started_at, \
                      s.planned_end_at, s.ended_at, s.end_reason, s.end_note, \
                      s.warned_at, s.escalated_at, p.last_seen_at \
               FROM customer_sessions s JOIN pcs p ON p.id = s.pc_id \
               WHERE s.ended_at IS NULL \
               ORDER BY s.started_at ASC";
    let rows = sqlx::query(sql).fetch_all(pool).await?;
    Ok(rows
        .iter()
        .map(|row| (session_from_row(row), row.get("last_seen_at")))
        .collect())
}

/// Records that the policy warned about a session.
///
/// Returns false when the session already warned, which makes two sweeps that
/// race on the same session produce one warning.
pub async fn mark_session_warned(
    pool: &PgPool,
    id: CustomerSessionId,
    at: OffsetDateTime,
) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "UPDATE customer_sessions SET warned_at = $2 \
         WHERE id = $1 AND warned_at IS NULL AND ended_at IS NULL",
    )
    .bind(id.as_uuid())
    .bind(at)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Records that the policy escalated a session.
pub async fn mark_session_escalated(
    pool: &PgPool,
    id: CustomerSessionId,
    at: OffsetDateTime,
) -> anyhow::Result<bool> {
    let result = sqlx::query(
        "UPDATE customer_sessions SET escalated_at = $2 \
         WHERE id = $1 AND escalated_at IS NULL AND ended_at IS NULL",
    )
    .bind(id.as_uuid())
    .bind(at)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Ends a running session.
///
/// Returns `None` when the session is already ended or does not exist; the route
/// tells those two apart by reading the row first.
pub async fn end_customer_session(
    pool: &PgPool,
    id: CustomerSessionId,
    reason: &str,
    note: Option<&str>,
    ended_by: Option<UserId>,
    equipment: &[(AssetId, String, &str)],
) -> anyhow::Result<Option<CustomerSessionRecord>> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "UPDATE customer_sessions \
         SET ended_at = now(), end_reason = $2, end_note = $3, ended_by = $4 \
         WHERE id = $1 AND ended_at IS NULL \
         RETURNING id",
    )
    .bind(id.as_uuid())
    .bind(reason)
    .bind(note)
    .bind(ended_by.map(UserId::as_uuid))
    .fetch_optional(&mut *tx)
    .await?;

    if row.is_none() {
        return Ok(None);
    }

    for (asset_id, label, state) in equipment {
        sqlx::query(
            "INSERT INTO session_equipment (session_id, asset_id, label, state, checked_at) \
             VALUES ($1, $2, $3, $4, now()) \
             ON CONFLICT (session_id, asset_id) DO UPDATE \
             SET label = EXCLUDED.label, state = EXCLUDED.state, checked_at = now()",
        )
        .bind(id.as_uuid())
        .bind(asset_id.as_uuid())
        .bind(label)
        .bind(state)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    customer_session(pool, id).await
}

/// Sets a session's booked end.
///
/// Returns the updated row, or `None` when the session is not running.
pub async fn set_session_planned_end(
    pool: &PgPool,
    id: CustomerSessionId,
    planned_end_at: OffsetDateTime,
) -> anyhow::Result<Option<CustomerSessionRecord>> {
    let row = sqlx::query(
        "UPDATE customer_sessions SET planned_end_at = $2 \
         WHERE id = $1 AND ended_at IS NULL \
         RETURNING id",
    )
    .bind(id.as_uuid())
    .bind(planned_end_at)
    .fetch_optional(pool)
    .await?;
    if row.is_none() {
        return Ok(None);
    }
    customer_session(pool, id).await
}

/// Lists sessions, newest first.
pub async fn list_customer_sessions(
    pool: &PgPool,
    filter: &SessionFilter<'_>,
) -> anyhow::Result<Vec<CustomerSessionRecord>> {
    let sql = format!(
        "{} {} ORDER BY s.started_at DESC, s.id DESC LIMIT $4 OFFSET $5",
        session_select(),
        session_filter_predicate()
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(filter.state)
        .bind(filter.pc_id.map(PcId::as_uuid))
        .bind(session_search_pattern(filter.customer))
        .bind(filter.limit)
        .bind(filter.offset)
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(session_from_row).collect())
}

/// Counts the sessions matching a filter.
pub async fn count_customer_sessions(
    pool: &PgPool,
    filter: &SessionFilter<'_>,
) -> anyhow::Result<i64> {
    let sql = format!(
        "SELECT count(*) AS n FROM customer_sessions s {}",
        session_filter_predicate()
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(filter.state)
        .bind(filter.pc_id.map(PcId::as_uuid))
        .bind(session_search_pattern(filter.customer))
        .fetch_one(pool)
        .await?;
    Ok(row.get::<i64, _>("n"))
}

/// Total, still-running count and mean finished duration for a filter.
pub async fn customer_session_summary(
    pool: &PgPool,
    filter: &SessionFilter<'_>,
) -> anyhow::Result<SessionSummary> {
    let sql = format!(
        "SELECT count(*) AS total, \
                count(*) FILTER (WHERE s.ended_at IS NULL) AS active, \
                coalesce(avg(extract(epoch FROM s.ended_at - s.started_at)) \
                         FILTER (WHERE s.ended_at IS NOT NULL), 0)::bigint AS average_secs \
         FROM customer_sessions s {}",
        session_filter_predicate()
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(filter.state)
        .bind(filter.pc_id.map(PcId::as_uuid))
        .bind(session_search_pattern(filter.customer))
        .fetch_one(pool)
        .await?;
    Ok(SessionSummary {
        total: row.get("total"),
        active: row.get("active"),
        average_secs: row.get("average_secs"),
    })
}

/// The assets assigned to a PC, with the label the register holds now.
///
/// Used to build the equipment snapshot; the serial is returned because the
/// caller decides presence from the fleet's view of that serial.
pub async fn assets_assigned_to_pc(
    pool: &PgPool,
    pc_id: PcId,
) -> anyhow::Result<Vec<(AssetId, String, Option<String>)>> {
    let rows = sqlx::query(
        "SELECT id, label, serial FROM assets \
         WHERE pc_id = $1 AND state = 'assigned' \
         ORDER BY lower(label) ASC",
    )
    .bind(pc_id.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| {
            (
                AssetId::from_uuid(row.get("id")),
                row.get("label"),
                row.get("serial"),
            )
        })
        .collect())
}

/// Which PC currently reports a serial as present.
///
/// Mirrored from the inventory's lateral join so the session check and the
/// inventory badge agree about where a unit is.
pub async fn serial_seen_on(pool: &PgPool, serial: &str) -> anyhow::Result<Option<PcId>> {
    let row = sqlx::query(
        "SELECT d.pc_id FROM devices d \
         WHERE d.present AND lower(d.stable_key) = 'serial:' || lower($1) \
         ORDER BY d.last_seen DESC LIMIT 1",
    )
    .bind(serial)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| PcId::from_uuid(row.get("pc_id"))))
}

/// The equipment recorded for a session, oldest check first.
pub async fn session_equipment(
    pool: &PgPool,
    id: CustomerSessionId,
) -> anyhow::Result<Vec<SessionEquipmentRecord>> {
    let rows = sqlx::query(
        "SELECT asset_id, label, state, checked_at FROM session_equipment \
         WHERE session_id = $1 ORDER BY lower(label) ASC",
    )
    .bind(id.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| SessionEquipmentRecord {
            asset_id: AssetId::from_uuid(row.get("asset_id")),
            label: row.get("label"),
            state: row.get("state"),
            checked_at: row.get("checked_at"),
        })
        .collect())
}

/// Reads the venue's disconnection policy.
pub async fn venue_policy(pool: &PgPool) -> anyhow::Result<DisconnectionPolicy> {
    let row = sqlx::query(
        "SELECT policy_enabled, policy_warning_secs, policy_grace_secs FROM venue_settings",
    )
    .fetch_one(pool)
    .await?;
    Ok(DisconnectionPolicy {
        enabled: row.get("policy_enabled"),
        warning_after_secs: i64::from(row.get::<i32, _>("policy_warning_secs")),
        grace_secs: i64::from(row.get::<i32, _>("policy_grace_secs")),
    })
}

/// Replaces the venue's disconnection policy.
pub async fn update_venue_policy(
    pool: &PgPool,
    policy: DisconnectionPolicy,
    updated_by: UserId,
) -> anyhow::Result<DisconnectionPolicy> {
    sqlx::query(
        "UPDATE venue_settings \
         SET policy_enabled = $1, policy_warning_secs = $2, policy_grace_secs = $3, \
             updated_at = now(), updated_by = $4",
    )
    .bind(policy.enabled)
    .bind(i32::try_from(policy.warning_after_secs).unwrap_or(i32::MAX))
    .bind(i32::try_from(policy.grace_secs).unwrap_or(i32::MAX))
    .bind(updated_by.as_uuid())
    .execute(pool)
    .await?;
    venue_policy(pool).await
}

/// When the policy last changed, for the settings screen.
pub async fn policy_updated_at(pool: &PgPool) -> anyhow::Result<Option<OffsetDateTime>> {
    // The migration creates the row, so `updated_at` always has a value; what
    // distinguishes "never changed" from "changed" is `updated_by`, which only a
    // real write sets. Reporting the migrate time as a change would be a small
    // lie on the settings screen, and the owner would have no way to tell.
    let row = sqlx::query(
        "SELECT CASE WHEN updated_by IS NULL THEN NULL ELSE updated_at END AS updated_at \
         FROM venue_settings",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|row| row.get::<Option<OffsetDateTime>, _>("updated_at")))
}

/// The LIKE pattern for a customer search, escaped so `%` is a literal.
fn session_search_pattern(search: Option<&str>) -> Option<String> {
    search
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| format!("%{}%", escape_like(text)))
}
