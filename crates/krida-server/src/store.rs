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

use chrono::{DateTime, Utc};
use krida_core::alert::AlertState;
use krida_core::device::{DeviceSnapshot, IdentityTier};
use krida_core::event::DeviceEvent;
use krida_core::ids::{AlertId, DeviceId, EventId, PcId, SessionId, UserId};
use krida_core::rbac::Role;
use sqlx::PgPool;
use sqlx::Row;
use sqlx::postgres::PgRow;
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
    pub last_seen_at: Option<DateTime<Utc>>,
    /// When the agent enrolled.
    pub enrolled_at: DateTime<Utc>,
    /// When an operator revoked this PC's credential, if they did.
    ///
    /// A revoked PC keeps its history and devices; it simply cannot authenticate
    /// as an agent again until an operator enrols it afresh.
    pub revoked_at: Option<DateTime<Utc>>,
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
    pub first_seen: DateTime<Utc>,
    /// Most recent observation.
    pub last_seen: DateTime<Utc>,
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
    pub created_at: DateTime<Utc>,
    /// When last changed.
    pub updated_at: DateTime<Utc>,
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
    pub created_at: DateTime<Utc>,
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
    expires_at: DateTime<Utc>,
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

/// Returns only the PC id for a credential, without touching liveness.
///
/// [`find_pc_by_credential`] is the authenticated-read path and also marks the
/// PC as seen. Extraction runs before the handler validates its body, so a
/// request that is about to be rejected must not be able to extend the window
/// in which the PC counts as online. The write is therefore deferred to the
/// point where the request is known to be well formed.
pub async fn find_pc_id_by_credential(
    pool: &PgPool,
    digest: &[u8],
) -> anyhow::Result<Option<PcId>> {
    let row = sqlx::query("SELECT id FROM pcs WHERE credential_hash = $1 AND revoked_at IS NULL")
        .bind(digest)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|row| PcId::from_uuid(row.get("id"))))
}

/// Resolves an agent credential digest to its PC.
pub async fn find_pc_by_credential(pool: &PgPool, digest: &[u8]) -> anyhow::Result<Option<PcId>> {
    let row = sqlx::query("SELECT id FROM pcs WHERE credential_hash = $1 AND revoked_at IS NULL")
        .bind(digest)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|row| PcId::from_uuid(row.get("id"))))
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
    expires_at: DateTime<Utc>,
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
        DateTime<Utc>,
        Option<DateTime<Utc>>,
        DateTime<Utc>,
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

/// Lists alerts, newest first, optionally filtered by state.
pub async fn list_alerts(
    pool: &PgPool,
    state: Option<&str>,
    limit: i64,
) -> anyhow::Result<Vec<AlertRecord>> {
    let rows = sqlx::query(
        "SELECT a.id, a.pc_id, p.name AS pc_name, a.device_id, a.kind, a.severity, a.state, \
                a.detail, a.event_id, a.created_at, a.updated_at \
         FROM alerts a JOIN pcs p ON p.id = a.pc_id \
         WHERE ($1::text IS NULL OR a.state = $1) \
         ORDER BY a.created_at DESC LIMIT $2",
    )
    .bind(state)
    .bind(limit)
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
    let (actor_kind, actor_user_id) = match actor {
        Actor::User(id) => ("user", Some(id.as_uuid())),
        Actor::Agent(_) => ("agent", None),
        Actor::Anonymous | Actor::System => ("system", None),
    };
    let (target_type, target_id) = match target {
        Some(spec) => (Some(spec.kind), Some(spec.id)),
        None => (None, None),
    };
    sqlx::query(
        "INSERT INTO audit_log (id, actor_user_id, actor_kind, action, target_type, target_id, metadata, ip) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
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

/// Lists audit records, newest first.
pub async fn list_audit(pool: &PgPool, limit: i64) -> anyhow::Result<Vec<AuditRecord>> {
    let rows = sqlx::query(
        "SELECT a.id, a.actor_kind, u.email AS actor_email, a.action, a.target_type, \
                a.target_id, a.metadata, a.created_at \
         FROM audit_log a LEFT JOIN users u ON u.id = a.actor_user_id \
         ORDER BY a.created_at DESC, a.id DESC LIMIT $1",
    )
    .bind(limit)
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

/// Lists the fleet with per-PC device and alert counts.
///
/// The counts are computed in one statement with lateral subqueries. A
/// per-row follow-up query would make the fleet view cost O(n) round trips,
/// which is exactly the symptom that appears once a venue has a few hundred
/// machines.
pub async fn list_pcs_summary(pool: &PgPool) -> anyhow::Result<Vec<PcSummary>> {
    let rows = sqlx::query(
        "SELECT p.id, p.name, p.os_version, p.agent_version, p.location, p.status, \
                p.last_seen_at, p.enrolled_at, p.revoked_at, \
                coalesce(d.n, 0) AS devices_present, \
                coalesce(a.n, 0) AS open_alerts \
         FROM pcs p \
         LEFT JOIN LATERAL (SELECT count(*) AS n FROM devices WHERE pc_id = p.id AND present) d ON true \
         LEFT JOIN LATERAL (SELECT count(*) AS n FROM alerts WHERE pc_id = p.id AND state <> 'resolved') a ON true \
         ORDER BY p.name ASC",
    )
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
    pub occurred_at: DateTime<Utc>,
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
    pub created_at: DateTime<Utc>,
    /// Last successful login.
    pub last_login_at: Option<DateTime<Utc>>,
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
    /// Severity code applied when the rule fires.
    pub severity: String,
    /// Seconds a removal must persist before its alert is raised.
    pub verification_secs: i32,
    /// Seconds after the previous alert in which the same cause is not re-raised.
    pub cooldown_secs: i32,
    /// Whether the rule may fire at all.
    pub enabled: bool,
    /// When the policy last changed.
    pub updated_at: DateTime<Utc>,
}

/// Parses a rule row.
fn alert_rule_from_row(row: &PgRow) -> AlertRuleRecord {
    AlertRuleRecord {
        kind: row.get("kind"),
        severity: row.get("severity"),
        verification_secs: row.get("verification_secs"),
        cooldown_secs: row.get("cooldown_secs"),
        enabled: row.get("enabled"),
        updated_at: row.get("updated_at"),
    }
}

/// Lists every rule, in a stable order.
pub async fn list_alert_rules(pool: &PgPool) -> anyhow::Result<Vec<AlertRuleRecord>> {
    let rows = sqlx::query(
        "SELECT kind, severity, verification_secs, cooldown_secs, enabled, updated_at \
         FROM alert_rules ORDER BY kind ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(alert_rule_from_row).collect())
}

/// Fetches one rule.
pub async fn alert_rule(pool: &PgPool, kind: &str) -> anyhow::Result<Option<AlertRuleRecord>> {
    let row = sqlx::query(
        "SELECT kind, severity, verification_secs, cooldown_secs, enabled, updated_at \
         FROM alert_rules WHERE kind = $1",
    )
    .bind(kind)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(alert_rule_from_row))
}

/// A partial change to a rule. `None` leaves the stored value alone.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlertRuleUpdate<'a> {
    /// New severity code.
    pub severity: Option<&'a str>,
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
             verification_secs = COALESCE($3::int, verification_secs), \
             cooldown_secs = COALESCE($4::int, cooldown_secs), \
             enabled = COALESCE($5::boolean, enabled), \
             updated_at = now(), \
             updated_by = $6 \
         WHERE kind = $1 \
         RETURNING kind, severity, verification_secs, cooldown_secs, enabled, updated_at",
    )
    .bind(kind)
    .bind(update.severity)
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
    pub absent_since: DateTime<Utc>,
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
    kind: &str,
    severity: &str,
    detail: &str,
    dedupe_key: Option<&str>,
    event_id: Option<EventId>,
) -> anyhow::Result<Option<AlertId>> {
    let row = sqlx::query(
        "INSERT INTO alerts (id, pc_id, device_id, kind, severity, state, detail, dedupe_key, event_id) \
         VALUES ($1, $2, $3, $4, $5, 'open', $6, $7, $8) \
         ON CONFLICT (dedupe_key) WHERE state <> 'resolved' AND dedupe_key IS NOT NULL DO NOTHING \
         RETURNING id",
    )
    .bind(AlertId::new().as_uuid())
    .bind(pc_id.as_uuid())
    .bind(device_id.map(DeviceId::as_uuid))
    .bind(kind)
    .bind(severity)
    .bind(detail)
    .bind(dedupe_key)
    .bind(event_id.map(EventId::as_uuid))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| AlertId::from_uuid(row.get("id"))))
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
    pub created_at: DateTime<Utc>,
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
    pub since: Option<DateTime<Utc>>,
    /// Inclusive upper bound on `occurred_at`.
    pub until: Option<DateTime<Utc>>,
    /// Keyset cursor: return events strictly older than this pair.
    pub before: Option<(DateTime<Utc>, EventId)>,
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
    pub occurred_at: DateTime<Utc>,
    /// When the server stored it.
    pub received_at: DateTime<Utc>,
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
           AND ($5::timestamptz IS NULL OR (e.occurred_at, e.id) < ($5, $6)) \
         ORDER BY e.occurred_at DESC, e.id DESC \
         LIMIT $7",
    )
    .bind(filter.pc_id.map(PcId::as_uuid))
    .bind(filter.kind)
    .bind(filter.since)
    .bind(filter.until)
    .bind(before_at)
    .bind(before_id)
    .bind(filter.limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(event_record_from_row).collect())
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
