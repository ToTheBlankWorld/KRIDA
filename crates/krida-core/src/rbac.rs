//! Authorisation model.
//!
//! Roles are coarse and intentionally few. The matrix below is the single source
//! of truth: the server enforces it, and the dashboard's navigation is derived
//! from the same table rather than duplicating it, so a hidden button and a
//! rejected request can never disagree.

use serde::{Deserialize, Serialize};

/// What an operator is allowed to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// See the fleet and its inventory.
    ViewFleet,
    /// Edit PC records, rerun discovery, manage device registration.
    ManageDevices,
    /// Acknowledge or resolve alerts.
    AcknowledgeAlerts,
    /// Create, edit and deactivate operators.
    ManageUsers,
    /// Change venue-wide settings.
    ManageSettings,
    /// Read the audit trail.
    ViewAudit,
    /// Export inventory and alert data.
    ExportData,
    /// Start, extend and end customer sessions.
    ManageSessions,
}

impl Permission {
    /// Canonical wire code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ViewFleet => "view_fleet",
            Self::ManageDevices => "manage_devices",
            Self::AcknowledgeAlerts => "acknowledge_alerts",
            Self::ManageUsers => "manage_users",
            Self::ManageSettings => "manage_settings",
            Self::ViewAudit => "view_audit",
            Self::ExportData => "export_data",
            Self::ManageSessions => "manage_sessions",
        }
    }
}

/// An operator's role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Venue owner. Full control.
    Owner,
    /// Shift manager. Everything operational except account administration.
    Manager,
    /// On-floor technician. Can look and can fix, cannot administer.
    Technician,
    /// Read-only observer.
    Viewer,
}

impl Role {
    /// Monotonic privilege rank. Written explicitly rather than derived, because
    /// a derived `Ord` would silently follow declaration order and make
    /// "less privileged than" mean whatever the enum happens to list first.
    const fn rank(self) -> u8 {
        match self {
            Self::Viewer => 0,
            Self::Technician => 1,
            Self::Manager => 2,
            Self::Owner => 3,
        }
    }

    /// Canonical wire code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Manager => "manager",
            Self::Technician => "technician",
            Self::Viewer => "viewer",
        }
    }

    /// Whether this role holds `permission`.
    #[must_use]
    pub const fn can(self, permission: Permission) -> bool {
        match self {
            Self::Owner => true,
            Self::Manager => matches!(
                permission,
                Permission::ViewFleet
                    | Permission::ManageDevices
                    | Permission::AcknowledgeAlerts
                    | Permission::ViewAudit
                    | Permission::ExportData
                    | Permission::ManageSessions
            ),
            Self::Technician => matches!(
                permission,
                Permission::ViewFleet
                    | Permission::ManageDevices
                    | Permission::AcknowledgeAlerts
                    | Permission::ManageSessions
            ),
            Self::Viewer => matches!(permission, Permission::ViewFleet),
        }
    }

    /// Every permission this role holds, for the dashboard to render navigation.
    #[must_use]
    pub fn permissions(self) -> Vec<Permission> {
        const ALL: [Permission; 8] = [
            Permission::ViewFleet,
            Permission::ManageDevices,
            Permission::AcknowledgeAlerts,
            Permission::ManageUsers,
            Permission::ManageSettings,
            Permission::ViewAudit,
            Permission::ExportData,
            Permission::ManageSessions,
        ];
        ALL.into_iter().filter(|p| self.can(*p)).collect()
    }
}

impl PartialOrd for Role {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Role {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.rank().cmp(&other.rank())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_PERMISSIONS: [Permission; 8] = [
        Permission::ViewFleet,
        Permission::ManageDevices,
        Permission::AcknowledgeAlerts,
        Permission::ManageUsers,
        Permission::ManageSettings,
        Permission::ViewAudit,
        Permission::ExportData,
        Permission::ManageSessions,
    ];

    #[test]
    fn owner_holds_every_permission() {
        for permission in ALL_PERMISSIONS {
            assert!(Role::Owner.can(permission), "owner lacks {permission:?}");
        }
    }

    #[test]
    fn viewer_is_read_only() {
        assert!(Role::Viewer.can(Permission::ViewFleet));
        for permission in ALL_PERMISSIONS {
            if permission != Permission::ViewFleet {
                assert!(
                    !Role::Viewer.can(permission),
                    "viewer must not {permission:?}"
                );
            }
        }
    }

    #[test]
    fn technician_cannot_administer_users_or_settings() {
        assert!(!Role::Technician.can(Permission::ManageUsers));
        assert!(!Role::Technician.can(Permission::ManageSettings));
        assert!(!Role::Technician.can(Permission::ViewAudit));
        assert!(Role::Technician.can(Permission::AcknowledgeAlerts));
        // The front desk starts and ends rentals all day; that is the job.
        assert!(Role::Technician.can(Permission::ManageSessions));
    }

    #[test]
    fn a_viewer_reads_sessions_but_cannot_change_one() {
        assert!(Role::Viewer.can(Permission::ViewFleet));
        assert!(!Role::Viewer.can(Permission::ManageSessions));
        assert!(!Role::Viewer.can(Permission::ManageSettings));
    }

    #[test]
    fn manager_cannot_administer_accounts() {
        assert!(!Role::Manager.can(Permission::ManageUsers));
        assert!(!Role::Manager.can(Permission::ManageSettings));
        assert!(Role::Manager.can(Permission::ViewAudit));
        assert!(Role::Manager.can(Permission::ExportData));
    }

    #[test]
    fn roles_are_ordered_from_least_to_most_privileged() {
        assert!(Role::Viewer < Role::Technician);
        assert!(Role::Technician < Role::Manager);
        assert!(Role::Manager < Role::Owner);
    }

    #[test]
    fn permission_list_matches_the_matrix() {
        for role in [Role::Owner, Role::Manager, Role::Technician, Role::Viewer] {
            for permission in role.permissions() {
                assert!(role.can(permission));
            }
            assert_eq!(
                role.permissions().len(),
                ALL_PERMISSIONS.iter().filter(|p| role.can(**p)).count()
            );
        }
    }
}
